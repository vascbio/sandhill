//! The quick count's adding up (`tximport_counts` in quick.R) reads the
//! annotation with Perl when it can and with R otherwise
//! (`docs/design/performance-plan.md`, phase 2). Both must give the same
//! gene tables, on rows written to trip one of them up.

use std::fs;
use std::path::Path;
use std::process::Command;

use crate::quick::reads::reference::tests::tool;
use crate::quick::test_common::tempdir;

const TABLES: [&str; 3] = ["gene_counts.tsv", "gene_tpm.tsv", "gene_lengths.tsv"];

/// One transcript row with these attributes, on chromosome 1.
fn row(attributes: &str) -> String {
    format!("chr1\tHAVANA\ttranscript\t100\t900\t.\t+\t.\t{attributes}")
}

/// Rows a plain GENCODE file never has, each still one transcript:
/// a key inside another key's name, an empty value before the real one, a
/// value not closed by `";`, spaces before a key, a key at the very start
/// of the attributes, no gene name, and a transcript no gene is given for.
fn awkward_rows() -> Vec<String> {
    vec![
        "##description: a test annotation".into(),
        "chr1\tHAVANA\tgene\t100\t900\t.\t+\t.\tgene_id \"G1\"; gene_name \"ONE\";".into(),
        row("gene_id \"G1\"; transcript_id \"T1\"; gene_name \"ONE\"; level 2;"),
        "chr1\tHAVANA\texon\t100\t200\t.\t+\t.\tgene_id \"G1\"; transcript_id \"T1\"; note \"a transcript\";".into(),
        row("havana_gene_id \"WRONG\"; gene_id \"G1\";   transcript_id \"T2\"; my_gene_name \"WRONG\"; gene_name \"ONE\";"),
        row("transcript_id \"\"; transcript_id \"T3\"; gene_id \"G2\"; gene_name \"TWO\"x; gene_name \"TWO\";"),
        row("transcript_id \"T4\";gene_id \"G2\";gene_name \"TWO\";"),
        row("gene_id \"G3\"; transcript_id \"T5\"; tag \"gene_name \"; other \"x\";"),
        row("gene_id \"G4\"; transcript_id \"T6\"; gene_name \"FOUR; four\"; gene_name \"LATER\";"),
    ]
}

fn quant(transcripts: &[&str]) -> String {
    let mut text = String::from("Name\tLength\tEffectiveLength\tTPM\tNumReads\n");
    for (at, name) in transcripts.iter().enumerate() {
        let n = at as f64 + 1.0;
        text.push_str(&format!(
            "{name}\t{}\t{:.3}\t{:.6}\t{:.3}\n",
            1000 + 100 * at,
            800.5 + 100.0 * n,
            10.25 * n,
            7.5 * n
        ));
    }
    text
}

/// Runs the adding up as the counting script does; returns the reader it
/// says it used and the three tables.
fn add_up(rscript: &Path, folder: &Path, annotation: &Path, plain: bool) -> (String, Vec<String>) {
    let out = folder.join(if plain { "plain" } else { "fast" });
    fs::create_dir_all(&out).unwrap();
    let done = Command::new(rscript)
        .args([
            "--vanilla",
            "-e",
            "args <- commandArgs(TRUE); source(args[1]); result <- sandhill_quick(list(action = \"tximport\", annotation = args[2], samples = args[3], directory = args[4], plain_reader = identical(args[5], \"plain\"))); cat(\"reader:\", result$reader, \"\\n\")",
        ])
        .arg(folder.join("quick.R"))
        .arg(annotation)
        .arg(folder.join("samples.tsv"))
        .arg(&out)
        .arg(if plain { "plain" } else { "fast" })
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&done.stdout).into_owned();
    assert!(
        done.status.success(),
        "{said}\n{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let reader = said
        .lines()
        .find_map(|line| line.strip_prefix("reader: "))
        .unwrap_or_default()
        .trim()
        .to_owned();
    let tables = TABLES
        .iter()
        .map(|name| fs::read_to_string(out.join(name)).unwrap())
        .collect();
    (reader, tables)
}

