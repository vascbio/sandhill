//! Every test says that it was skipped in one way (`sandhill_proto::skips`),
//! and `tools/test.sh` counts them at the end of a run.
#![cfg(unix)]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn project() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn rust_files(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap().flatten() {
        let (path, name) = (entry.path(), entry.file_name());
        if path.is_dir() {
            if name != "target" && name != "vendor" && name != "node_modules" {
                rust_files(&path, found);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

/// A test that prints words of its own is counted nowhere, and Rust hides
/// what it printed.
#[test]
fn no_test_says_in_its_own_words_that_it_was_skipped() {
    let mut files = Vec::new();
    for folder in ["crates", "app"] {
        rust_files(&project().join(folder), &mut files);
    }
    assert!(files.len() > 300, "{} files", files.len());
    let mut own = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for (at, _) in text.match_indices("println!(") {
            let printed: String = text[at..].split(");").next().unwrap().to_lowercase();
            if printed.contains("skipp") {
                let line = text[..at].matches('\n').count() + 1;
                own.push(format!("{}:{line}", file.display()));
            }
        }
    }
    let how = "say it with sandhill_proto::skips::test or skips::part";
    assert!(own.is_empty(), "{how}:\n{}", own.join("\n"));
}

/// What `tools/test.sh` says of a run's file, once cargo ended with `result`.
fn said(lines: &str, form: &str, result: &str) -> String {
    let mut script = Command::new("sh")
        .arg(project().join("tools/test.sh"))
        .args(["--said", "-", form, result])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut file = script.stdin.take().unwrap();
    file.write_all(lines.as_bytes()).unwrap();
    drop(file);
    let said = script.wait_with_output().unwrap();
    assert!(said.status.success(), "{said:?}");
    assert!(said.stderr.is_empty(), "{said:?}");
    String::from_utf8(said.stdout).unwrap()
}

const LINES: &str = "\
all\tplots::r_plots_show_up\t\tno ark or ir kernel
part\tattach::restarts\ta kernel\tno python3 kernel
all\tcell_map::seurat\t\tR lacks Seurat
all\tcell_map::on_disk\t\tR lacks Seurat
part\tcell_map::on_disk\tHDF5\tR lacks HDF5Array
all\tcell_map::on_disk\t\tno ark or ir kernel
all\tplots::r_plots_show_up\t\tno ark or ir kernel
";

#[test]
fn a_run_ends_with_what_was_skipped_and_why() {
    assert_eq!(
        said(LINES, "text", "0"),
        "\
3 tests were skipped, and 1 test left out a part. They count as passed, but checked nothing here.
  R lacks Seurat (2)
    cell_map::on_disk
    cell_map::seurat
  no ark or ir kernel (2)
    cell_map::on_disk
    plots::r_plots_show_up
  Left out of tests that ran:
    attach::restarts: a kernel: no python3 kernel
"
    );
    assert_eq!(
        said("all\ta::b\t\tno R\n", "text", "0"),
        "1 test was skipped. It counts as passed, but checked nothing here.\n  no R (1)\n    a::b\n"
    );
    assert_eq!(
        said("part\ta::b\tthe page\tno R\n", "text", "0"),
        "No test was skipped, but 1 test left out a part.\n  Left out of tests that ran:\n    \
         a::b: the page: no R\n"
    );
}

#[test]
fn a_test_that_went_on_left_out_only_a_part() {
    let lines = "\
all\tguide::every_guide\t\tR lacks Seurat
ran\tguide::every_guide\t\t
part\tguide::every_guide\tthe page\tno Quarto
all\tguide::one\t\tR lacks Seurat
";
    assert_eq!(
        said(lines, "text", "0"),
        "\
1 test was skipped, and 1 test left out a part. It counts as passed, but checked nothing here.
  R lacks Seurat (1)
    guide::one
  Left out of tests that ran:
    guide::every_guide: R lacks Seurat
    guide::every_guide: the page: no Quarto
"
    );
}

#[test]
fn githubs_summary_page_holds_a_table_of_them() {
    let page = said(LINES, "page", "0");
    assert!(
        page.starts_with("### 3 tests were skipped, and 1 test left out a part\n"),
        "{page}"
    );
    let row = "| R lacks Seurat (2) | cell&#95;map::on&#95;disk<br>cell&#95;map::seurat |\n";
    assert!(page.contains(row), "{page}");
    // What R said stays text.
    let odd = "all\ta::b\t\t<b>no | R</b> `x` & *y* [z]\n";
    let page = said(odd, "page", "0");
    assert!(
        page.contains(
            "| &lt;b&gt;no &#124; R&lt;/b&gt; &#96;x&#96; &amp; &#42;y&#42; &#91;z] (1) |"
        ),
        "{page}"
    );
}

#[test]
fn a_run_that_failed_is_not_said_to_have_skipped_nothing() {
    for form in ["text", "page"] {
        assert_eq!(said("", form, "0"), "No test was skipped.\n");
        let failed = said("", form, "101");
        assert_eq!(
            failed,
            "The run failed, and no skipped test was recorded.\n"
        );
    }
}
