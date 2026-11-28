//! Read quality for the library, before the Guide checks the individual cells.

use std::collections::BTreeSet;
use std::fmt::Write;
use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{Result, ensure};
use sandhill_proto::{
    GuidedAnalysis, GuidedFigure, GuidedOutcome, GuidedStep, ReadsQuality, ReadsQualityCheck,
    ReadsQualityCheckKind as Kind, ReadsQualitySample, ReadsRoute,
};

use super::super::{Sample, run, summary};

pub(in crate::quick::reads) fn measure(
    project: &Path,
    samples: &[Sample],
    rscript: Option<&Path>,
) -> Result<ReadsQuality> {
    let rows = samples
        .iter()
        .filter(|sample| run::cell_complete(project, &sample.name))
        .map(|sample| run::cell_quality(project, &sample.name))
        .collect::<Result<Vec<_>>>()?;
    ensure!(!rows.is_empty(), "No libraries finished counting.");
    let mut checks = Vec::new();
    let mut table = String::from(
        "Library\tKit\tRead pairs\tValid barcodes (%)\tPlaced on genes (%)\tCells\tMean reads\tMedian genes\tMedian molecules\tReads in cells (%)\tSequencing saturation (%)\n",
    );
    let mut total_cells = 0;
    let mut kits = BTreeSet::new();
    for row in &rows {
        let Some(cells) = &row.cells else { continue };
        let sample = row.sample.as_str();
        let cell = cells.called;
        total_cells += cell;
        kits.insert(cells.kit.label());
        let decimal = |value: Option<f64>| value.map_or_else(|| "NA".into(), |n| format!("{n:.2}"));
        writeln!(
            table,
            "{sample}\t{}\t{}\t{:.2}\t{}\t{cell}\t{}\t{}\t{}\t{}\t{}",
            cells.kit.label(),
            row.reads.unwrap_or_default(),
            cells.percent_valid_barcodes,
            decimal(row.percent_counted),
            decimal(cells.mean_reads),
            decimal(cells.median_genes),
            decimal(cells.median_molecules),
            decimal(cells.percent_reads_in_cells),
            decimal(cells.percent_saturation)
        )?;
        let mut warning = |kind, text| {
            checks.push(ReadsQualityCheck {
                kind,
                outcome: GuidedOutcome::Warning,
                sample: Some(sample.into()),
                text,
            })
        };
        if cells.percent_valid_barcodes < 75.0 {
            warning(
                Kind::ValidBarcodes,
                format!(
                    "Only {:.0}% of {sample}’s barcodes match the kit’s list.",
                    cells.percent_valid_barcodes
                ),
            );
        }
        if let Some(share) = cells.percent_reads_in_cells.filter(|&value| value < 70.0) {
            warning(
                Kind::ReadsInCells,
                format!("Only {share:.0}% of {sample}’s placed reads are in cells."),
            );
        }
        if !(500..=30_000).contains(&cell) {
            warning(
                Kind::CellCount,
                format!(
                    "Sandhill found {cell} cells in {sample}. Check the library and its barcode rank plot."
                ),
            );
        }
        if !cells.clear_cliff {
            warning(
                Kind::CellCliff,
                format!(
                    "Cells and empty droplets don’t separate clearly in {sample}. Look at its barcode rank plot."
                ),
            );
        }
    }
    let range = |value: fn(&ReadsQualitySample) -> Option<f64>| {
        let mut numbers: Vec<_> = rows.iter().filter_map(value).collect();
        numbers.sort_by(f64::total_cmp);
        let lo = numbers.first().copied().unwrap_or_default();
        let hi = numbers.last().copied().unwrap_or_default();
        if lo.round() == hi.round() {
            format!("{lo:.0}")
        } else {
            format!("{lo:.0} to {hi:.0}")
        }
    };
    let kits = kits.into_iter().collect::<Vec<_>>().join(", ");
    let count = rows.len();
    let library = if count == 1 { "library" } else { "libraries" };
    let cell_counts = if count > 1 {
        format!(
            "{} cells per library, ",
            range(|row| Some(row.cells.as_ref()?.called as f64))
        )
    } else {
        String::new()
    };
    let summary_text = format!(
        "{count} {library} ({kits}), {cell_counts}{total_cells} cells in all. {} genes per cell and {}% valid barcodes across libraries.",
        range(|row| row.cells.as_ref()?.median_genes),
        range(|row| Some(row.cells.as_ref()?.percent_valid_barcodes)),
    );
    crate::files::write_atomic(&project.join(summary::TABLE), table.as_bytes())?;
    let (figures, figure_notes) = figures(project, &rows, rscript)?;
    let warning_count = checks.len();
    Ok(ReadsQuality {
        route: ReadsRoute::SingleCell,
        summary: summary_text,
        samples: rows,
        median_reads: None,
        median_percent_counted: None,
        warning_count,
        checks,
        table: summary::TABLE.into(),
        figures,
        figure_notes,
        multiqc_report: None,
    })
}