#[test]
fn the_adding_up_reads_the_annotation_the_same_with_perl_and_with_r() {
    let Some(rscript) = tool("Rscript") else {
        eprintln!("skipping the adding up: Rscript is needed");
        return;
    };
    if !Command::new(&rscript)
        .args([
            "--vanilla",
            "-e",
            "quit(status=if(requireNamespace('tximport',quietly=TRUE)) 0 else 1)",
        ])
        .status()
        .is_ok_and(|exit| exit.success())
    {
        eprintln!("skipping the adding up: R needs tximport");
        return;
    }
    let perl = crate::agents::find("perl").is_some() && crate::agents::find("gzip").is_some();
    if !perl {
        eprintln!("the adding up: no Perl here, so only R's reader is checked");
    }
    let dir = tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    fs::write(root.join("quick.R"), crate::quick::run::SCRIPT).unwrap();
    let quant_file = root.join("quant.sf");
    // T7 is counted but in no row of the annotation.
    fs::write(
        &quant_file,
        quant(&["T1", "T2", "T3", "T4", "T5", "T6", "T7"]),
    )
    .unwrap();
    fs::write(
        root.join("samples.tsv"),
        format!("sample\tquant\nS1\t{}\n", quant_file.display()),
    )
    .unwrap();
    let rows = awkward_rows();
    // Unix lines with no last newline, Windows lines, and the same gzipped.
    let unix = root.join("unix.gtf");
    fs::write(&unix, rows.join("\n")).unwrap();
    let windows = root.join("windows.gtf");
    fs::write(&windows, rows.join("\r\n") + "\r\n").unwrap();
    let zipped = root.join("zipped.gtf.gz");
    {
        use std::io::Write;
        let mut gz = flate2::write::GzEncoder::new(
            fs::File::create(&zipped).unwrap(),
            flate2::Compression::default(),
        );
        gz.write_all((rows.join("\n") + "\n").as_bytes()).unwrap();
        gz.finish().unwrap();
    }
    let mut first: Option<Vec<String>> = None;
    for annotation in [&unix, &windows, &zipped] {
        let (reader, plain) = add_up(&rscript, &root, annotation, true);
        assert_eq!(reader, "r");
        let (reader, fast) = add_up(&rscript, &root, annotation, false);
        assert_eq!(
            reader,
            if perl { "perl" } else { "r" },
            "{}",
            annotation.display()
        );
        assert_eq!(fast, plain, "{}", annotation.display());
        // Every way of writing the file is the same annotation.
        assert_eq!(first.get_or_insert_with(|| plain.clone()), &plain);
    }
    let counts = &first.unwrap()[0];
    let genes: Vec<Vec<&str>> = counts
        .lines()
        .map(|line| line.split('\t').take(2).collect())
        .collect();
    // G1 holds T1 and T2, G2 holds T3 and T4; G3 has no name, so its id
    // stands in; G4's name is the first one given, `;` and all.
    assert_eq!(
        genes,
        [
            vec!["gene_id", "gene_name"],
            vec!["G1", "ONE"],
            vec!["G2", "TWO"],
            vec!["G3", "G3"],
            vec!["G4", "FOUR; four"],
        ]
    );
    // A row broken by a lone carriage return, as old Mac files have: R
    // ends a line there and Perl doesn't, so Perl hands the file to R.
    let broken = root.join("broken.gtf");
    fs::write(
        &broken,
        rows.join("\n")
            .replace("level 2;", "level 2;\rchr1\tx\tgene\t"),
    )
    .unwrap();
    let (_, plain) = add_up(&rscript, &root, &broken, true);
    let (reader, fast) = add_up(&rscript, &root, &broken, false);
    assert_eq!(reader, "r");
    assert_eq!(fast, plain);
}
