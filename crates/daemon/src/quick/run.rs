//! Running a Quick Tools template in an R session: the code that defines
//! the templates once per session (quietly), the one visible line each run
//! shows, its result, the plain sentence about a plot, and `steps.R`.

use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use sandhill_proto::{
    GEO_SYMBOL_COLUMN, GUIDED_RECORD, GeneIds, GuidedCheck, GuidedFigure, GuidedInputRole,
    GuidedLanguage, GuidedOutcome, GuidedStepId, Known, QuickColumn, QuickComparison, QuickDeBatch,
    QuickDifferentialInfo, QuickDifferentialTable, QuickGeneSets, QuickPlot, QuickPlotBatch,
    QuickProblem, QuickRequest, QuickResult, QuickSettings, QuickTable, QuickTableKind,
    QuickValues, SC_CLUSTER_NAMES, SC_PYTHON_CLUSTERED, SC_PYTHON_FILTERED, SC_PYTHON_MARKERS,
    SC_PYTHON_NAMED, SC_PYTHON_NORMALISED, ScPythonClustering, ScSample, hex,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::cell_ranger;
use super::folder::inside;
use super::staged::Stage;
use super::{guided, scsa};

/// The templates (`assets/quick/quick.R`, with RT-qPCR's `qpcr.R`, a
/// Western blot's `blots.R` and the statistics engine's `stats.R`).
pub const SCRIPT: &str = concat!(
    include_str!("../../assets/quick/combat_ref.R"),
    "\n",
    include_str!("../../assets/quick/qpcr.R"),
    "\n",
    include_str!("../../assets/quick/blots.R"),
    "\n",
    include_str!("../../assets/quick/stats.R"),
    "\n",
    // Saved runs source this script directly in the user's workspace.
    // Keep the planner's helpers in the enclosing environment of the
    // dispatcher, even without define_code's private kernel environment.
    "sandhill_quick <- local({\n",
    include_str!("../../assets/quick/sample-assay.R"),
    "\n",
    include_str!("../../assets/quick/sample-visits.R"),
    "\n",
    include_str!("../../assets/quick/sample-events.R"),
    "\n",
    include_str!("../../assets/quick/sample-groups.R"),
    "\n",
    include_str!("../../assets/quick/sample-size.R"),
    "\n",
    include_str!("../../assets/quick/quick.R"),
    "\nsandhill_quick\n})\n",
);

/// What a visible line calls: it runs the request and prints the answer
/// after its token. With `answer`, a file, the answer lies there too, for
/// a daemon that wasn't there to hear it, and one beside it (`BEGUN`) says
/// that the request got here at all (`server/guide_runs.rs`).
const CALL: &str = r#"function(json, token, directory = NULL, figures = NULL, answer = NULL, genesets = NULL) {
  if (!is.null(answer)) try(suppressWarnings(file.create(paste0(answer, ".begun"))), silent = TRUE)
  keep <- function(name, value) {
    if (is.null(answer)) return(invisible(NULL))
    value <- structure(list(value), names = name)
    try(suppressWarnings({
      new <- paste0(answer, ".new")
      connection <- base::file(new, "wb")
      tryCatch(
        writeLines(enc2utf8(to_json(value)), connection, useBytes = TRUE),
        finally = close(connection)
      )
      file.rename(new, answer)
    }), silent = TRUE)
    invisible(NULL)
  }
  # As the kernel itself says it (IRkernel, or Ark with and without rlang),
  # so that an error reads the same whoever heard of it.
  words <- function(e) {
    tryCatch(
      if ("IRkernel" %in% loadedNamespaces()) {
        toString(e)
      } else if (requireNamespace("rlang", quietly = TRUE)) {
        if (!inherits(e, "rlang_error")) e <- rlang::catch_cnd(rlang::entrace(e))
        rlang::cnd_message(e, prefix = TRUE)
      } else {
        paste0("Error:\n", conditionMessage(e))
      },
      error = function(unsaid) conditionMessage(e)
    )
  }
  to_json <- function(value) {
    as.character(jsonlite::toJSON(value, auto_unbox = TRUE, null = "null", na = "null", digits = NA))
  }
  request <- jsonlite::fromJSON(json, simplifyVector = FALSE)
  if (!is.null(directory)) request$directory <- directory
  if (!is.null(genesets)) request$kept_genesets <- genesets
  if (!is.null(figures)) {
    request$figure_directory <- figures$directory
    request$figure_prefix <- figures$prefix
    request$figure_name <- figures$name
    request$figure_label <- figures$label
    request$figure_relative <- figures$relative
    request$figure_quiet <- figures$quiet
    request$figure_format <- figures$format
    request$figure_width <- figures$width
    request$figure_height <- figures$height
    request$figure_dpi <- figures$dpi
  }
  result <- tryCatch(
    withCallingHandlers(sandhill_quick(request), error = function(e) {
      if (!inherits(e, "sandhill_missing_packages")) keep("error", words(e))
    }),
    sandhill_missing_packages = function(e) {
      list(problem = list(message = conditionMessage(e), missing_packages = I(e$packages)))
    }
  )
  keep("reply", result)
  text <- to_json(result)
  cat("\nSANDHILL_QUICK_", token, ":", text, "\n", sep = "")
  invisible(NULL)
}"#;

fn digest() -> String {
    // Worked out once: it is asked for with every request.
    static DIGEST: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    DIGEST
        .get_or_init(|| {
            let digest = Sha256::new().chain_update(SCRIPT).chain_update(CALL);
            hex(&digest.finalize())[..16].to_string()
        })
        .clone()
}

/// A string as R writes one, in double quotes.
fn r_string(text: &str) -> String {
    serde_json::to_string(text).expect("a string always serializes")
}

/// A string in single quotes, as the visible line shows JSON.
fn r_single(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('\'');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

/// Quiet code that prints `TRUE` when this version of the templates is
/// already in the session: a few bytes, where [`define_code`] carries all
/// of them each time.
pub fn defined_code() -> String {
    let digest = digest();
    format!(
        r#"cat(identical(get0(".sandhill_quick_digest", envir = globalenv(), inherits = FALSE), "{digest}") && is.function(get0(".sandhill_quick", envir = globalenv(), inherits = FALSE)))"#
    )
}

/// What the timings call a request: `quick_run differential`, a plot by
/// its name (`quick_run plot volcano`).
pub fn timing_name(request: &QuickRequest) -> String {
    let value = serde_json::to_value(request).unwrap_or_default();
    let action = value["action"].as_str().unwrap_or("request");
    match value["plot"].as_str() {
        Some(plot) => format!("quick_run {action} {plot}"),
        None => format!("quick_run {action}"),
    }
}

/// Quiet code that defines `.sandhill_quick(json, token)` in the session,
/// unless this version of the templates is already there.
pub fn define_code() -> String {
    let digest = digest();
    format!(
        r#"if (!identical(get0(".sandhill_quick_digest", envir = globalenv(), inherits = FALSE), "{digest}")) {{
  assign(".sandhill_quick", local({{
    eval(parse(text = {script}))
    {CALL}
  }}), envir = globalenv())
  assign(".sandhill_quick_digest", "{digest}", envir = globalenv())
}}"#,
        script = r_string(SCRIPT),
    )
}