fn figures(
    project: &Path,
    rows: &[ReadsQualitySample],
    rscript: Option<&Path>,
) -> Result<(Vec<GuidedFigure>, Vec<String>)> {
    let Some(rscript) = rscript else {
        return Ok((
            Vec::new(),
            vec!["Install the read-counting tools to draw the barcode rank plots.".into()],
        ));
    };
    run::plain_dir(&project.join("results/figures"))?;
    let script = include_str!("../../../../assets/quick/read-quality-cells.R");
    let log = project.join("results/reads/logs/read-quality.log");
    let redirect = fs::File::create(log)?;
    let mut command = Command::new(rscript);
    command
        .args(["--vanilla", "-e", script, summary::TABLE])
        .current_dir(project)
        .env_remove("R_HOME")
        .env_remove("R_LIBS")
        .env_remove("R_LIBS_USER")
        .env_remove("R_LIBS_SITE")
        .stdout(redirect.try_clone()?)
        .stderr(redirect);
    let status = super::wait(&mut command, &run::check_stop)?;
    let names = [
        (
            "single-cell-library-sizes".to_owned(),
            "Cells found per library".to_owned(),
        ),
        (
            "single-cell-genes-per-cell".to_owned(),
            "Median genes per cell".to_owned(),
        ),
    ]
    .into_iter()
    .chain(rows.iter().map(|row| {
        (
            format!("barcode-rank-{}", row.sample),
            format!("Barcode rank for {}", row.sample),
        )
    }));
    let figures = names
        .filter_map(|(name, title)| {
            let file = format!("results/figures/{name}.png");
            (project.join(&file).is_file()).then_some(GuidedFigure {
                file,
                label: title,
                plot: None,
                table: None,
            })
        })
        .collect();
    let notes = if status.success() {
        Vec::new()
    } else {
        vec![
            "R stopped while drawing the read quality figures. Open the job log for details."
                .into(),
        ]
    };
    Ok((figures, notes))
}

pub(in crate::quick::reads) fn methods(
    analysis: &GuidedAnalysis,
    done: &[&GuidedStep],
) -> Option<String> {
    let reads = analysis.reads.as_ref()?;
    let reference = reads.reference.as_ref()?;
    let quality = summary::saved(analysis)?;
    let tools = reads
        .tools
        .iter()
        .map(|tool| format!("{} {}", tool.name, tool.version))
        .collect::<Vec<_>>()
        .join(", ");
    use sandhill_proto::ReadsReferenceOrigin;
    let source = match reference.origin {
        ReadsReferenceOrigin::Gencode | ReadsReferenceOrigin::Ensembl { .. } => format!(
            "{} {} release {} ({})",
            reference.organism_name(),
            reference.origin.provider(),
            reference.release,
            reference.genome
        ),
        ReadsReferenceOrigin::Files { .. } => format!(
            "the user-supplied reference {} ({})",
            reference.organism_name(),
            reference.release
        ),
    };
    let mut text = format!(
        "Single-cell reads were counted with {tools} using {source}. Gene models were restricted to sequences in the genome FASTA. Sandhill applied 10x's protein-coding, long noncoding and immune gene selection and excluded tagged readthrough transcripts."
    );
    match reference.origin {
        ReadsReferenceOrigin::Gencode
            if reference.organism == sandhill_proto::ReadsOrganism::Human =>
        {
            text.push_str(" Duplicate human chrY pseudoautosomal gene models were excluded.");
        }
        ReadsReferenceOrigin::Ensembl { .. } => {
            text.push_str(" Ensembl's equivalent long noncoding RNA types were included.");
        }
        ReadsReferenceOrigin::Files { .. } => {
            text.push_str(" The gene selection used types where provided. Untyped genes with matching exons were eligible.");
        }
        _ => {}
    }
    text.push_str(" Counts from exons, introns and ambiguous regions were added as whole molecules. Sandhill called cells with ordmag followed by EmptyDrops_CR when enough background barcodes were present. Raw droplet matrices were retained alongside filtered matrices.\n");
    for sample in &quality.samples {
        let Some(cells) = &sample.cells else { continue };
        let list = cells.kit.barcode_name();
        let _ = write!(
            text,
            " {} used {} and barcode list {}. Sandhill found {} cells from {} read pairs.",
            sample.sample,
            cells.kit.label(),
            list,
            cells.called,
            sample.reads.unwrap_or_default()
        );
    }
    let mut joined = std::collections::BTreeMap::<_, Vec<_>>::new();
    for row in &reads.selection.samples {
        if quality
            .samples
            .iter()
            .any(|library| library.sample == row.name)
            && analysis.inputs.iter().any(|input| {
                input.role == sandhill_proto::GuidedInputRole::CellRanger
                    && input.sample.as_deref() == Some(row.sample_name())
                    && input.file.starts_with("results/reads/samples/")
            })
        {
            joined
                .entry(row.sample_name())
                .or_default()
                .push(row.name.as_str());
        }
    }
    for (name, members) in joined {
        if members.len() > 1 {
            let _ = write!(
                text,
                " Libraries assigned to {name} were counted separately, then joined with a different barcode suffix for each library."
            );
        }
    }
    for left in done.iter().flat_map(|step| &step.left_out) {
        let _ = write!(text, " {} was left out ({}) .", left.sample, left.reason);
    }
    text.push_str(" [simpleaf and alevin-fry](https://doi.org/10.1038/s41592-022-01408-3) · [EmptyDrops](https://doi.org/10.1186/s13059-019-1662-y)");
    Some(text)
}