/// `request` with its file names made full paths inside `folder`.
pub fn resolve(folder: &Path, request: &QuickRequest) -> Result<QuickRequest> {
    let ext = if folder.join(GUIDED_RECORD).is_file() {
        guided::read(folder)?.language.object_extension()
    } else {
        GuidedLanguage::R.object_extension()
    };
    let full =
        |name: &str| -> Result<String> { Ok(inside(folder, name)?.to_string_lossy().into_owned()) };
    Ok(match request {
        QuickRequest::SampleSize { .. } => request.clone(),
        QuickRequest::Sheets { file } => QuickRequest::Sheets { file: full(file)? },
        QuickRequest::CompareGroups { spec, live, record } => {
            let mut spec = spec.as_ref().clone();
            let stem = Path::new(&spec.table)
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(sandhill_proto::quick_table_stem)
                .context("Choose a table of measurements.")?
                .to_string();
            spec.table = full(&spec.table)?;
            spec.output = Some(full(
                spec.output
                    .as_deref()
                    .unwrap_or(&format!("results/stats/{stem}")),
            )?);
            if let Some(figure) = &mut spec.figure {
                if !figure_file(&figure.file) {
                    bail!("Compare Groups draws its figure into results/figures/.");
                }
                figure.relative = figure.file.clone();
                figure.file = full(&figure.file)?;
            }
            QuickRequest::CompareGroups {
                spec: Box::new(spec),
                live: *live,
                record: *record,
            }
        }
        QuickRequest::FigurePage { spec } => {
            // Each panel is its table's own request, resolved as Compare
            // Groups resolves it; the page draws into results/figures/.
            let mut spec = spec.as_ref().clone();
            for panel in &mut spec.panels {
                let QuickRequest::CompareGroups { spec: resolved, .. } = resolve(
                    folder,
                    &QuickRequest::CompareGroups {
                        spec: Box::new(panel.spec.clone()),
                        live: true,
                        record: false,
                    },
                )?
                else {
                    unreachable!("a Compare Groups request resolves as one");
                };
                panel.spec = *resolved;
            }
            if let Some(figure) = &mut spec.figure {
                if !figure_file(&figure.file) {
                    bail!("A figure page is drawn into results/figures/.");
                }
                figure.relative = figure.file.clone();
                figure.file = full(&figure.file)?;
            }
            QuickRequest::FigurePage {
                spec: Box::new(spec),
            }
        }
        QuickRequest::Pairs { table, key, value } => {
            if !r_name(table) {
                bail!("{table} can't be an R variable's name");
            }
            QuickRequest::Pairs {
                table: table.clone(),
                key: key.clone(),
                value: value.clone(),
            }
        }
        QuickRequest::Factors { table, .. } => {
            if !r_name(table) {
                bail!("Choose a sample sheet.");
            }
            request.clone()
        }
        QuickRequest::DeCoefficients { .. } => request.clone(),
        QuickRequest::Differential { table, settings } => {
            if !r_name(table) {
                bail!("Choose a counts table.");
            }
            let mut names = std::collections::HashSet::new();
            if settings.outputs.is_empty()
                || settings
                    .outputs
                    .iter()
                    .map(|out| &out.name)
                    .chain([&settings.normalized])
                    .any(|name| !r_name(name) || name == table || !names.insert(name))
            {
                bail!("Choose a different name for each new table.");
            }
            if settings.directory != "results" {
                bail!("Differential expression tables must be saved in the results folder.");
            }
            let mut settings = settings.clone();
            settings.directory = full(&settings.directory)?;
            if let Some(file) = &settings.library_sizes {
                settings.library_sizes = Some(full(file)?);
            }
            if let Some(file) = &settings.annotation_file {
                settings.annotation_file = Some(full(file)?);
            }
            for name in names {
                inside(folder, &format!("results/{name}.csv"))?;
            }
            QuickRequest::Differential {
                table: table.clone(),
                settings,
            }
        }
        QuickRequest::Load { file, sheet, name } => {
            if !r_name(name) {
                bail!("{name} can't be an R variable's name");
            }
            QuickRequest::Load {
                file: full(file)?,
                sheet: sheet.clone(),
                name: name.clone(),
            }
        }
        QuickRequest::LoadGeoCounts {
            file,
            annotation,
            name,
            fallback_organism,
        } => {
            if !r_name(name) {
                bail!("{name} can't be an R variable's name");
            }
            if let Some(organism) = fallback_organism
                && sandhill_proto::symbols_package(organism).is_none()
            {
                bail!("Gene symbols are available for human and mouse.");
            }
            let annotation = annotation
                .as_deref()
                .map(|file| {
                    let root = folder.canonicalize()?;
                    sc_path(sc_read_at(&root, &inside(&root, file)?)?)
                })
                .transpose()?;
            QuickRequest::LoadGeoCounts {
                file: full(file)?,
                annotation,
                name: name.clone(),
                fallback_organism: fallback_organism.clone(),
            }
        }
        QuickRequest::CombineCounts { files, file, name } => {
            if !r_name(name) || files.len() < 2 {
                bail!("Choose at least two samples and a name for the combined table.");
            }
            let at = inside(folder, file)?;
            let results = super::folder::results(folder)?;
            if at.parent() != Some(results.as_path())
                || at.extension().and_then(|s| s.to_str()) != Some("csv")
                || !matches!(std::fs::symlink_metadata(&at), Err(err) if err.kind() == std::io::ErrorKind::NotFound)
            {
                bail!("Choose a new CSV file in the session's results folder.");
            }
            let mut seen = std::collections::HashSet::with_capacity(files.len());
            let files = files
                .iter()
                .map(|file| {
                    let at = inside(folder, file)?;
                    if !at.is_file() || !seen.insert(std::fs::canonicalize(&at)?) {
                        bail!("Each sample needs its own counts file in the session.");
                    }
                    Ok(at.to_string_lossy().into_owned())
                })
                .collect::<Result<_>>()?;
            QuickRequest::CombineCounts {
                files,
                file: at.to_string_lossy().into_owned(),
                name: name.clone(),
            }
        }
        QuickRequest::Plot {
            plot,
            table,
            settings,
            output,
        } => {
            if !r_name(table) || output.as_deref().is_some_and(|o| !r_name(o)) {
                bail!("not an R variable's name");
            }
            let mut settings = settings.clone();
            if let Some(file) = &settings.library_sizes {
                settings.library_sizes = Some(full(file)?);
            }
            // A Signal figure's tracks, as the run's record has them.
            if let Some(signal) = settings.signal.as_mut() {
                for track in &mut signal.tracks {
                    track.path = full(&track.path)?;
                }
            }
            QuickRequest::Plot {
                plot: *plot,
                table: table.clone(),
                settings,
                output: output.clone(),
            }
        }
        QuickRequest::Workbook {
            path,
            readme,
            sheets,
        } => {
            if sheets.iter().any(|(_, variable)| !r_name(variable)) {
                bail!("not an R variable's name");
            }
            let at = sc_write_at(&folder.canonicalize()?, path, "xlsx")?;
            QuickRequest::Workbook {
                path: at.to_string_lossy().into_owned(),
                readme: readme.clone(),
                sheets: sheets.clone(),
            }
        }
        QuickRequest::Symbols {
            table,
            column,
            ids,
            organism,
            output,
        } => {
            if !r_name(table) {
                bail!("{table} can't be an R variable's name");
            }
            if !matches!(ids, GeneIds::Ensembl | GeneIds::Entrez) {
                bail!("gene symbols come from Ensembl or Entrez IDs");
            }
            if sandhill_proto::symbols_package(organism).is_none() {
                bail!("gene symbols are available for human and mouse");
            }
            if output
                .as_deref()
                .is_some_and(|o| o.is_empty() || o.len() > 64)
            {
                bail!("not a column name");
            }
            QuickRequest::Symbols {
                table: table.clone(),
                column: column.clone(),
                ids: *ids,
                organism: organism.clone(),
                output: output.clone(),
            }
        }
        QuickRequest::Quality { table, settings } => {
            if !r_name(table) {
                bail!("Choose a counts table.");
            }
            let mut settings = settings.clone();
            if let Some(file) = &settings.library_sizes {
                settings.library_sizes = Some(full(file)?);
            }
            QuickRequest::Quality {
                table: table.clone(),
                settings,
            }
        }
        QuickRequest::QpcrCompare { table, settings } => {
            if !r_name(table) || !r_name(&settings.output) || settings.output == *table {
                bail!("Choose the samples' table and a name for the fold changes.");
            }
            let mut settings = settings.clone();
            settings.file = full(if settings.blots {
                sandhill_proto::BLOTS_COMPARE
            } else {
                sandhill_proto::QPCR_FOLD_CHANGES
            })?;
            QuickRequest::QpcrCompare {
                table: table.clone(),
                settings,
            }
        }
        QuickRequest::AtacNearby { table, settings } => {
            if !r_name(table) || !r_name(&settings.output) || settings.output == *table {
                bail!("Choose the region counts and a name for the nearest genes.");
            }
            let paths = crate::quick::reads::pipeline::atac_guide::paths(folder)?;
            let mut settings = settings.clone();
            settings.regions = full(sandhill_proto::ATAC_REGIONS)?;
            settings.directory = full(sandhill_proto::ATAC_NEARBY_DIR)?;
            settings.gtf = paths.gtf.to_string_lossy().into_owned();
            settings.gene_table = paths.gene_table.to_string_lossy().into_owned();
            if settings.promoter == 0 {
                settings.promoter = sandhill_proto::ATAC_PROMOTER;
            }
            QuickRequest::AtacNearby {
                table: table.clone(),
                settings,
            }
        }
        QuickRequest::AtacMotifs { table, settings } => {
            if !r_name(table) || !r_name(&settings.output) || settings.output == *table {
                bail!("Choose the changed regions and a name for the motifs.");
            }
            let paths = crate::quick::reads::pipeline::atac_guide::paths(folder)?;
            let genome = paths
                .genome
                .as_deref()
                .context("nf-core's copy of the genome isn't in the results. Find the peaks again to make it.")?;
            let mut settings = settings.clone();
            settings.regions = full(sandhill_proto::ATAC_REGIONS)?;
            settings.genome = full(genome)?;
            settings.human = paths.human;
            settings.jaspar = full(sandhill_proto::JASPAR_FILE)?;
            settings.jaspar_url = sandhill_proto::JASPAR_URL.into();
            settings.jaspar_bytes = sandhill_proto::JASPAR_BYTES;
            settings.jaspar_md5 = sandhill_proto::JASPAR_MD5.into();
            settings.directory = full(&format!(
                "{}/{}",
                sandhill_proto::ATAC_MOTIFS_DIR,
                settings.output
            ))?;
            if settings.per_bin == 0 {
                settings.per_bin = sandhill_proto::ATAC_MOTIFS_PER_BIN;
            }
            if settings.cores == 0 {
                settings.cores =
                    std::thread::available_parallelism().map_or(1, |n| n.get().min(4) as u32);
            }
            QuickRequest::AtacMotifs {
                table: table.clone(),
                settings,
            }
        }
        QuickRequest::Enrich { table, settings } => {
            if !r_name(table) {
                bail!("Choose a differential expression results table.");
            }
            let wanted = if settings.choices.method.is_gsea() {
                1
            } else {
                2
            };
            if settings.tables.len() != wanted {
                bail!(
                    "Over-representation makes two tables, for the genes higher and lower, and GSEA one."
                );
            }
            let mut names = std::collections::HashSet::new();
            if settings
                .tables
                .iter()
                .chain([&settings.object])
                .any(|name| !r_name(name) || name == table || !names.insert(name))
            {
                bail!("Choose a different name for each new table.");
            }
            if sandhill_proto::symbols_package(&settings.organism).is_none() {
                bail!("Pathways are available for human and mouse genes only.");
            }
            if settings.directory != "results" {
                bail!("Pathway tables must be saved in the results folder.");
            }
            for name in &settings.tables {
                inside(folder, &format!("results/{name}.csv"))?;
            }
            inside(folder, &format!("results/{}.rds", settings.object))?;
            let choices = &settings.choices;
            if !(choices.term_padj > 0. && choices.term_padj <= 1.) {
                bail!("Choose an adjusted p-value cutoff for terms between 0 and 1.");
            }
            if choices.min_size == 0 || choices.min_size > choices.max_size {
                bail!(
                    "Choose gene set sizes of at least 1, the smallest no larger than the largest."
                );
            }
            let mut settings = settings.clone();
            if settings.choices.sets == QuickGeneSets::Gmt {
                let gmt = settings
                    .choices
                    .gmt
                    .as_deref()
                    .context("Choose a GMT file of gene symbols.")?;
                let (at, _) = project_gmt(folder, gmt, true)?;
                settings.choices.gmt = Some(at.to_string_lossy().into_owned());
            }
            settings.directory = full(&settings.directory)?;
            QuickRequest::Enrich {
                table: table.clone(),
                settings,
            }
        }
        QuickRequest::ScRead { samples } => QuickRequest::ScRead {
            samples: sc_samples(&folder.canonicalize()?, samples)?,
        },
        QuickRequest::ScQuality {
            samples,
            cutoffs,
            output,
        } => {
            if [
                Some(cutoffs.lower_mads),
                Some(cutoffs.upper_mads),
                cutoffs.min_genes,
                cutoffs.min_counts,
            ]
            .into_iter()
            .flatten()
            .any(|n| !n.is_finite() || n < 0.)
                || [
                    Some(cutoffs.max_mito),
                    Some(cutoffs.max_hb),
                    cutoffs.max_ribo,
                ]
                .into_iter()
                .flatten()
                .any(|n| !(0. ..=100.).contains(&n))
            {
                bail!("Choose non-negative quality cutoffs and percentages between 0 and 100.");
            }
            let root = folder.canonicalize()?;
            QuickRequest::ScQuality {
                samples: sc_samples(&root, samples)?,
                cutoffs: *cutoffs,
                output: sc_path(sc_write_at(&root, output, ext)?)?,
            }
        }
        QuickRequest::ScQualityPython {
            samples,
            cutoffs,
            output,
        } => {
            if [cutoffs.min_counts, cutoffs.min_genes]
                .into_iter()
                .any(|n| !n.is_finite() || n < 0.)
                || !(0. ..=100.).contains(&cutoffs.max_mito)
            {
                bail!(
                    "Choose non-negative quality cutoffs and a mitochondrial percentage between 0 and 100."
                );
            }
            let root = folder.canonicalize()?;
            if sc_relative(&root, output)? != SC_PYTHON_FILTERED {
                bail!("The Python Quality check saves {SC_PYTHON_FILTERED}.");
            }
            QuickRequest::ScQualityPython {
                samples: sc_samples(&root, samples)?,
                cutoffs: *cutoffs,
                output: sc_path(sc_write_at(&root, output, "h5ad")?)?,
            }
        }
        QuickRequest::ScNormalisePython {
            input,
            settings,
            output,
        } => {
            if settings.variable_genes == 0 || settings.dims == 0 {
                bail!("Choose a positive number of variable genes and PCA dimensions.");
            }
            let (input, output) = sc_python_pair(
                folder,
                input,
                SC_PYTHON_FILTERED,
                output,
                SC_PYTHON_NORMALISED,
            )?;
            QuickRequest::ScNormalisePython {
                input,
                settings: *settings,
                output,
            }
        }
        QuickRequest::ScClusterPython {
            input,
            settings,
            output,
        } => {
            if let ScPythonClustering::Fixed { resolution } = settings
                && (!resolution.is_finite() || *resolution <= 0.)
            {
                bail!("Choose a Leiden resolution greater than zero.");
            }
            let (input, output) = sc_python_pair(
                folder,
                input,
                SC_PYTHON_NORMALISED,
                output,
                SC_PYTHON_CLUSTERED,
            )?;
            QuickRequest::ScClusterPython {
                input,
                settings: *settings,
                output,
            }
        }
        QuickRequest::ScCluster {
            input,
            settings,
            output,
        } => {
            if !(1..=50).contains(&settings.dims) {
                bail!("Choose between 1 and 50 PCA dimensions.");
            }
            if !settings.resolution.is_finite() || settings.resolution < 0. {
                bail!("Choose a non-negative clustering resolution.");
            }
            let (input, output) = sc_object_pair(&folder.canonicalize()?, input, output, ext)?;
            QuickRequest::ScCluster {
                input,
                settings: *settings,
                output,
            }
        }
        QuickRequest::ScMarkers { input, table } => {
            if !r_name(table)
                || table.eq_ignore_ascii_case("sc_cluster_names")
                || matches!(
                    table.as_str(),
                    "sc" | "if"
                        | "else"
                        | "repeat"
                        | "while"
                        | "function"
                        | "for"
                        | "in"
                        | "next"
                        | "break"
                        | "TRUE"
                        | "FALSE"
                        | "NULL"
                        | "Inf"
                        | "NaN"
                        | "NA"
                        | "NA_integer_"
                        | "NA_real_"
                        | "NA_complex_"
                        | "NA_character_"
                )
            {
                bail!("Choose a different R table name for the marker genes.");
            }
            let root = folder.canonicalize()?;
            sc_write_at(&root, &format!("results/{table}.csv"), "csv")?;
            QuickRequest::ScMarkers {
                input: sc_path(sc_object(&root, input, ext)?)?,
                table: table.clone(),
            }
        }
        QuickRequest::ScMarkersPython { input } => {
            let root = folder.canonicalize()?;
            sc_write_at(&root, SC_PYTHON_MARKERS, "csv")?;
            QuickRequest::ScMarkersPython {
                input: sc_python_input(&root, input, SC_PYTHON_CLUSTERED)?,
            }
        }
        QuickRequest::ScSuggestScsa { input, species } => {
            let root = folder.canonicalize()?;
            scsa::destination(&root)?;
            sc_write_at(&root, SC_PYTHON_MARKERS, "csv")?;
            QuickRequest::ScSuggestScsa {
                input: sc_python_input(&root, input, SC_PYTHON_CLUSTERED)?,
                species: *species,
            }
        }
        QuickRequest::ScNames {
            input,
            names,
            output,
        } => {
            let root = folder.canonicalize()?;
            sc_write_at(&root, "results/sc_cluster_names.csv", "csv")?;
            let (input, output) = sc_object_pair(&root, input, output, ext)?;
            QuickRequest::ScNames {
                input,
                names: names.clone(),
                output,
            }
        }
        QuickRequest::ScNamesPython {
            input,
            names,
            output,
        } => {
            let root = folder.canonicalize()?;
            if sc_relative(&root, output)? != SC_PYTHON_NAMED {
                bail!("This step saves {SC_PYTHON_NAMED}.");
            }
            sc_write_at(&root, SC_CLUSTER_NAMES, "csv")?;
            QuickRequest::ScNamesPython {
                input: sc_python_input(&root, input, SC_PYTHON_CLUSTERED)?,
                names: names.clone(),
                output: sc_path(sc_write_at(&root, output, "h5ad")?)?,
            }
        }
        QuickRequest::ScCompare {
            input,
            samples,
            conditions,
            settings,
            output,
            directory,
        } => {
            let root = folder.canonicalize()?;
            let directory = sc_output_dir(&root, directory, PSEUDOBULK)?;
            let cutoffs = settings.cutoffs;
            if settings.min_cells == 0 || !valid_cutoffs(cutoffs) {
                bail!(
                    "Choose at least one cell per sample, an adjusted p-value cutoff above 0 and at most 1, and a non-negative log2 fold change cutoff."
                );
            }
            let (input, output) = sc_object_pair(&root, input, output, ext)?;
            QuickRequest::ScCompare {
                input,
                samples: sc_compare_samples(&root, samples)?,
                conditions: conditions.clone(),
                settings: *settings,
                output,
                directory,
            }
        }
        QuickRequest::ScComparePython {
            input,
            samples,
            conditions,
            settings,
            directory,
        } => {
            if settings.min_cells == 0 || !valid_cutoffs(settings.cutoffs) {
                bail!(
                    "Choose at least one cell per sample, an adjusted p-value cutoff above 0 and at most 1, and a non-negative log2 fold change cutoff."
                );
            }
            let root = folder.canonicalize()?;
            QuickRequest::ScComparePython {
                input: sc_python_input(&root, input, SC_PYTHON_NAMED)?,
                directory: sc_output_dir(&root, directory, PSEUDOBULK)?,
                samples: sc_compare_samples(&root, samples)?,
                conditions: conditions.clone(),
                settings: *settings,
            }
        }
        QuickRequest::ScPathways {
            input,
            organism,
            cutoffs,
            settings,
            directory,
        } => {
            if sandhill_proto::symbols_package(organism).is_none() {
                bail!("Choose human or mouse genes for Pathways.");
            }
            if !matches!(
                settings.db.as_str(),
                "GO_BP" | "GO_CC" | "GO_MF" | "KEGG" | "Reactome" | "WikiPathway" | "TRRUST"
            ) {
                bail!("Choose a gene set database for Pathways.");
            }
            if !valid_cutoffs(*cutoffs)
                || !(settings.term_padj > 0. && settings.term_padj <= 1.)
                || settings.min_size == 0
                || settings.min_size > settings.max_size
            {
                bail!(
                    "Choose valid gene and term cutoffs, and gene set sizes of at least 1, the smallest no larger than the largest."
                );
            }
            let root = folder.canonicalize()?;
            let directory = sc_output_dir(&root, directory, SC_PATHWAYS)?;
            sc_output_dir(&root, SC_GENESETS, SC_GENESETS)?;
            QuickRequest::ScPathways {
                input: sc_path(sc_object(&root, input, ext)?)?,
                organism: organism.clone(),
                cutoffs: *cutoffs,
                settings: settings.clone(),
                directory,
            }
        }
        QuickRequest::ScPathwaysPython {
            organism,
            settings,
            directory,
        } => {
            if !super::pathway_libraries::supports(settings.library, *organism) {
                bail!("Choose a Pathways library offered for this organism.");
            }
            if !(settings.term_padj > 0. && settings.term_padj <= 1.)
                || settings.min_size == 0
                || settings.min_size > settings.max_size
            {
                bail!(
                    "Choose an adjusted p-value cutoff above 0 and at most 1, and gene set sizes of at least 1, the smallest no larger than the largest."
                );
            }
            let root = folder.canonicalize()?;
            sc_output_dir(&root, SC_GENESETS, SC_GENESETS)?;
            QuickRequest::ScPathwaysPython {
                organism: *organism,
                settings: *settings,
                directory: sc_output_dir(&root, directory, SC_PATHWAYS)?,
            }
        }
    })
}

pub(super) const PSEUDOBULK: &str = "results/pseudobulk";
pub(super) const SC_PATHWAYS: &str = "results/pathways";
pub(super) const SC_GENESETS: &str = "results/genesets";
pub(super) const FIGURES: &str = "results/figures";

fn valid_cutoffs(cutoffs: sandhill_proto::QuickCutoffs) -> bool {
    cutoffs.padj > 0. && cutoffs.padj <= 1. && cutoffs.lfc.is_finite() && cutoffs.lfc >= 0.
}

fn sc_output_dir(root: &Path, directory: &str, expected: &str) -> Result<String> {
    super::folder::results(root)?;
    let output = root.join(expected);
    if sc_relative(root, directory)? != expected
        || !match fs::symlink_metadata(&output) {
            Ok(info) => info.is_dir(),
            Err(err) => err.kind() == std::io::ErrorKind::NotFound,
        }
    {
        bail!("Choose a folder for {expected} inside the analysis.");
    }
    sc_path(output)
}

fn sc_samples(root: &Path, samples: &[ScSample]) -> Result<Vec<ScSample>> {
    if samples.is_empty() {
        bail!("Choose at least one filtered Cell Ranger matrix.");
    }
    let analysis = root
        .join(GUIDED_RECORD)
        .is_file()
        .then(|| guided::read(root))
        .transpose()?;
    let mut names = std::collections::HashSet::with_capacity(samples.len());
    samples
        .iter()
        .map(|sample| {
            if sample.name.trim().is_empty() || !names.insert(&sample.name) {
                bail!("Each single-cell sample needs a different name.");
            }
            cell_ranger::reject_raw(Path::new(&sample.path))?;
            let relative = sc_relative(root, &sample.path)?;
            let path = inside(root, relative)?;
            // Only a recorded Cell Ranger input may link outside the
            // project. Keep the project path for R and its replay.
            let linked = if let Some(input) = analysis.as_ref().and_then(|analysis| {
                analysis.inputs.iter().find(|input| {
                    input.role == GuidedInputRole::CellRanger && input.file == relative
                })
            }) {
                guided::input_link(root, input)?.is_some()
            } else {
                false
            };
            let at = if linked {
                path.canonicalize()?
            } else {
                sc_read_at(root, &path)?
            };
            cell_ranger::reject_raw(&at)?;
            if !cell_ranger::is_h5(&path) {
                let files = cell_ranger::matrix_files(&at).with_context(|| {
                    format!(
                        "{} isn't a filtered Cell Ranger .h5 file or matrix folder.",
                        sample.path
                    )
                })?;
                for file in files {
                    let entry = if linked {
                        at.join(file).canonicalize()?
                    } else {
                        sc_read_at(root, &at.join(file))?
                    };
                    cell_ranger::reject_raw(&entry)?;
                }
            }
            Ok(ScSample {
                path: sc_path(path)?,
                name: sample.name.clone(),
                condition: sample.condition.clone(),
            })
        })
        .collect()
}

fn sc_relative<'a>(root: &Path, file: &'a str) -> Result<&'a str> {
    let path = Path::new(file);
    if path.is_relative() {
        return Ok(file);
    }
    let relative = path.strip_prefix(root).ok().or_else(|| {
        // Resolve the project prefix only. The rest can be a recorded input
        // link or the name of an output that does not exist yet.
        if path
            .components()
            .any(|part| part == std::path::Component::ParentDir)
        {
            return None;
        }
        let root = root.canonicalize().ok()?;
        let project = path
            .ancestors()
            .filter(|parent| parent.canonicalize().is_ok_and(|resolved| resolved == root))
            .last()?;
        path.strip_prefix(project).ok()
    });
    relative
        .and_then(Path::to_str)
        .with_context(|| format!("{file} isn't inside the analysis folder."))
}

fn sc_read_at(root: &Path, path: &Path) -> Result<PathBuf> {
    let at = path.canonicalize().with_context(|| {
        format!(
            "{} couldn't be found in the analysis folder.",
            path.display()
        )
    })?;
    super::folder::named(root, &at)
        .with_context(|| format!("{} isn't inside the analysis folder.", path.display()))
}

fn sc_object(root: &Path, input: &str, extension: &str) -> Result<PathBuf> {
    let at = sc_read_at(root, &inside(root, sc_relative(root, input)?)?)?;
    if Path::new(input)
        .extension()
        .is_none_or(|ext| ext != extension)
        || !at.is_file()
    {
        bail!("{input} isn't a saved single-cell .{extension} file.");
    }
    Ok(at)
}

fn sc_write_at(root: &Path, file: &str, extension: &str) -> Result<PathBuf> {
    let results = super::folder::results(root)?;
    let at = inside(root, sc_relative(root, file)?)?;
    let real = results.canonicalize()?;
    let valid_parent = || {
        at.parent()
            .and_then(|p| p.canonicalize().ok())
            .is_some_and(|parent| parent.is_dir() && parent.starts_with(&real))
    };
    if !at.starts_with(&results)
        || at.extension().is_none_or(|ext| ext != extension)
        || !valid_parent()
        || !match fs::symlink_metadata(&at) {
            Ok(info) => info.is_file(),
            Err(err) => err.kind() == std::io::ErrorKind::NotFound,
        }
    {
        bail!("Choose a .{extension} file in the analysis's results folder.");
    }
    Ok(at)
}

fn sc_path(path: PathBuf) -> Result<String> {
    path.into_os_string()
        .into_string()
        .ok()
        .context("a file name in the analysis folder can't be read")
}

fn sc_python_pair(
    folder: &Path,
    input: &str,
    expected_input: &str,
    output: &str,
    expected_output: &str,
) -> Result<(String, String)> {
    let root = folder.canonicalize()?;
    if sc_relative(&root, input)? != expected_input
        || sc_relative(&root, output)? != expected_output
    {
        bail!("This step reads {expected_input} and saves {expected_output}.");
    }
    Ok((
        sc_path(sc_object(&root, input, "h5ad")?)?,
        sc_path(sc_write_at(&root, output, "h5ad")?)?,
    ))
}

fn sc_python_input(root: &Path, input: &str, expected: &str) -> Result<String> {
    if sc_relative(root, input)? != expected {
        bail!("This step reads {expected}.");
    }
    sc_write_at(root, input, "h5ad")?;
    sc_path(sc_object(root, input, "h5ad")?)
}

fn sc_compare_samples(root: &Path, samples: &[ScSample]) -> Result<Vec<ScSample>> {
    let mut samples = samples.to_vec();
    for sample in &mut samples {
        // The saved object already includes the cells. The paths document
        // which samples were used and stay relative to the analysis.
        let path = sc_relative(root, &sample.path)?;
        inside(root, path)?;
        sample.path = path.to_owned();
    }
    Ok(samples)
}

fn sc_object_pair(
    root: &Path,
    input: &str,
    output: &str,
    extension: &str,
) -> Result<(String, String)> {
    let input = sc_object(root, input, extension)?;
    let output = sc_write_at(root, output, extension)?;
    if output == input {
        bail!("Choose a different .{extension} file for this step's result.");
    }
    Ok((sc_path(input)?, sc_path(output)?))
}

/// `request` as `steps.R` and the guided record keep it, so they run
/// wherever the folder goes: absolute single-cell paths inside the folder
/// become relative, and a GMT file from outside is used by its copy in `data/`.
pub fn recorded(folder: &Path, request: &QuickRequest) -> Result<QuickRequest> {
    let mut request = request.clone();
    // A Compare Groups worked out live and recorded replays as a plain run.
    if let QuickRequest::CompareGroups { live, record, .. } = &mut request {
        *live = false;
        *record = false;
    }
    if matches!(
        request,
        QuickRequest::AtacNearby { .. } | QuickRequest::AtacMotifs { .. }
    ) {
        // As resolved, with the analysis's own files relative to it; the
        // reference's annotation and gene table stay where they are kept.
        let resolved = resolve(folder, &request)?;
        let root = folder.canonicalize()?;
        let relative = |path: &mut String| {
            if let Ok(rest) = Path::new(path.as_str())
                .strip_prefix(&root)
                .or_else(|_| Path::new(path.as_str()).strip_prefix(folder))
            {
                *path = rest.to_string_lossy().into_owned();
            }
        };
        request = match resolved {
            QuickRequest::AtacNearby {
                table,
                mut settings,
            } => {
                relative(&mut settings.regions);
                relative(&mut settings.directory);
                QuickRequest::AtacNearby { table, settings }
            }
            QuickRequest::AtacMotifs {
                table,
                mut settings,
            } => {
                for path in [
                    &mut settings.regions,
                    &mut settings.genome,
                    &mut settings.jaspar,
                    &mut settings.directory,
                ] {
                    relative(path);
                }
                QuickRequest::AtacMotifs { table, settings }
            }
            other => other,
        };
        return Ok(request);
    }
    // RT-qPCR's fold changes are written where the analysis keeps them.
    if let QuickRequest::QpcrCompare { settings, .. } = &mut request {
        settings.file = if settings.blots {
            sandhill_proto::BLOTS_COMPARE
        } else {
            sandhill_proto::QPCR_FOLD_CHANGES
        }
        .into();
        return Ok(request);
    }
    if let QuickRequest::Enrich { settings, .. } = &mut request
        && settings.choices.sets == QuickGeneSets::Gmt
        && let Some(gmt) = settings.choices.gmt.as_deref()
        && Path::new(gmt).is_absolute()
    {
        let (_, relative) = project_gmt(folder, gmt, false)?;
        settings.choices.gmt = Some(relative);
    }
    let relative = |file: &mut String| -> Result<()> {
        if Path::new(file).is_absolute() {
            *file = sc_relative(folder, file)?.to_owned();
        }
        Ok(())
    };
    let relative_samples = |samples: &mut [ScSample]| -> Result<()> {
        samples
            .iter_mut()
            .try_for_each(|sample| relative(&mut sample.path))
    };
    match &mut request {
        QuickRequest::LoadGeoCounts {
            file, annotation, ..
        } => {
            relative(file)?;
            if let Some(annotation) = annotation {
                relative(annotation)?;
            }
        }
        QuickRequest::ScRead { samples } => relative_samples(samples)?,
        QuickRequest::ScQuality {
            samples, output, ..
        }
        | QuickRequest::ScQualityPython {
            samples, output, ..
        } => {
            relative_samples(samples)?;
            relative(output)?;
        }
        QuickRequest::ScCluster { input, output, .. }
        | QuickRequest::ScNormalisePython { input, output, .. }
        | QuickRequest::ScClusterPython { input, output, .. }
        | QuickRequest::ScNamesPython { input, output, .. }
        | QuickRequest::ScNames { input, output, .. } => {
            relative(input)?;
            relative(output)?;
        }
        QuickRequest::ScMarkers { input, .. }
        | QuickRequest::ScMarkersPython { input }
        | QuickRequest::ScSuggestScsa { input, .. } => relative(input)?,
        QuickRequest::ScCompare {
            input,
            samples,
            output,
            directory,
            ..
        } => {
            relative(input)?;
            relative_samples(samples)?;
            relative(output)?;
            relative(directory)?;
        }
        QuickRequest::ScComparePython {
            input,
            samples,
            directory,
            ..
        } => {
            relative(input)?;
            relative_samples(samples)?;
            relative(directory)?;
        }
        QuickRequest::ScPathways {
            input, directory, ..
        } => {
            relative(input)?;
            relative(directory)?;
        }
        QuickRequest::ScPathwaysPython { directory, .. } => relative(directory)?,
        _ => {}
    }
    Ok(request)
}

/// A GMT file for the folder's enrichment: its full path, and its path
/// relative to the folder. A file outside the folder is used from
/// `data/<its name>`, copied there when `copy` (the same file already there
/// is reused; a different one of that name is refused).
fn project_gmt(folder: &Path, gmt: &str, copy: bool) -> Result<(PathBuf, String)> {
    let path = Path::new(gmt);
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("gmt"))
    {
        bail!("Choose a GMT file of gene symbols (a file ending in .gmt).");
    }
    if !path.is_absolute() {
        let at = inside(folder, gmt)?;
        if copy && !at.is_file() {
            bail!("{gmt} isn't a file in the folder.");
        }
        return Ok((at, gmt.to_string()));
    }
    let root = fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    let source = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if let Ok(relative) = source.strip_prefix(&root)
        && let Some(relative) = relative.to_str()
    {
        return Ok((source.clone(), relative.to_string()));
    }
    let name = source
        .file_name()
        .and_then(|name| name.to_str())
        .context("Choose a GMT file of gene symbols.")?;
    let data = folder.join("data");
    let to = data.join(name);
    if copy {
        use std::io::ErrorKind::NotFound;
        match fs::symlink_metadata(&data) {
            Ok(info) if info.is_dir() => {}
            Ok(_) => bail!("The analysis's data folder must not be a link."),
            Err(err) if err.kind() == NotFound => fs::create_dir(&data)?,
            Err(err) => return Err(err.into()),
        }
        let context = || format!("cannot copy {name} into the data folder");
        let mut from = fs::File::open(&source).with_context(|| format!("{gmt} can't be read."))?;
        match fs::symlink_metadata(&to) {
            Ok(info) if info.is_file() => {
                let mut bytes = Vec::new();
                std::io::Read::read_to_end(&mut from, &mut bytes)?;
                if fs::read(&to)? != bytes {
                    bail!(
                        "A different file named {name} is already in the data folder. Rename one of them first."
                    );
                }
            }
            Ok(_) => bail!(
                "A different file named {name} is already in the data folder. Rename one of them first."
            ),
            Err(err) if err.kind() == NotFound => {
                let mut part = tempfile::NamedTempFile::new_in(&data).with_context(context)?;
                std::io::copy(&mut from, &mut part).with_context(context)?;
                part.persist_noclobber(&to).with_context(context)?;
            }
            Err(err) => return Err(err).with_context(|| format!("cannot read data/{name}")),
        }
    }
    Ok((to, format!("data/{name}")))
}

/// A syntactic R name Sandhill makes: a letter, then letters, digits, `_`
/// or `.`.
/// Pseudobulk table names combine a cell type and two condition labels.
fn r_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
        && name.len() <= if name.starts_with("pb_") { 248 } else { 64 }
}

pub(super) fn figure_file(file: &str) -> bool {
    Path::new(file)
        .strip_prefix(FIGURES)
        .ok()
        .and_then(Path::to_str)
        .and_then(|file| file.strip_suffix(".png"))
        .is_some_and(|name| {
            !name.is_empty()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
}

#[derive(Serialize)]
pub(crate) struct FigureTarget {
    pub(crate) directory: String,
    pub(crate) prefix: &'static str,
    /// The figure's file name after the prefix, and its label.
    pub(crate) plot: Option<(String, String)>,
    /// A figure's preview or export (`figure_options`): the folder the
    /// result names its file in, relative to the project; drawn only into
    /// the file.
    pub(crate) relative: Option<String>,
    /// The export's format, width and height in inches, and dpi.
    pub(crate) export: Option<(String, f64, f64, u32)>,
}

/// What the figure that `request` draws in `step` is called: the prefix of
/// its file's name, and for a plot the rest of the name and its label.
fn figure_names(
    figure_step: GuidedStepId,
    request: &QuickRequest,
) -> Option<(&'static str, Option<(String, String)>)> {
    use GuidedStepId as Step;
    use QuickPlot as Plot;

    let (prefix, plot) = match (figure_step, request) {
        (Step::Quality, QuickRequest::Plot { plot, .. }) => {
            let info = match plot {
                Plot::LibrarySizes => ("library-sizes", "Library sizes"),
                Plot::CountDistribution => ("count-distribution", "Count distribution"),
                Plot::Pca => ("pca", "PCA"),
                Plot::Correlation => ("sample-correlation", "Sample correlation"),
                Plot::VariableHeatmap => ("variable-heatmap", "Heatmap of variable features"),
                _ => return None,
            };
            ("quality-check", Some(info))
        }
        (Step::Changed, QuickRequest::Plot { plot, settings, .. }) => {
            let info = match plot {
                Plot::Volcano => ("volcano", "Volcano"),
                Plot::Ma => ("ma", "MA plot"),
                Plot::ResultsHeatmap => ("heatmap", "Heatmap"),
                // The Signal's figures (genome-browser-plan, section 6),
                // named after what they show below.
                Plot::SignalView | Plot::SignalTop if settings.regions => {
                    ("signal", sandhill_proto::SIGNAL_TOP_LABEL)
                }
                _ => return None,
            };
            let prefix = if settings.regions {
                "find-changed-regions"
            } else {
                "find-changed-genes"
            };
            (prefix, Some(info))
        }
        (Step::Pathways, QuickRequest::Plot { plot, .. }) => {
            let info = match plot {
                Plot::EnrichmentDot => ("dot", "Dot plot"),
                Plot::EnrichmentBar => ("bar", "Bar plot"),
                Plot::GseaVolcano => ("gsea-volcano", "Volcano plot"),
                Plot::GseaRidge => ("gsea-ridge", "Ridge plot"),
                Plot::GseaBar => ("gsea-bar", "Bar plot"),
                _ => return None,
            };
            ("pathways", Some(info))
        }
        // RT-qPCR (western-qpcr-plan, section 15).
        (Step::ReferenceGenes, QuickRequest::Plot { plot, .. }) => {
            let info = match plot {
                Plot::QpcrReferenceCq => ("cq-by-group", "Each reference gene, by group"),
                Plot::QpcrStability => ("stability", "How steady each one is against the others"),
                _ => return None,
            };
            ("reference-genes", Some(info))
        }
        // Western blot (western-qpcr-plan, section 6).
        (Step::Normalise, QuickRequest::Plot { plot, .. }) => {
            let info = match plot {
                Plot::BlotLoading => ("loading", "The loading control in each lane"),
                Plot::BlotHousekeeping => (
                    "housekeeping-against-total",
                    "The housekeeping protein against total protein",
                ),
                Plot::BlotLinear => ("linear-range", "Each antibody against the amount loaded"),
                _ => return None,
            };
            ("normalise", Some(info))
        }
        (Step::CompareGroups, QuickRequest::Plot { plot, settings, .. }) => {
            // A Western blot's figure (its settings carry the blot's measure).
            let blot = settings.qpcr.as_ref().is_some_and(|q| q.measure.is_some());
            let info = match plot {
                Plot::QpcrByGroup if blot => ("by-group", "Each protein, by group"),
                Plot::QpcrByGroup => ("by-group", "Each target, by group"),
                Plot::QpcrFoldChanges => ("fold-changes", "Fold changes and available intervals"),
                _ => return None,
            };
            ("compare-groups", Some(info))
        }
        (Step::Quality, QuickRequest::ScQuality { .. } | QuickRequest::ScQualityPython { .. }) => {
            ("quality-check", None)
        }
        (Step::NearbyGenes, QuickRequest::AtacNearby { .. }) => ("nearby-genes", None),
        (Step::Motifs, QuickRequest::AtacMotifs { .. }) => ("motifs", None),
        (Step::Normalise, QuickRequest::ScNormalisePython { .. }) => ("normalise", None),
        (Step::Clusters, QuickRequest::ScCluster { .. } | QuickRequest::ScClusterPython { .. }) => {
            ("clusters", None)
        }
        (Step::Markers, QuickRequest::ScMarkers { .. } | QuickRequest::ScMarkersPython { .. }) => {
            ("marker-genes", None)
        }
        (Step::Names, QuickRequest::ScNames { .. } | QuickRequest::ScNamesPython { .. }) => {
            ("name-the-clusters", None)
        }
        (Step::Compare, QuickRequest::ScCompare { .. } | QuickRequest::ScComparePython { .. }) => {
            ("compare-conditions", None)
        }
        (
            Step::Pathways,
            QuickRequest::ScPathways { .. } | QuickRequest::ScPathwaysPython { .. },
        ) => ("pathways", None),
        _ => return None,
    };
    let plot = plot.map(|(name, label)| {
        let (name, label) = match request {
            // A figure saved from the Signal is named after what it shows,
            // "Signal at KLK3", and the step keeps one of each name.
            QuickRequest::Plot {
                plot: QuickPlot::SignalView,
                settings,
                ..
            } => {
                let shown = settings
                    .signal
                    .as_ref()
                    .map(|signal| signal.name.as_str())
                    .unwrap_or_default();
                (
                    format!("signal-{}", signal_slug(shown)),
                    sandhill_proto::signal_label(shown),
                )
            }
            QuickRequest::Plot {
                plot: QuickPlot::SignalTop,
                ..
            } => ("signal-most-changed".to_owned(), label.to_owned()),
            _ => (name.to_owned(), label.to_owned()),
        };
        let name = match request {
            QuickRequest::Plot { settings, .. } if figure_step != Step::Quality => {
                settings.comparison.as_ref().map_or_else(
                    || name.clone(),
                    |c| format!("{name}-{}", figure_comparison(c)),
                )
            }
            _ => name,
        };
        (name, label)
    });
    Some((prefix, plot))
}

/// The label of the figure that `request` draws in `step`, before it is
/// drawn: "Volcano".
pub fn saved_label(step: GuidedStepId, request: &QuickRequest) -> Option<String> {
    figure_names(step, request)?.1.map(|(_, label)| label)
}

/// Live Guide plots and Explore's differential heatmap save figures.
/// Replay does not, and requests cannot supply their own PNG directory.
pub(crate) fn figure_target(
    folder: &Path,
    step: Option<GuidedStepId>,
    request: &QuickRequest,
) -> Result<Option<FigureTarget>> {
    use GuidedStepId as Step;
    use QuickPlot as Plot;

    let Some(figure_step) = step.or_else(|| {
        matches!(
            request,
            QuickRequest::Plot {
                plot: Plot::ResultsHeatmap, settings, ..
            } if settings.expression_table.is_some() && settings.comparison.is_some()
        )
        .then_some(Step::Changed)
    }) else {
        return Ok(None);
    };
    let Some((prefix, plot)) = figure_names(figure_step, request) else {
        return Ok(None);
    };
    if step.is_some() {
        let analysis = guided::read(folder)?;
        if !analysis
            .kind
            .steps_in(analysis.language)
            .contains(&figure_step)
        {
            bail!("This analysis has no {} step.", figure_step.label());
        }
    }
    let directory = sc_output_dir(&folder.canonicalize()?, FIGURES, FIGURES)?;
    fs::create_dir_all(&directory).with_context(|| format!("Could not create {FIGURES}."))?;
    Ok(Some(FigureTarget {
        directory,
        prefix,
        plot,
        relative: None,
        export: None,
    }))
}

/// The file that `request` draws its figure of `step` into, in the project.
pub(crate) fn figure_file_of(
    folder: &Path,
    step: GuidedStepId,
    request: &QuickRequest,
) -> Result<Option<String>> {
    let target = figure_target(folder, Some(step), request)?;
    Ok(target.and_then(|target| {
        let (name, _) = target.plot?;
        Some(format!("{FIGURES}/{}-{name}.png", target.prefix))
    }))
}

/// What a figure saved from the Signal shows, as part of a file name:
/// "KLK3" is `klk3`, "chr19:50,840,001-50,884,000" is
/// `chr19-50840001-50884000`; at most 40 letters, digits and dashes.
pub(crate) fn signal_slug(name: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            if dash && !out.is_empty() {
                out.push('-');
            }
            dash = false;
            if out.len() >= 40 {
                break;
            }
            out.push(c.to_ascii_lowercase());
        } else if c != ',' {
            dash = true;
        }
    }
    if out.is_empty() {
        "view".to_owned()
    } else {
        out
    }
}

fn figure_comparison(comparison: &QuickComparison) -> String {
    fn slug(name: &str) -> String {
        let mut out = String::with_capacity(name.len().min(32));
        let mut separator = false;
        for b in name.bytes() {
            if b.is_ascii_alphanumeric() {
                if out.len() + separator as usize >= 32 {
                    break;
                }
                if separator {
                    out.push('-');
                }
                out.push(char::from(b.to_ascii_lowercase()));
                separator = false;
            } else {
                separator = !out.is_empty();
            }
        }
        out
    }
    let (higher, lower) = (&comparison.higher, &comparison.lower);
    let plain = |name: &str| {
        (1..=32).contains(&name.len())
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    };
    // Names that lose information in the readable part still get distinct
    // files, including case variants on case-insensitive filesystems.
    if plain(higher) && plain(lower) {
        format!("{higher}-vs-{lower}")
    } else {
        let mut hash = Sha256::new();
        hash.update((higher.len() as u64).to_le_bytes());
        hash.update(higher.as_bytes());
        hash.update(lower.as_bytes());
        format!(
            "{}-vs-{}-{}",
            slug(higher),
            slug(lower),
            &hex(&hash.finalize())[..12]
        )
    }
}

/// The line a run shows: `.sandhill_quick('{"action":…}', 'token')`.
/// `staged` when what it writes goes there first.
pub(crate) fn visible_code(
    request: &QuickRequest,
    token: &str,
    folder: &Path,
    figures: Option<&FigureTarget>,
    answer: Option<&Path>,
    staged: Option<&Stage>,
) -> Result<String> {
    let json = serde_json::to_string(request)?;
    let directory = match request {
        QuickRequest::ScMarkers { .. } | QuickRequest::ScNames { .. } => {
            let results = staged.map_or_else(|| folder.join("results"), Stage::results);
            format!(", directory = {}", r_string(&results.to_string_lossy()))
        }
        _ => String::new(),
    };
    // Every run reads the same gene sets, so they stay where they are.
    let genesets = match (request, staged) {
        (QuickRequest::ScPathways { .. } | QuickRequest::Enrich { .. }, Some(staged)) => {
            let genesets = staged.genesets();
            format!(", genesets = {}", r_string(&genesets.to_string_lossy()))
        }
        _ => String::new(),
    };
    let figures = figures.map_or_else(String::new, |target| {
        let mut args = format!(
            ", figures = list(directory = {}, prefix = {}",
            r_string(&target.directory),
            r_string(target.prefix)
        );
        if let Some((name, label)) = &target.plot {
            let label = label.as_str();
            args.push_str(&format!(
                ", name = {}, label = {}",
                r_string(name),
                r_string(label)
            ));
        }
        if let Some(relative) = &target.relative {
            args.push_str(&format!(
                ", relative = {}, quiet = TRUE",
                r_string(relative)
            ));
        }
        if let Some((format, width, height, dpi)) = &target.export {
            args.push_str(&format!(
                ", format = {}, width = {width}, height = {height}, dpi = {dpi}",
                r_string(format)
            ));
        }
        args.push(')');
        args
    });
    let answer = answer.map_or_else(String::new, |file| {
        format!(", answer = {}", r_string(&file.to_string_lossy()))
    });
    Ok(format!(
        ".sandhill_quick({}, {}{directory}{figures}{answer}{genesets})",
        r_single(&json),
        r_single(token)
    ))
}

/// What the template printed after its marker.
pub fn reply(stdout: &str, token: &str) -> Result<Value> {
    let marker = format!("SANDHILL_QUICK_{token}:");
    let line = stdout
        .lines()
        .find_map(|line| line.strip_prefix(&marker))
        .context("the template didn't answer")?;
    Ok(serde_json::from_str(line)?)
}

#[derive(Deserialize)]
struct RawTable {
    name: String,
    rows: u64,
    columns: Vec<QuickColumn>,
}

impl RawTable {
    fn recognized(self, file: String, sheet: Option<String>) -> QuickTable {
        let recognition = super::recognise::recognise(&self.columns);
        QuickTable {
            name: self.name,
            file,
            sheet,
            rows: self.rows,
            columns: self.columns,
            recognition,
        }
    }
}

#[derive(Deserialize)]
struct DeTable {
    table: RawTable,
    gene: String,
    label: Option<String>,
    changed: Option<u64>,
}

#[derive(Deserialize)]
struct ScTable {
    #[serde(flatten)]
    table: RawTable,
    file: String,
}

/// The run's result, from the template's reply to `request` (as the app
/// sent it, with names relative to the session folder).
pub fn result(request: &QuickRequest, mut reply: Value) -> Result<QuickResult> {
    if let Some(problem) = reply.get_mut("problem") {
        return Ok(QuickResult {
            problem: Some(serde_json::from_value::<QuickProblem>(problem.take())?),
            ..QuickResult::default()
        });
    }
    let mut result = QuickResult {
        facts: reply
            .get_mut("facts")
            .map(Value::take)
            .unwrap_or(Value::Null),
        output: reply
            .get("output")
            .and_then(Value::as_str)
            .map(str::to_string),
        ..QuickResult::default()
    };
    if let Some(figures) = reply.get_mut("figures") {
        result.figures = serde_json::from_value::<Vec<GuidedFigure>>(figures.take())
            .context("the saved figures can't be read")?;
        for figure in &mut result.figures {
            if !figure_file(&figure.file) {
                bail!("The template returned an unexpected figure file.");
            }
            if let QuickRequest::Plot { plot, table, .. } = request {
                figure.plot = Some(*plot);
                figure.table = Some(table.clone());
            }
        }
    }
    match request {
        QuickRequest::Sheets { .. } => {
            result.sheets = serde_json::from_value(reply["sheets"].clone())
                .context("the template's sheets can't be read")?;
        }
        QuickRequest::Load { file, sheet, .. } => {
            let raw: RawTable = serde_json::from_value(reply["table"].clone())
                .context("the template's table can't be read")?;
            result.table = Some(raw.recognized(file.clone(), sheet.clone()));
        }
        QuickRequest::LoadGeoCounts { file, .. } => {
            let raw: RawTable = serde_json::from_value(reply["table"].clone())
                .context("the GEO counts table can't be read")?;
            let mut table = raw.recognized(file.clone(), None);
            // The only non-sample columns are the gene IDs and, when
            // present, symbols brought forward by the R load template.
            let mut columns = table.columns.iter().filter(|c| c.name != GEO_SYMBOL_COLUMN);
            let gene = &columns
                .next()
                .context("The GEO counts table has no gene ID column.")?
                .name;
            let ids = match gene.as_str() {
                "GeneID" => GeneIds::Entrez,
                "EnsemblID" => GeneIds::Ensembl,
                "Symbol" => GeneIds::Symbol,
                _ => bail!("The GEO counts table has no recognised gene ID column."),
            };
            let recognition = &mut table.recognition;
            recognition.kind = QuickTableKind::Counts;
            recognition.gene = Some(gene.clone());
            recognition.gene_ids = Some(ids);
            recognition.samples = columns.map(|c| c.name.clone()).collect();
            recognition.values = Some(sandhill_proto::QuickValues::Counts);
            recognition.groups.clear();
            recognition.question = None;
            result.table = Some(table);
        }
        QuickRequest::CombineCounts { file, .. } => {
            let raw: RawTable = serde_json::from_value(reply["table"].clone())
                .context("the combined table can't be read")?;
            result.table = Some(raw.recognized(file.clone(), None));
            let kept = result.facts["kept"]
                .as_u64()
                .context("the shared gene count is missing")?;
            let inputs = result.facts["inputs"]
                .as_array()
                .context("the sample gene counts are missing")?;
            let mut details = Vec::with_capacity(inputs.len());
            for sample in inputs {
                let name = sample["sample"]
                    .as_str()
                    .context("a sample name is missing")?;
                let genes = sample["genes"]
                    .as_u64()
                    .context("a sample's gene count is missing")?;
                details.push(format!("{name}: {}", thousands(genes)));
            }
            result.sentence = Some(format!(
                "Kept {} genes found in every sample. Genes in each file: {}.",
                thousands(kept),
                details.join("; ")
            ));
        }
        QuickRequest::Plot { plot, settings, .. } => {
            result.sentence = reply["sentence"]
                .as_str()
                .map(str::to_string)
                .or_else(|| sentence(*plot, settings, &result.facts));
        }
        QuickRequest::Pairs { .. } => {
            result.pairs = serde_json::from_value(reply["pairs"].clone())
                .context("the template's pairs can't be read")?;
        }
        QuickRequest::Factors { .. } => {
            result.factors = serde_json::from_value(reply["factors"].clone())
                .context("the sample factors can't be read")?;
        }
        QuickRequest::DeCoefficients { .. } => {
            result.coefficients = serde_json::from_value(reply["coefficients"].clone())
                .context("the design coefficients can't be read")?;
        }
        QuickRequest::Differential { settings, .. } => {
            let tables: Vec<DeTable> = serde_json::from_value(reply["tables"].clone())
                .context("the differential expression tables can't be read")?;
            let formula = result.facts["formula"]
                .as_str()
                .context("the design formula is missing")?;
            let test = result.facts["test"]
                .as_str()
                .context("the test name is missing")?;
            let methods = result.facts["methods"]
                .as_str()
                .context("the methods are missing")?;
            let batch = match &settings.batch {
                QuickDeBatch::Model { factor } | QuickDeBatch::Pairs { factor } => {
                    Some(Box::new(QuickPlotBatch {
                        design: settings.design.clone(),
                        factor: factor.clone(),
                    }))
                }
                _ => None,
            };
            let batch_note = match &settings.batch {
                QuickDeBatch::CombatSeq { factor } => {
                    Some(format!("Counts corrected by ComBat-seq for {factor}"))
                }
                QuickDeBatch::CombatRef { factor } => {
                    Some(format!("Counts corrected by ComBat-ref for {factor}"))
                }
                _ => None,
            };
            let mut comparisons = Vec::new();
            for raw in tables {
                let name = &raw.table.name;
                let output = settings.outputs.iter().find(|out| &out.name == name);
                let normalized = name == &settings.normalized;
                if !normalized && output.is_none() {
                    bail!("The template returned an unexpected table.");
                }
                let file = format!("{}/{name}.csv", settings.directory);
                let mut table = raw.table.recognized(file, None);
                table.recognition.gene = Some(raw.gene.clone());
                let info = if let Some(out) = output {
                    if let Some(changed) = raw.changed {
                        comparisons.push(format!(
                            "{} vs {}: {} changed",
                            out.comparison.higher,
                            out.comparison.lower,
                            thousands(changed)
                        ));
                    }
                    table.recognition.kind = QuickTableKind::Results;
                    QuickDifferentialInfo {
                        comparison: Some(Known::found(out.comparison.clone())),
                        expression_table: Some(settings.normalized.clone()),
                        methods: Some(methods.to_string()),
                        omnibus: settings.reduced.is_some(),
                        ..QuickDifferentialInfo::default()
                    }
                } else {
                    table.recognition.kind = QuickTableKind::Normalized;
                    table.recognition.samples.clone_from(&settings.samples);
                    table.recognition.values = Some(QuickValues::Logged);
                    QuickDifferentialInfo {
                        plot_batch: batch.clone(),
                        batch_note: batch_note.clone(),
                        ..QuickDifferentialInfo::default()
                    }
                };
                result.differential.push(QuickDifferentialTable {
                    table,
                    gene: raw.gene,
                    label: raw.label,
                    samples: settings.samples.clone(),
                    info,
                });
            }
            let mut sentence = format!(
                "{} used {formula} with {test}. {}.",
                settings.method.label(),
                comparisons.join("; ")
            );
            if let Some(note) = result.facts["shrink_note"].as_str() {
                sentence.push(' ');
                sentence.push_str(note);
            }
            result.sentence = Some(sentence);
        }
        QuickRequest::Workbook { .. } => {}
        QuickRequest::Symbols { ids, .. } => {
            result.sentence = symbols_sentence(*ids, &result.facts);
        }
        QuickRequest::Quality { .. } => {
            let checks: Vec<GuidedCheck> = serde_json::from_value(result.facts["checks"].clone())
                .context("the quality checks can't be read")?;
            result.sentence = Some(quality_sentence(&checks));
        }
        QuickRequest::Enrich { settings, .. } => {
            let tables: Vec<RawTable> = serde_json::from_value(reply["tables"].clone())
                .context("the pathway tables can't be read")?;
            for raw in tables {
                if !settings.tables.contains(&raw.name) {
                    bail!("The template returned an unexpected table.");
                }
                let file = format!("{}/{}.csv", settings.directory, raw.name);
                result.tables.push(raw.recognized(file, None));
            }
            result.sentence = if settings.choices.method.is_gsea() {
                gsea_sentence(settings.comparison.as_ref(), &result.facts)
            } else {
                enrich_sentence(&result.facts)
            };
        }
        QuickRequest::SampleSize { .. }
        | QuickRequest::QpcrCompare { .. }
        | QuickRequest::CompareGroups { .. }
        | QuickRequest::FigurePage { .. } => {
            result.sentence = reply["sentence"].as_str().map(str::to_owned);
        }
        QuickRequest::AtacNearby { settings, .. } => {
            let raw: RawTable = serde_json::from_value(reply["table"].take())
                .context("the nearest genes can't be read")?;
            if raw.name != settings.output {
                bail!("The template returned an unexpected table.");
            }
            let mut table = raw.recognized(
                format!("{}/regions_nearby.csv", sandhill_proto::ATAC_NEARBY_DIR),
                None,
            );
            table.recognition.kind = QuickTableKind::Unknown;
            result.table = Some(table);
            result.sentence = reply["sentence"].as_str().map(str::to_owned);
        }
        QuickRequest::AtacMotifs { settings, .. } => {
            // The bins' table; none when fewer than 10 changed and only
            // the genome was compared (Q1232).
            let genome_only = result.facts["genome_only"].as_bool() == Some(true);
            if !(genome_only && reply["table"].is_null()) {
                let raw: RawTable = serde_json::from_value(reply["table"].take())
                    .context("the motifs table can't be read")?;
                if raw.name != settings.output {
                    bail!("The template returned an unexpected table.");
                }
                let mut table = raw.recognized(
                    format!(
                        "{}/{}/enriched_motifs.csv",
                        sandhill_proto::ATAC_MOTIFS_DIR,
                        settings.output
                    ),
                    None,
                );
                table.recognition.kind = QuickTableKind::Unknown;
                result.table = Some(table);
            }
            // Motifs against the genome's table (Q903-Q908), absent
            // when there were too few regions to test.
            if !reply["genome_table"].is_null() {
                let raw: RawTable = serde_json::from_value(reply["genome_table"].take())
                    .context("the table of motifs against the genome can't be read")?;
                if raw.name != format!("{}_vs_genome", settings.output) {
                    bail!("The template returned an unexpected table.");
                }
                let mut genome = raw.recognized(
                    format!(
                        "{}/{}/{}",
                        sandhill_proto::ATAC_MOTIFS_DIR,
                        settings.output,
                        sandhill_proto::ATAC_MOTIFS_GENOME_TABLE
                    ),
                    None,
                );
                genome.recognition.kind = QuickTableKind::Unknown;
                result.tables.push(genome);
            }
            result.sentence = reply["sentence"].as_str().map(str::to_owned);
        }
        QuickRequest::ScMarkers { table, .. } => {
            let raw: RawTable = serde_json::from_value(reply["table"].take())
                .context("the marker table can't be read")?;
            if raw.name != *table {
                bail!("The template returned an unexpected marker table.");
            }
            let mut markers = raw.recognized(format!("results/{table}.csv"), None);
            // One row per cluster and gene, not a comparison of conditions.
            markers.recognition.kind = QuickTableKind::Unknown;
            result.table = Some(markers);
            result.sentence = sc_sentence(&reply)?;
        }
        QuickRequest::ScMarkersPython { .. } => {
            result.table = Some(sc_cluster_table(
                reply["table"].take(),
                "sc_markers",
                SC_PYTHON_MARKERS.into(),
            )?);
            result.sentence = sc_sentence(&reply)?;
        }
        QuickRequest::ScNamesPython { .. } => {
            result.table = Some(sc_cluster_table(
                reply["table"].take(),
                "sc_cluster_names",
                SC_CLUSTER_NAMES.into(),
            )?);
            result.sentence = sc_sentence(&reply)?;
        }
        QuickRequest::ScCompare { .. } | QuickRequest::ScComparePython { .. } => {
            result.sentence = sc_sentence(&reply)?;
            if let Some(raw) = reply
                .get_mut("table")
                .map(Value::take)
                .filter(|t| !t.is_null())
            {
                let raw: RawTable = serde_json::from_value(raw)
                    .context("the condition comparison summary can't be read")?;
                if raw.name != "pb_summary" {
                    bail!("The template returned an unexpected comparison summary.");
                }
                let mut summary = raw.recognized(format!("{PSEUDOBULK}/summary.csv"), None);
                summary.recognition.kind = QuickTableKind::Unknown;
                result.table = Some(summary);
            }
            result.tables = sc_tables(reply["tables"].take(), PSEUDOBULK, QuickTableKind::Results)?;
        }
        QuickRequest::ScPathways { .. } | QuickRequest::ScPathwaysPython { .. } => {
            result.sentence = sc_sentence(&reply)?;
            result.tables = sc_tables(
                reply["tables"].take(),
                SC_PATHWAYS,
                QuickTableKind::Enrichment,
            )?;
        }
        QuickRequest::ScRead { .. }
        | QuickRequest::ScQuality { .. }
        | QuickRequest::ScQualityPython { .. }
        | QuickRequest::ScNormalisePython { .. }
        | QuickRequest::ScClusterPython { .. }
        | QuickRequest::ScCluster { .. }
        | QuickRequest::ScSuggestScsa { .. }
        | QuickRequest::ScNames { .. } => {
            result.sentence = sc_sentence(&reply)?;
        }
    }
    if let Some(note) = reply["plot_style_note"].as_str() {
        result.sentence = Some(match result.sentence {
            Some(sentence) => format!("{sentence} {note}"),
            None => note.to_owned(),
        });
    }
    Ok(result)
}

fn sc_cluster_table(value: Value, name: &str, file: String) -> Result<QuickTable> {
    let raw: RawTable = serde_json::from_value(value).context("the cluster table can't be read")?;
    if raw.name != name {
        bail!("The template returned an unexpected cluster table.");
    }
    let mut table = raw.recognized(file, None);
    table.recognition.kind = QuickTableKind::Unknown;
    Ok(table)
}

fn sc_tables(raw: Value, directory: &str, kind: QuickTableKind) -> Result<Vec<QuickTable>> {
    let tables: Vec<ScTable> =
        serde_json::from_value(raw).context("the single-cell result tables can't be read")?;
    tables
        .into_iter()
        .map(|raw| {
            let file = Path::new(&raw.file);
            if !file.starts_with(directory)
                || file.extension().is_none_or(|ext| ext != "csv")
                || inside(Path::new(""), &raw.file).is_err()
            {
                bail!("The template returned an unexpected single-cell result table.");
            }
            let mut table = raw.table.recognized(raw.file, None);
            table.recognition.kind = if table.name == "pb_shares" {
                QuickTableKind::Unknown
            } else {
                kind
            };
            Ok(table)
        })
        .collect()
}

fn sc_sentence(reply: &Value) -> Result<Option<String>> {
    Ok(Some(
        reply["sentence"]
            .as_str()
            .context("the single-cell summary is missing")?
            .to_owned(),
    ))
}

/// "15,890 of 16,525 genes got a symbol; 635 have none and keep their
/// Ensembl ID."
fn symbols_sentence(ids: GeneIds, facts: &Value) -> Option<String> {
    let total = facts["total"].as_u64()?;
    let mapped = facts["mapped"].as_u64()?;
    let id = if ids == GeneIds::Entrez {
        "Entrez"
    } else {
        "Ensembl"
    };
    let mut sentence = format!(
        "{} of {} genes got a symbol",
        thousands(mapped),
        thousands(total)
    );
    match total - mapped.min(total) {
        0 => sentence.push('.'),
        1 => sentence.push_str(&format!("; 1 has none and keeps its {id} ID.")),
        none => sentence.push_str(&format!(
            "; {} have none and keep their {id} ID.",
            thousands(none)
        )),
    }
    match facts["several"].as_u64().unwrap_or(0) {
        0 => {}
        1 => sentence.push_str(" 1 ID matches more than one symbol; the first is used."),
        several => sentence.push_str(&format!(
            " {} IDs match more than one symbol; the first is used.",
            thousands(several)
        )),
    }
    Some(sentence)
}

/// "No warnings.", else "2 warnings: " and the warnings' own sentences.
fn quality_sentence(checks: &[GuidedCheck]) -> String {
    let warnings: Vec<&str> = checks
        .iter()
        .filter(|check| check.outcome != GuidedOutcome::Pass)
        .map(|check| check.text.as_str())
        .collect();
    match warnings.as_slice() {
        [] => "No warnings.".into(),
        [one] => format!("1 warning: {one}"),
        all => format!("{} warnings: {}", all.len(), all.join(" ")),
    }
}

/// "12 terms for the genes higher and 4 for those lower, from 15,310 genes
/// tested."
fn enrich_sentence(facts: &Value) -> Option<String> {
    let up = number(facts, "up")?;
    let down = number(facts, "down")?;
    let tested = number(facts, "tested")?;
    let terms = if up == 1 { "term" } else { "terms" };
    Some(format!(
        "{} {terms} for the genes higher and {} for those lower, from {} genes tested.{}",
        thousands(up),
        thousands(down),
        thousands(tested),
        left_out(facts)
    ))
}

/// "18 gene sets higher in GBM and 6 higher in control, from 15,310 genes
/// ranked.", else by the sign of the normalized enrichment score.
fn gsea_sentence(comparison: Option<&QuickComparison>, facts: &Value) -> Option<String> {
    let up = number(facts, "up")?;
    let down = number(facts, "down")?;
    let ranked = number(facts, "ranked")?;
    let sets = if up == 1 { "gene set" } else { "gene sets" };
    let found = match comparison {
        Some(c) => format!(
            "{} {sets} higher in {} and {} higher in {}",
            thousands(up),
            c.higher,
            thousands(down),
            c.lower
        ),
        None => format!(
            "{} {sets} with a positive NES and {} negative",
            thousands(up),
            thousands(down)
        ),
    };
    Some(format!(
        "{found}, from {} genes ranked.{}",
        thousands(ranked),
        left_out(facts)
    ))
}

/// " 635 genes without a gene symbol are left out.", when some are.
fn left_out(facts: &Value) -> String {
    match number(facts, "no_symbol").unwrap_or(0) {
        0 => String::new(),
        1 => " 1 gene without a gene symbol is left out.".into(),
        n => format!(
            " {} genes without a gene symbol are left out.",
            thousands(n)
        ),
    }
}

/// Adds a run to the session's `steps.R`, which with `.sandhill/quick.R`
/// repeats the session in plain R.
pub fn record_step(folder: &Path, request: &QuickRequest) -> Result<()> {
    match step_lines(request, None)? {
        Some(lines) => record_lines(folder, &lines, steps_length(folder)),
        None => Ok(()),
    }
}

/// What a run of `request` adds to `steps.R`, under `note`; `None` for one
/// that only looks at something.
pub(crate) fn step_lines(request: &QuickRequest, note: Option<&str>) -> Result<Option<String>> {
    if matches!(
        request,
        QuickRequest::Sheets { .. }
            | QuickRequest::Pairs { .. }
            | QuickRequest::Factors { .. }
            | QuickRequest::DeCoefficients { .. }
            | QuickRequest::Quality { .. }
            | QuickRequest::ScRead { .. }
    ) {
        return Ok(None);
    }
    let mut lines = String::new();
    if integrates(request) {
        lines.push_str(INTEGRATION_COMMENT);
    }
    if let Some(note) = note {
        lines.push_str(&format!("# {note}\n"));
    }
    lines.push_str(&recorded_line(request)?);
    lines.push('\n');
    Ok(Some(lines))
}

pub(crate) fn steps_length(folder: &Path) -> u64 {
    folder
        .join("steps.R")
        .metadata()
        .map_or(0, |file| file.len())
}

/// Adds `lines` to `steps.R`, which was `after` bytes long before, unless
/// they are there: a daemon that ended in between asks again.
pub(crate) fn record_lines(folder: &Path, lines: &str, after: u64) -> Result<()> {
    write_templates(folder)?;
    let after = after.min(steps_length(folder));
    let head = if after == 0 { STEPS_HEAD } else { "" };
    let lines = format!("{head}{lines}");
    let mut file = OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(folder.join("steps.R"))
        .context("cannot write steps.R")?;
    let mut since = Vec::new();
    file.seek(SeekFrom::Start(after))?;
    file.read_to_end(&mut since)?;
    if since
        .windows(lines.len())
        .any(|there| there == lines.as_bytes())
    {
        return Ok(());
    }
    if !since.is_empty() && lines.as_bytes().starts_with(&since) {
        file.set_len(after)?;
    }
    file.write_all(lines.as_bytes())?;
    Ok(())
}

const STEPS_HEAD: &str = "# What Sandhill ran in this folder, in order. Run it in R from this folder\n# to repeat the session; it needs the packages for exploring tables.\nsource(\".sandhill/quick.R\")\n\n";

/// Whether the request is the single-cell Guide's Clusters step with its
/// samples integrated.
pub(super) fn integrates(request: &QuickRequest) -> bool {
    matches!(request, QuickRequest::ScCluster { settings, .. } if settings.integrate)
}

/// Above an integrating Clusters step in `steps.R` (Juanjose, 2026-12-12,
/// Q1277, `docs/design/performance-plan.md`).
const INTEGRATION_COMMENT: &str = "# The next step integrates several samples. Clustering after integration\n# magnifies the last digits of the arithmetic, so on another computer, with\n# another R or with another number of threads, about one cell in a hundred\n# can land in another cluster. The results saved in results/ are the record.\n";

/// Writes `.sandhill/quick.R`, which `steps.R` and the guided report
/// source, unless this version is already there.
pub fn write_templates(folder: &Path) -> Result<()> {
    let templates = folder.join(".sandhill/quick.R");
    if std::fs::read_to_string(&templates).ok().as_deref() != Some(SCRIPT) {
        std::fs::create_dir_all(folder.join(".sandhill"))?;
        std::fs::write(&templates, SCRIPT)?;
    }
    Ok(())
}

/// The plain R line that runs `request` once `.sandhill/quick.R` is
/// sourced, as `steps.R` records it.
pub fn recorded_line(request: &QuickRequest) -> Result<String> {
    Ok(format!(
        "sandhill_quick(jsonlite::fromJSON({}, simplifyVector = FALSE))",
        r_single(&serde_json::to_string(request)?)
    ))
}

/// 12345 as "12,345".
pub(crate) fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// "2-fold" for a log2 cutoff of 1, "1.5-fold" for 0.585.
fn fold(lfc: f64) -> String {
    let fold = 2f64.powf(lfc);
    let text = format!("{fold:.1}");
    let text = text.strip_suffix(".0").unwrap_or(&text);
    format!("{text}-fold")
}

fn number(facts: &Value, key: &str) -> Option<u64> {
    facts.get(key)?.as_f64().map(|n| n.round() as u64)
}

fn names(facts: &Value, key: &str, most: usize) -> Vec<String> {
    facts
        .get(key)
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|v| match v {
                    Value::String(s) => Some(s.clone()),
                    Value::Number(n) => Some(n.to_string()),
                    _ => None,
                })
                .take(most)
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn listed(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// What a plot shows, in one or two plain sentences from its numbers.
pub fn sentence(plot: QuickPlot, settings: &QuickSettings, facts: &Value) -> Option<String> {
    let cut = settings.cutoffs;
    let mut summary = match plot {
        QuickPlot::Volcano | QuickPlot::Ma | QuickPlot::UpDown => {
            let tested = number(facts, "tested")?;
            let up = number(facts, "up")?;
            let down = number(facts, "down")?;
            if let Some(changed) = number(facts, "omnibus_changed") {
                return Some(format!(
                    "{} genes pass the full-design test (adjusted p below {}). For the chosen comparison, {} have a positive fold change and {} a negative one.",
                    thousands(changed),
                    cut.padj,
                    thousands(up),
                    thousands(down)
                ));
            }
            let mut text = format!(
                "{} of {} genes pass the cutoffs (adjusted p below {}, more than {}): ",
                thousands(up + down),
                thousands(tested),
                cut.padj,
                fold(cut.lfc)
            );
            match &settings.comparison {
                Some(c) => text.push_str(&format!(
                    "{} higher in {}, {} higher in {}.",
                    thousands(up),
                    c.higher,
                    thousands(down),
                    c.lower
                )),
                None => text.push_str(&format!(
                    "{} with a positive fold change, {} negative. The table doesn't say which group is higher.",
                    thousands(up),
                    thousands(down)
                )),
            }
            let top_up = names(facts, "top_up", 3);
            let top_down = names(facts, "top_down", 3);
            if !top_up.is_empty() || !top_down.is_empty() {
                let mut parts = Vec::new();
                if !top_up.is_empty() {
                    parts.push(format!("{} up", listed(&top_up)));
                }
                if !top_down.is_empty() {
                    parts.push(format!("{} down", listed(&top_down)));
                }
                text.push_str(&format!(" Most significant: {}.", parts.join("; ")));
            }
            if let Some(missing) = number(facts, "missing").filter(|&m| m > 0) {
                text.push_str(&format!(
                    " {} genes have no adjusted p-value and are left out.",
                    thousands(missing)
                ));
            }
            text
        }
        QuickPlot::TopGenes => format!(
            "{} genes pass the cutoffs; their table is open in the Data Explorer.",
            thousands(number(facts, "rows")?)
        ),
        QuickPlot::ResultsHeatmap => {
            if number(facts, "genes")? == 0 {
                return Some("No genes pass the cutoffs with a direction.".into());
            }
            format!(
                "The most significant changed genes across {} samples: {} higher, then {} lower. Each row is scaled to its own average: red above it, blue below.",
                number(facts, "samples")?,
                number(facts, "up")?,
                number(facts, "down")?
            )
        }
        QuickPlot::VariableHeatmap => format!(
            "The {} genes that vary most across {} samples. Each row is scaled to its own average: red above it, blue below.",
            number(facts, "genes")?,
            number(facts, "samples")?
        ),
        QuickPlot::LibrarySizes => {
            let small = facts.get("smallest")?;
            let large = facts.get("largest")?;
            format!(
                "Samples have between {:.1} million reads ({}) and {:.1} million ({}).",
                small.get("millions")?.as_f64()?,
                small.get("sample")?.as_str()?,
                large.get("millions")?.as_f64()?,
                large.get("sample")?.as_str()?
            )
        }
        QuickPlot::CountDistribution => format!(
            "One box per sample shows log2(raw count + 1) for {} genes across {} samples.",
            thousands(number(facts, "genes")?),
            thousands(number(facts, "samples")?)
        ),
        QuickPlot::Pca => format!(
            "The first two components explain {}% and {}% of the variation in the {} most variable genes. Samples close together have similar expression.",
            facts.get("pc1")?.as_f64()?,
            facts.get("pc2")?.as_f64()?,
            number(facts, "genes")?
        ),
        QuickPlot::Correlation => {
            let lowest = facts.get("lowest")?;
            format!(
                "The least similar samples are {} and {} (correlation {}).",
                lowest.get("a")?.as_str()?,
                lowest.get("b")?.as_str()?,
                lowest.get("r")?.as_f64()?
            )
        }
        QuickPlot::GeneByGroup => {
            let gene = facts.get("gene")?.as_str()?;
            let means: Vec<String> = facts
                .get("means")?
                .as_array()?
                .iter()
                .filter_map(|m| {
                    Some(format!(
                        "{} {:.2}",
                        m.get("group")?.as_str()?,
                        m.get("mean")?.as_f64()?
                    ))
                })
                .collect();
            format!("{gene}, on a log2 scale, averages {}.", listed(&means))
        }
        QuickPlot::EnrichDot | QuickPlot::EnrichBar => {
            let top = names(facts, "top", 3);
            let mut text = format!(
                "The table has {} terms; the plot shows the {} most significant",
                thousands(number(facts, "terms")?),
                number(facts, "shown")?
            );
            if top.is_empty() {
                text.push('.');
            } else {
                text.push_str(&format!(", led by {}.", listed(&top)));
            }
            text
        }
        // The step's own sentence says what was found.
        QuickPlot::SignalView | QuickPlot::SignalTop => return None,
        // RT-qPCR's figures: their step says what they show.
        QuickPlot::QpcrReferenceCq
        | QuickPlot::QpcrStability
        | QuickPlot::QpcrByGroup
        | QuickPlot::QpcrFoldChanges => return None,
        // Western blot's Normalise: its checks say what they show.
        QuickPlot::BlotLoading | QuickPlot::BlotHousekeeping | QuickPlot::BlotLinear => {
            return None;
        }
        QuickPlot::EnrichmentDot
        | QuickPlot::EnrichmentBar
        | QuickPlot::GseaVolcano
        | QuickPlot::GseaRidge
        | QuickPlot::GseaBar => return None,
    };
    if let Some(batch) = facts["batch"].as_str() {
        summary.push_str(&format!(" {batch}."));
    }
    Some(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandhill_proto::{
        QuickComparison, QuickCutoffs, QuickEnrichChoices, QuickEnrichMethod, QuickEnrichSettings,
    };
    use serde_json::json;

    /// Motifs with fewer than 10 changed (Q1232): no bins' table, the
    /// genome's table kept; a full reply without its bins' table is still
    /// refused.
    #[test]
    fn a_genome_only_motifs_reply_keeps_the_genome_table_alone() {
        let request: QuickRequest = serde_json::from_value(json!({
            "action": "atac_motifs", "table": "changed",
            "settings": {"chip": true, "gene": "region_id", "fc": "log2FoldChange", "padj": "padj",
                         "human": true, "cutoffs": {"padj": 0.05, "lfc": 1.0}, "per_bin": 2000,
                         "genome_regions": 20000, "seed": 1, "width": 200, "cores": 0,
                         "output": "motifs_none", "comparison": null, "regions": "", "genome": "",
                         "jaspar": "", "jaspar_url": "", "jaspar_bytes": 0, "jaspar_md5": "",
                         "directory": "", "pwms": null}
        }))
        .unwrap();
        let genome = json!({"name": "motifs_none_vs_genome", "rows": 3, "columns": []});
        let reply = json!({"sentence": "No peaks changed", "genome_table": genome,
                           "facts": {"genome_only": true, "changed": 0}});
        let result = super::result(&request, reply).unwrap();
        assert!(result.table.is_none());
        assert_eq!(
            result.tables.first().map(|table| table.file.as_str()),
            Some("results/motifs/motifs_none/motifs_vs_genome.csv")
        );
        let full = json!({"sentence": "Most gained", "genome_table": genome, "facts": {}});
        assert!(super::result(&request, full).is_err());
    }

    /// A typed table's first result, worked out live, goes to steps.R as a
    /// plain run of the table's file (Q1125): replayed, it reads the table
    /// as it is then, not the numbers of that moment.
    #[test]
    fn a_live_first_result_is_recorded_as_a_plain_run_of_its_file() {
        let dir = tempfile::tempdir().unwrap();
        let spec = sandhill_proto::CompareSpec {
            table: "tables/psa.tsv".into(),
            groups: vec!["Vehicle".into(), "R1881".into()],
            row_names: true,
            one_row_is: sandhill_proto::OneRowIs::Sample,
            compare: sandhill_proto::CompareWith::Control,
            control: Some("Vehicle".into()),
            pairs: Vec::new(),
            correction: None,
            compare_as: sandhill_proto::CompareAs::Differences,
            test: None,
            left_out: Vec::new(),
            values_name: None,
            unit: None,
            options: Default::default(),
            output: None,
            figure: None,
            sandhill: None,
            measures: Vec::new(),
            group_column: None,
            block_column: None,
            repeat_is: None,
            inside: None,
            rows: Vec::new(),
            row_name: None,
            column_name: None,
            xy: None,
            survival: None,
            counts: None,
            as_groups: None,
        };
        let first = QuickRequest::CompareGroups {
            spec: Box::new(spec.clone()),
            live: true,
            record: true,
        };
        let kept = recorded(dir.path(), &first).unwrap();
        assert_eq!(
            kept,
            QuickRequest::CompareGroups {
                spec: Box::new(spec),
                live: false,
                record: false,
            }
        );
        let line = recorded_line(&kept).unwrap();
        assert!(line.contains("\"table\":\"tables/psa.tsv\""), "{line}");
        assert!(!line.contains("live") && !line.contains("record"), "{line}");
    }

    /// A Signal figure's tracks are the project's own files: a path
    /// relative to the project becomes full, and one that reaches outside
    /// it is refused before R reads anything.
    #[test]
    fn a_signal_figures_tracks_stay_in_the_project() {
        let dir = tempfile::tempdir().unwrap();
        let request = |path: &str| QuickRequest::Plot {
            plot: QuickPlot::SignalView,
            table: "regions_deseq2_R1881_vs_Vehicle".into(),
            settings: Box::new(QuickSettings {
                signal: Some(Box::new(sandhill_proto::QuickSignal {
                    name: "KLK3".into(),
                    tracks: vec![sandhill_proto::QuickSignalTrack {
                        group: "R1881".into(),
                        sample: None,
                        path: path.into(),
                        control: None,
                        scale: None,
                    }],
                    ..Default::default()
                })),
                ..Default::default()
            }),
            output: None,
        };
        let track = "results/pipeline/bwa/merged_replicate/bigwig/R1881.mRp.clN.bigWig";
        let QuickRequest::Plot { settings, .. } = resolve(dir.path(), &request(track)).unwrap()
        else {
            unreachable!()
        };
        assert_eq!(
            settings.signal.unwrap().tracks[0].path,
            dir.path().join(track).to_string_lossy()
        );
        for outside in [
            "../other/R1881.bigWig",
            "/tmp/R1881.bigWig",
            "results/../../x.bigWig",
        ] {
            assert!(resolve(dir.path(), &request(outside)).is_err(), "{outside}");
        }
    }

    #[test]
    fn signal_figures_are_named_by_a_plain_slug() {
        assert_eq!(signal_slug("KLK3"), "klk3");
        assert_eq!(signal_slug("NKX3-1"), "nkx3-1");
        assert_eq!(
            signal_slug("chr19:50,840,001-50,884,000"),
            "chr19-50840001-50884000"
        );
        assert_eq!(signal_slug(""), "view");
        assert_eq!(signal_slug(&"A".repeat(80)).len(), 40);
    }

    #[test]
    fn the_visible_line_quotes_json_for_r() {
        let request = QuickRequest::Load {
            file: "/tmp/it's.csv".into(),
            sheet: None,
            name: "de_results".into(),
        };
        let line = visible_code(&request, "abc", Path::new("/tmp"), None, None, None).unwrap();
        assert_eq!(
            line,
            r#".sandhill_quick('{"action":"load","file":"/tmp/it\'s.csv","name":"de_results"}', 'abc')"#
        );
    }

    #[test]
    fn requests_stay_in_the_session_folder() {
        let folder = Path::new("/tmp/session");
        let load = |file: &str, name: &str| QuickRequest::Load {
            file: file.into(),
            sheet: None,
            name: name.into(),
        };
        let resolved = resolve(folder, &load("de.csv", "de")).unwrap();
        assert_eq!(resolved, load("/tmp/session/de.csv", "de"));
        assert!(resolve(folder, &load("../x.csv", "de")).is_err());
        assert!(resolve(folder, &load("de.csv", "system('rm')")).is_err());
    }

    #[test]
    fn workbook_cannot_write_through_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("project");
        fs::create_dir_all(project.join("results")).unwrap();
        let original = dir.path().join("table.xlsx");
        fs::write(&original, "original").unwrap();
        std::os::unix::fs::symlink(&original, project.join("table.xlsx")).unwrap();
        std::os::unix::fs::symlink(&original, project.join("results/table.xlsx")).unwrap();
        for path in ["table.xlsx", "results/table.xlsx"] {
            assert!(
                resolve(
                    &project,
                    &QuickRequest::Workbook {
                        path: path.into(),
                        readme: Vec::new(),
                        sheets: Vec::new(),
                    }
                )
                .is_err()
            );
        }
        assert_eq!(fs::read_to_string(original).unwrap(), "original");
    }

    #[test]
    fn python_single_cell_objects_use_h5ad_under_results() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().canonicalize().unwrap();
        fs::create_dir(project.join(".sandhill")).unwrap();
        fs::create_dir(project.join("results")).unwrap();
        fs::write(
            project.join(GUIDED_RECORD),
            r#"{"kind":"single-cell","language":"python","version":1,"name":"Cells","inputs":[],"steps":[]}"#,
        ).unwrap();
        fs::write(project.join("results/filtered.h5ad"), "fixture").unwrap();
        fs::write(project.join("results/filtered.rds"), "fixture").unwrap();
        let cluster = |input: &str, output: &str| QuickRequest::ScCluster {
            input: input.into(),
            output: output.into(),
            settings: Default::default(),
        };
        let input = "results/filtered.h5ad";
        let output = "results/clustered.h5ad";
        assert!(resolve(&project, &cluster(input, output)).is_ok());
        assert!(resolve(&project, &cluster(input, input)).is_err());
        assert!(resolve(&project, &cluster(input, "clustered.h5ad")).is_err());
        assert!(resolve(&project, &cluster(input, "results/clustered.rds")).is_err());
        assert!(resolve(&project, &cluster("results/filtered.rds", output)).is_err());
    }

    #[test]
    fn single_cell_uses_local_matrices_and_only_writes_under_results() {
        use std::os::unix::fs::symlink;

        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("Project");
        let outside = temp.path().join("Elsewhere");
        fs::create_dir_all(project.join("results")).unwrap();
        fs::create_dir_all(project.join("data/matrix")).unwrap();
        fs::create_dir(&outside).unwrap();
        for name in [
            "results/filtered.rds",
            "data/matrix/barcodes.tsv",
            "data/matrix/features.tsv",
        ] {
            fs::write(project.join(name), "fixture").unwrap();
        }
        fs::write(outside.join("matrix.mtx"), "outside").unwrap();
        symlink(
            outside.join("matrix.mtx"),
            project.join("data/matrix/matrix.mtx"),
        )
        .unwrap();
        symlink(&outside, project.join("results/escape")).unwrap();
        let quality = |output: &str| QuickRequest::ScQuality {
            samples: vec![ScSample {
                name: "animal_1".into(),
                path: "data/matrix".into(),
                condition: None,
            }],
            cutoffs: Default::default(),
            output: output.into(),
        };
        assert!(resolve(&project, &quality("results/filtered.rds")).is_err());
        fs::remove_file(project.join("data/matrix/matrix.mtx")).unwrap();
        fs::write(project.join("data/matrix/matrix.mtx"), "fixture").unwrap();
        for output in [
            "filtered.rds",
            "results/filtered.csv",
            "results/escape/out.rds",
        ] {
            assert!(resolve(&project, &quality(output)).is_err(), "{output}");
        }
        assert!(resolve(&project, &quality("results/filtered.rds")).is_ok());
        let mut request = quality("results/filtered.rds");
        for (max_hb, max_ribo, valid) in [
            (0., Some(100.), true),
            (100., Some(0.), true),
            (-1., None, false),
            (101., None, false),
            (5., Some(f64::NAN), false),
            (5., Some(101.), false),
        ] {
            let QuickRequest::ScQuality { cutoffs, .. } = &mut request else {
                unreachable!();
            };
            cutoffs.max_hb = max_hb;
            cutoffs.max_ribo = max_ribo;
            assert_eq!(resolve(&project, &request).is_ok(), valid, "{request:?}");
        }
        let cluster = |output: &str| QuickRequest::ScCluster {
            input: "results/filtered.rds".into(),
            settings: Default::default(),
            output: output.into(),
        };
        assert!(resolve(&project, &cluster("results/filtered.rds")).is_err());
        assert!(resolve(&project, &cluster("results/clustered.rds")).is_ok());
        let markers = |table: &str| QuickRequest::ScMarkers {
            input: "results/filtered.rds".into(),
            table: table.into(),
        };
        for table in ["../markers", "sc", "SC_CLUSTER_NAMES", "if"] {
            assert!(resolve(&project, &markers(table)).is_err(), "{table}");
        }
        let resolved = resolve(&project, &markers("markers")).unwrap();
        let live = visible_code(&resolved, "r1", &project, None, None, None).unwrap();
        assert!(live.contains("directory = "), "{live}");
        assert!(
            !recorded_line(&markers("markers"))
                .unwrap()
                .contains(&*project.to_string_lossy())
        );
    }

    /// `results` itself may lead to a data disk: its files keep their names
    /// in the project. A link further down still leads out of it.
    #[test]
    fn results_that_a_link_leads_to_are_the_projects_own() {
        use std::os::unix::fs::symlink;
        let temp = tempfile::tempdir().unwrap();
        let temp = temp.path().canonicalize().unwrap();
        let (project, data) = (temp.join("Project"), temp.join("data disk/results"));
        fs::create_dir(&project).unwrap();
        fs::create_dir_all(&data).unwrap();
        symlink(&data, project.join("results")).unwrap();
        fs::write(data.join("sc_named.rds"), "fixture").unwrap();
        let request = |input: &str| QuickRequest::ScCompare {
            input: input.into(),
            samples: vec![],
            conditions: vec!["control".into(), "stimulated".into()],
            settings: Default::default(),
            output: "results/sc_compared.rds".into(),
            directory: PSEUDOBULK.into(),
        };
        let named = request("results/sc_named.rds");
        let live = resolve(&project, &named).unwrap();
        let QuickRequest::ScCompare { input, output, .. } = &live else {
            unreachable!()
        };
        assert_eq!(Path::new(input), project.join("results/sc_named.rds"));
        assert_eq!(Path::new(output), project.join("results/sc_compared.rds"));
        assert_eq!(recorded(&project, &live).unwrap(), named);

        fs::write(temp.join("theirs.rds"), "fixture").unwrap();
        symlink(temp.join("theirs.rds"), data.join("theirs.rds")).unwrap();
        assert!(resolve(&project, &request("results/theirs.rds")).is_err());
        fs::create_dir(temp.join("more")).unwrap();
        symlink(temp.join("more"), data.join("pseudobulk")).unwrap();
        assert!(resolve(&project, &named).is_err());
        fs::remove_file(data.join("pseudobulk")).unwrap();

        fs::rename(&data, temp.join("away")).unwrap();
        let why = resolve(&project, &named).unwrap_err().to_string();
        assert!(why.contains("results"), "{why}");
    }

    #[test]
    fn geo_counts_keep_the_authors_id_type_and_only_sample_columns() {
        let request = QuickRequest::LoadGeoCounts {
            file: "data/GSE1_counts.tsv".into(),
            annotation: None,
            name: "counts".into(),
            fallback_organism: None,
        };
        for (gene, ids) in [("EnsemblID", GeneIds::Ensembl), ("Symbol", GeneIds::Symbol)] {
            let reply = json!({
                "table": {"name": "counts", "rows": 2, "columns": [
                    {"name": GEO_SYMBOL_COLUMN, "kind": "text", "missing": 0, "distinct": 2},
                    {"name": gene, "kind": "text", "missing": 0, "distinct": 2},
                    {"name": "control", "kind": "number", "missing": 0, "distinct": 2, "whole": true},
                    {"name": "treated", "kind": "number", "missing": 0, "distinct": 2, "whole": true}
                ]},
                "facts": {"column": GEO_SYMBOL_COLUMN}
            });
            let found = result(&request, reply).unwrap();
            assert_eq!(found.facts["column"], GEO_SYMBOL_COLUMN);
            let table = found.table.unwrap();
            assert_eq!(table.recognition.kind, QuickTableKind::Counts);
            assert_eq!(table.recognition.gene.as_deref(), Some(gene));
            assert_eq!(table.recognition.gene_ids, Some(ids));
            assert_eq!(table.recognition.samples, ["control", "treated"]);
            assert_eq!(table.recognition.values, Some(QuickValues::Counts));
        }
    }

    #[test]
    fn single_cell_results_keep_the_sentence_facts_and_table() {
        let request = QuickRequest::ScMarkers {
            input: "results/sc_clustered.rds".into(),
            table: "markers".into(),
        };
        let facts = json!({"top": [{"cluster": "1", "genes": ["A", "B"]}]});
        let sentence = "2 markers: Cluster 1, A. These markers describe clusters, not differences between conditions.";
        let result = result(
            &request,
            json!({
                "sentence": sentence, "facts": facts,
                "table": {"name": "markers", "rows": 2, "columns": []}
            }),
        )
        .unwrap();
        assert_eq!(result.sentence.as_deref(), Some(sentence));
        assert_eq!(result.facts, facts);
        let table = result.table.unwrap();
        assert_eq!(table.file, "results/markers.csv");
        assert_eq!(table.rows, 2);
        let dir = tempfile::tempdir().unwrap();
        record_step(dir.path(), &QuickRequest::ScRead { samples: vec![] }).unwrap();
        assert!(!dir.path().join("steps.R").exists());
        record_step(dir.path(), &request).unwrap();
        let steps = fs::read_to_string(dir.path().join("steps.R")).unwrap();
        assert!(steps.contains(&recorded_line(&request).unwrap()));
    }

    /// A Clusters step that integrates its samples is recorded with the
    /// words about running it elsewhere above it (Juanjose, 2026-12-12,
    /// Q1277).
    #[test]
    fn steps_r_says_what_a_run_elsewhere_does_after_integration() {
        let clusters = |integrate| QuickRequest::ScCluster {
            input: "results/sc_filtered.rds".into(),
            settings: sandhill_proto::ScClusterSettings {
                integrate,
                ..Default::default()
            },
            output: "results/sc_clustered.rds".into(),
        };
        let dir = tempfile::tempdir().unwrap();
        let steps = || fs::read_to_string(dir.path().join("steps.R")).unwrap();
        record_step(dir.path(), &clusters(false)).unwrap();
        assert!(!steps().contains("one cell in a hundred"), "{}", steps());
        record_step(dir.path(), &clusters(true)).unwrap();
        let line = recorded_line(&clusters(true)).unwrap();
        assert!(
            steps().ends_with(&format!("{INTEGRATION_COMMENT}{line}\n")),
            "{}",
            steps()
        );
        for words in [
            "another computer",
            "another R",
            "another number of threads",
            "about one cell in a hundred",
            "results/ are the record",
        ] {
            assert!(
                INTEGRATION_COMMENT.replace("\n# ", " ").contains(words),
                "{words}"
            );
        }
        assert!(
            INTEGRATION_COMMENT
                .lines()
                .all(|line| line.starts_with("# ") && line.len() <= 78)
        );
    }

    #[test]
    fn compare_keeps_portable_paths_and_returns_both_kinds_of_tables() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::create_dir(root.join("results")).unwrap();
        fs::write(root.join("results/named.rds"), "fixture").unwrap();
        let compare = |directory: &str| QuickRequest::ScCompare {
            input: "results/named.rds".into(),
            samples: vec![],
            conditions: vec!["control".into(), "stimulated".into()],
            settings: Default::default(),
            output: "results/sc_compared.rds".into(),
            directory: directory.into(),
        };
        let request = compare(PSEUDOBULK);
        let live = resolve(&root, &request).unwrap();
        let QuickRequest::ScCompare { directory, .. } = &live else {
            unreachable!()
        };
        assert_eq!(Path::new(directory), root.join(PSEUDOBULK));
        assert_eq!(recorded(&root, &live).unwrap(), request);
        assert!(resolve(&root, &compare("results/elsewhere")).is_err());
        std::os::unix::fs::symlink(dir.path(), directory).unwrap();
        assert!(resolve(&root, &request).is_err());

        let file = format!("{PSEUDOBULK}/B_cells/changed_stimulated_vs_control.csv");
        let out = result(
            &request,
            json!({
                "sentence": "Changed genes in B cells.",
                "facts": {"outputs": [file, format!("{PSEUDOBULK}/summary.csv")]},
                "table": {"name": "pb_summary", "rows": 1, "columns": []},
                "tables": [{
                    "name": "pb_B_cells_stimulated_vs_control",
                    "rows": 12, "columns": [], "file": file
                }],
            }),
        )
        .unwrap();
        assert_eq!(out.sentence.as_deref(), Some("Changed genes in B cells."));
        assert_eq!(out.table.unwrap().file, format!("{PSEUDOBULK}/summary.csv"));
        assert_eq!(out.tables[0].file, file);
        assert_eq!(out.tables[0].recognition.kind, QuickTableKind::Results);
        assert_eq!(out.facts["outputs"][0], file);
    }

    #[test]
    fn single_cell_pathways_keeps_its_input_and_terms_tables_portable() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::create_dir(root.join("results")).unwrap();
        fs::write(root.join("results/sc_compared.rds"), "fixture").unwrap();
        let request = QuickRequest::ScPathways {
            input: "results/sc_compared.rds".into(),
            organism: "human".into(),
            cutoffs: Default::default(),
            settings: Default::default(),
            directory: SC_PATHWAYS.into(),
        };
        let resolved = resolve(&root, &request).unwrap();
        assert_eq!(recorded(&root, &resolved).unwrap(), request);
        std::os::unix::fs::symlink(dir.path(), root.join(SC_GENESETS)).unwrap();
        assert!(resolve(&root, &request).is_err());

        let file = format!("{SC_PATHWAYS}/T_cells/treated_vs_control_up.csv");
        let response = |file: &str| {
            json!({
                "sentence": "Found one term.",
                "facts": {"pathways": []},
                "tables": [{"name": "pw_T_cells_treated_vs_control_up", "rows": 1,
                            "columns": [], "file": file}],
            })
        };
        let out = result(&request, response(&file)).unwrap();
        assert_eq!(out.tables[0].file, file);
        assert_eq!(out.tables[0].recognition.kind, QuickTableKind::Enrichment);
        assert!(result(&request, response("results/pathways/../../other.csv")).is_err());
    }

    #[test]
    fn the_reply_is_the_marked_line() {
        let out = "note\nSANDHILL_QUICK_t1:{\"facts\":{\"rows\":3}}\n";
        assert_eq!(reply(out, "t1").unwrap(), json!({"facts": {"rows": 3}}));
        assert!(reply(out, "t2").is_err());
    }

    #[test]
    fn a_volcano_sentence_names_the_groups_only_when_known() {
        let facts = json!({"tested": 18234, "up": 610, "down": 624, "missing": 12,
            "top_up": ["IFIT1", "MX1", "ISG15", "OAS1"], "top_down": ["COL1A1"]});
        let mut settings = QuickSettings {
            cutoffs: QuickCutoffs::default(),
            ..QuickSettings::default()
        };
        let unknown = sentence(QuickPlot::Volcano, &settings, &facts).unwrap();
        assert_eq!(
            unknown,
            "1,234 of 18,234 genes pass the cutoffs (adjusted p below 0.05, more than 2-fold): 610 with a positive fold change, 624 negative. The table doesn't say which group is higher. Most significant: IFIT1, MX1 and ISG15 up; COL1A1 down. 12 genes have no adjusted p-value and are left out."
        );
        settings.comparison = Some(QuickComparison {
            higher: "treated".into(),
            lower: "control".into(),
        });
        let known = sentence(QuickPlot::Volcano, &settings, &facts).unwrap();
        assert!(known.contains("610 higher in treated, 624 higher in control."));
    }

    #[test]
    fn folds_read_plainly() {
        assert_eq!(fold(1.0), "2-fold");
        assert_eq!(fold(0.585), "1.5-fold");
        assert_eq!(thousands(1234567), "1,234,567");
    }

    fn enrich_with(
        method: QuickEnrichMethod,
        tables: &[&str],
        organism: &str,
        directory: &str,
    ) -> QuickRequest {
        QuickRequest::Enrich {
            table: "de".into(),
            settings: Box::new(QuickEnrichSettings {
                gene: "gene".into(),
                ids: GeneIds::Ensembl,
                organism: organism.into(),
                fc: "log2FoldChange".into(),
                padj: "padj".into(),
                pvalue: Some("pvalue".into()),
                cutoffs: QuickCutoffs::default(),
                choices: QuickEnrichChoices {
                    method,
                    ..QuickEnrichChoices::default()
                },
                comparison: None,
                object: "pathways".into(),
                tables: tables.iter().map(|name| name.to_string()).collect(),
                directory: directory.into(),
                regions: None,
            }),
        }
    }

    fn enrich(up: &str, down: &str, organism: &str, directory: &str) -> QuickRequest {
        enrich_with(
            QuickEnrichMethod::ClusterProfiler,
            &[up, down],
            organism,
            directory,
        )
    }

    fn choices(request: &mut QuickRequest) -> &mut QuickEnrichChoices {
        match request {
            QuickRequest::Enrich { settings, .. } => &mut settings.choices,
            _ => unreachable!("an enrichment"),
        }
    }

    #[test]
    fn pathway_tables_go_in_the_results_folder() {
        let folder = Path::new("/tmp/session");
        let QuickRequest::Enrich { settings, .. } =
            resolve(folder, &enrich("go_up", "go_down", "human", "results")).unwrap()
        else {
            panic!("still an enrichment");
        };
        assert_eq!(settings.directory, "/tmp/session/results");
        let gsea =
            |tables: &[&str]| enrich_with(QuickEnrichMethod::Fgsea, tables, "human", "results");
        assert!(resolve(folder, &gsea(&["gsea"])).is_ok());
        let mut too_strict = enrich("go_up", "go_down", "human", "results");
        choices(&mut too_strict).term_padj = 0.;
        let mut sizes = enrich("go_up", "go_down", "human", "results");
        choices(&mut sizes).min_size = 600;
        for refused in [
            enrich("go_up", "go_down", "human", "elsewhere"),
            enrich("go_up", "go_up", "human", "results"),
            enrich("de", "go_down", "human", "results"),
            enrich("go up", "go_down", "human", "results"),
            enrich("go_up", "go_down", "zebrafish", "results"),
            // The object is a new name too.
            enrich("pathways", "go_down", "human", "results"),
            // Two tables for over-representation, one for GSEA.
            enrich_with(
                QuickEnrichMethod::ClusterProfiler,
                &["go_up"],
                "human",
                "results",
            ),
            gsea(&["gsea_up", "gsea_down"]),
            too_strict,
            sizes,
        ] {
            assert!(resolve(folder, &refused).is_err(), "{refused:?}");
        }
    }

    #[test]
    fn a_gmt_file_from_elsewhere_is_copied_into_data_and_recorded_there() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("project");
        fs::create_dir_all(&folder).unwrap();
        let downloads = dir.path().join("Downloads");
        fs::create_dir_all(&downloads).unwrap();
        let outside = downloads.join("sets.gmt");
        fs::write(&outside, "Interferon\tTEST:1\tIFIT1\tMX1\n").unwrap();
        let with_gmt = |gmt: Option<&Path>| {
            let mut request = enrich_with(QuickEnrichMethod::Fgsea, &["gsea"], "human", "results");
            let choices = choices(&mut request);
            choices.sets = QuickGeneSets::Gmt;
            choices.gmt = gmt.map(|path| path.to_string_lossy().into_owned());
            request
        };
        let gmt_of = |request: &QuickRequest| match request {
            QuickRequest::Enrich { settings, .. } => settings.choices.gmt.clone().unwrap(),
            _ => unreachable!("an enrichment"),
        };

        let request = with_gmt(Some(&outside));
        let copy = folder.join("data/sets.gmt");
        assert_eq!(
            gmt_of(&resolve(&folder, &request).unwrap()),
            copy.to_string_lossy()
        );
        assert_eq!(fs::read(&copy).unwrap(), fs::read(&outside).unwrap());
        let kept = recorded(&folder, &request).unwrap();
        assert_eq!(gmt_of(&kept), "data/sets.gmt");
        record_step(&folder, &kept).unwrap();
        let steps = fs::read_to_string(folder.join("steps.R")).unwrap();
        assert!(steps.contains(r#""gmt":"data/sets.gmt""#), "{steps}");
        assert!(!steps.contains("Downloads"), "{steps}");
        // The same file again is the same copy.
        assert!(resolve(&folder, &request).is_ok());

        // Another file of that name is refused, and the copy kept.
        let other = dir.path().join("Other/sets.gmt");
        fs::create_dir_all(other.parent().unwrap()).unwrap();
        fs::write(&other, "Replication\tTEST:2\tMCM2\n").unwrap();
        let err = resolve(&folder, &with_gmt(Some(&other))).unwrap_err();
        assert!(
            err.to_string()
                .contains("A different file named sets.gmt is already in the data folder"),
            "{err:#}"
        );
        assert_eq!(fs::read(&copy).unwrap(), fs::read(&outside).unwrap());

        // A file in the folder is used where it is, by its path there.
        let own = folder.join("genesets/mine.gmt");
        fs::create_dir_all(own.parent().unwrap()).unwrap();
        fs::write(&own, "Mine\tTEST:3\tA\n").unwrap();
        let request = with_gmt(Some(&own));
        assert_eq!(
            Path::new(&gmt_of(&resolve(&folder, &request).unwrap())),
            fs::canonicalize(&own).unwrap()
        );
        assert_eq!(
            gmt_of(&recorded(&folder, &request).unwrap()),
            "genesets/mine.gmt"
        );
        let mut relative = with_gmt(None);
        choices(&mut relative).gmt = Some("genesets/mine.gmt".into());
        assert_eq!(
            gmt_of(&resolve(&folder, &relative).unwrap()),
            own.to_string_lossy()
        );
        assert_eq!(recorded(&folder, &relative).unwrap(), relative);

        let mut wrong = with_gmt(None);
        for gmt in ["../sets.gmt", "genesets/missing.gmt", "sets.txt"] {
            choices(&mut wrong).gmt = Some(gmt.into());
            assert!(resolve(&folder, &wrong).is_err(), "{gmt}");
        }
        assert!(resolve(&folder, &with_gmt(None)).is_err());
    }

    #[test]
    fn keeping_a_gmt_does_not_write_through_linked_destinations() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("project");
        let data = folder.join("data");
        fs::create_dir_all(&data).unwrap();
        let source = dir.path().join("sets.gmt");
        fs::write(&source, "chosen gene sets").unwrap();
        let original = dir.path().join("not created.gmt");
        let dest = data.join("sets.gmt");
        std::os::unix::fs::symlink(&original, &dest).unwrap();
        let gmt = source.to_str().unwrap();
        assert!(project_gmt(&folder, gmt, true).is_err());
        assert!(!original.exists());
        assert_eq!(fs::read_link(&dest).unwrap(), original);

        fs::remove_file(&dest).unwrap();
        fs::remove_dir(&data).unwrap();
        let external = dir.path().join("external");
        fs::create_dir(&external).unwrap();
        std::os::unix::fs::symlink(&external, &data).unwrap();
        assert!(project_gmt(&folder, gmt, true).is_err());
        assert!(!external.join("sets.gmt").exists());
    }

    /// A column as the template describes it.
    fn described(name: &str, kind: &str, distinct: u64, patterns: Value) -> Value {
        json!({"name": name, "kind": kind, "missing": 0, "distinct": distinct,
            "examples": [], "whole": kind == "number", "patterns": patterns})
    }

    /// clusterProfiler's columns as PubOmixR gives them, with `rows` terms.
    fn go_table(name: &str, rows: u64) -> Value {
        let text = |n: &str, patterns: Value| described(n, "text", rows, patterns);
        let number = |n: &str| described(n, "number", rows, json!({}));
        json!({"name": name, "rows": rows, "columns": [
            text("term_id", json!({"go": rows})),
            text("term_name", json!({})),
            text("GeneRatio", json!({"ratio": rows})),
            text("BgRatio", json!({"ratio": rows})),
            number("RichFactor"), number("FoldEnrichment"), number("zScore"),
            number("pvalue"), number("p.adjust"), number("qvalue"),
            text("geneID", json!({"gene_lists": rows})),
            number("Count"),
            text("source", json!({})),
        ]})
    }

    #[test]
    fn pathway_tables_are_recognised_as_enrichment_and_recorded() {
        let request = enrich("go_up", "go_down", "human", "results");
        let reply = json!({
            "tables": [go_table("go_up", 12), go_table("go_down", 0)],
            "facts": {"up": 12, "down": 0, "tested": 15310, "up_genes": 40, "down_genes": 3,
                "no_symbol": 0}
        });
        let result = result(&request, reply).unwrap();
        assert_eq!(
            result.sentence.as_deref(),
            Some("12 terms for the genes higher and 0 for those lower, from 15,310 genes tested.")
        );
        let [up, down] = result.tables.as_slice() else {
            panic!("two tables: {:?}", result.tables);
        };
        assert_eq!(up.file, "results/go_up.csv");
        assert_eq!(down.file, "results/go_down.csv");
        for table in [up, down] {
            let found = &table.recognition;
            assert_eq!(found.kind, QuickTableKind::Enrichment, "{}", table.name);
            assert_eq!(found.tool.as_deref(), Some("clusterProfiler"));
            assert_eq!(found.term.as_deref(), Some("term_name"));
            assert_eq!(found.padj.as_deref(), Some("p.adjust"));
            assert_eq!(found.count.as_deref(), Some("Count"));
            assert_eq!(found.ratio.as_deref(), Some("GeneRatio"));
        }
        let stray = json!({"tables": [go_table("other", 1)], "facts": {}});
        assert!(super::result(&request, stray).is_err());

        let dir = tempfile::tempdir().unwrap();
        record_step(dir.path(), &request).unwrap();
        let steps = std::fs::read_to_string(dir.path().join("steps.R")).unwrap();
        assert!(steps.contains(r#""action":"enrich""#), "{steps}");
        assert!(steps.contains(r#""directory":"results""#), "{steps}");
    }

    #[test]
    fn gsea_says_which_group_its_gene_sets_are_higher_in() {
        let mut request = enrich_with(QuickEnrichMethod::Fgsea, &["gsea"], "human", "results");
        let rows = 24;
        let text = |n: &str, patterns: Value| described(n, "text", rows, patterns);
        let number = |n: &str| described(n, "number", rows, json!({}));
        let table = json!({"name": "gsea", "rows": rows, "columns": [
            text("pathway", json!({})), text("term_id", json!({"pathway": rows})),
            text("source", json!({})), text("term_name", json!({})),
            number("pval"), number("padj"), number("log2err"), number("ES"), number("NES"),
            number("size"), text("leadingEdge", json!({"gene_lists": rows})),
        ]});
        let reply = json!({"tables": [table],
            "facts": {"up": 18, "down": 6, "ranked": 15310, "no_symbol": 635}});
        let found = result(&request, reply.clone()).unwrap();
        assert_eq!(
            found.sentence.as_deref(),
            Some(
                "18 gene sets with a positive NES and 6 negative, from 15,310 genes ranked. 635 genes without a gene symbol are left out."
            )
        );
        let recognition = &found.tables[0].recognition;
        assert_eq!(recognition.kind, QuickTableKind::Enrichment);
        assert_eq!(recognition.tool.as_deref(), Some("fgsea"));
        assert_eq!(recognition.term.as_deref(), Some("term_name"));
        assert_eq!(recognition.padj.as_deref(), Some("padj"));
        assert_eq!(recognition.count.as_deref(), Some("size"));
        if let QuickRequest::Enrich { settings, .. } = &mut request {
            settings.comparison = Some(QuickComparison {
                higher: "GBM".into(),
                lower: "control".into(),
            });
        }
        let mut facts = reply.clone();
        facts["facts"]["no_symbol"] = json!(0);
        assert_eq!(
            result(&request, facts).unwrap().sentence.as_deref(),
            Some("18 gene sets higher in GBM and 6 higher in control, from 15,310 genes ranked.")
        );
        // Its plots leave the saying to the step.
        assert_eq!(
            sentence(
                QuickPlot::GseaVolcano,
                &QuickSettings::default(),
                &json!({"up": 1})
            ),
            None
        );
    }

    #[test]
    fn quality_says_its_warnings_and_is_not_recorded() {
        let request = QuickRequest::Quality {
            table: "counts".into(),
            settings: Box::default(),
        };
        assert!(resolve(Path::new("/tmp/s"), &request).is_ok());
        let passed = json!({"facts": {"checks": [
            {"outcome": "pass", "text": "Library sizes are similar: 21.0 to 26.4 million reads."},
            {"outcome": "pass", "text": "Each sample is most like its own group."}]}});
        assert_eq!(
            result(&request, passed).unwrap().sentence.as_deref(),
            Some("No warnings.")
        );
        let warned = json!({"facts": {"checks": [
            {"outcome": "warning", "text": "trt_2's library is small: 9.8 million reads, against a median of 23.1 million."},
            {"outcome": "warning", "text": "trt_2 is more like the control samples than the other treated samples."}]}});
        assert_eq!(
            result(&request, warned).unwrap().sentence.as_deref(),
            Some(
                "2 warnings: trt_2's library is small: 9.8 million reads, against a median of 23.1 million. trt_2 is more like the control samples than the other treated samples."
            )
        );
        assert!(result(&request, json!({"facts": {}})).is_err());

        let dir = tempfile::tempdir().unwrap();
        record_step(dir.path(), &request).unwrap();
        assert!(!dir.path().join("steps.R").exists());
    }
}
