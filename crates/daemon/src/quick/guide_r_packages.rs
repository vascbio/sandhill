//! Check ATAC-seq's remaining R steps in the session that will run them.

use std::collections::BTreeSet;

use sandhill_proto::{
    GuidedAnalysis, GuidedStepId as Step, QuickDeBatch, QuickDeMethod, QuickEnrichChoices,
    QuickEnrichMethod, QuickGeneSets, QuickProblem, QuickRequest, ReadsOrganism,
};

const QUALITY: &[(&str, &[&str])] = &[
    ("Library sizes", &["ggplot2", "ggsci"]),
    ("Count distribution", &["ggplot2", "ggsci"]),
    ("PCA", &["ggplot2", "ggrepel", "ggsci"]),
    ("Sample correlation", &["pheatmap", "ggsci"]),
];

pub(crate) fn remaining(
    analysis: &GuidedAnalysis,
    at: Step,
    request: &QuickRequest,
    enrichment: &QuickEnrichChoices,
) -> BTreeSet<&'static str> {
    if !analysis.kind.peaks() {
        return BTreeSet::new();
    }
    let mut packages = BTreeSet::new();
    for step in analysis
        .step_order()
        .iter()
        .copied()
        .skip_while(|step| *step != at)
    {
        match step {
            Step::Samples => {
                if matches!(request, QuickRequest::Load { file, .. } if super::guide_workbook::is_excel(file))
                {
                    packages.insert("readxl");
                }
            }
            Step::Quality => packages.extend(
                QUALITY
                    .iter()
                    .flat_map(|(_, packages)| packages.iter().copied()),
            ),
            Step::NearbyGenes => packages.extend([
                "ChIPseeker",
                "txdbmaker",
                "rtracklayer",
                "AnnotationDbi",
                "GenomicRanges",
                "IRanges",
                "GenomeInfoDb",
                "ggplot2",
            ]),
            Step::Changed => {
                packages.extend(["PubOmixR", "ggplot2", "ggrepel", "pheatmap", "ggsci"]);
                // The Signal at the most changed regions reads the tracks
                // with rtracklayer, which Nearby genes installs already.
                packages.extend(["rtracklayer", "GenomicRanges", "IRanges", "GenomeInfoDb"]);
                if let QuickRequest::Differential { settings, .. } = request {
                    match settings.method {
                        QuickDeMethod::Deseq2 => {
                            packages.insert("DESeq2");
                            if settings.shrink {
                                packages.insert("apeglm");
                            }
                        }
                        QuickDeMethod::Edger => packages.extend(["edgeR"]),
                        QuickDeMethod::Limma => packages.extend(["edgeR", "limma"]),
                    }
                    match settings.batch {
                        QuickDeBatch::Sva | QuickDeBatch::CombatSeq { .. } => {
                            packages.extend(["sva"])
                        }
                        QuickDeBatch::Ruv => packages.extend(["RUVSeq", "edgeR", "limma"]),
                        QuickDeBatch::CombatRef { .. } => packages.extend(["edgeR", "matrixStats"]),
                        _ => {}
                    }
                } else if at != Step::Changed {
                    packages.insert("DESeq2");
                }
            }
            Step::Motifs => {
                packages.extend([
                    "monaLisa",
                    "TFBSTools",
                    "Biostrings",
                    "Rsamtools",
                    "GenomicRanges",
                    "SummarizedExperiment",
                    "BiocParallel",
                    "IRanges",
                    "GenomeInfoDb",
                    "ggplot2",
                    // Its figures in PubOmixR's style, loaded by the step
                    // itself (Juanjose, 2026-12-07, Q910).
                    "PubOmixR",
                ]);
                if !matches!(request, QuickRequest::AtacMotifs { settings, .. } if settings.pwms.is_some())
                {
                    packages.insert("RSQLite");
                }
            }
            Step::Pathways => {
                packages.extend(["PubOmixR", "tibble", "ggplot2", "patchwork"]);
                let (choices, mouse) = match request {
                    QuickRequest::Enrich { settings, .. } => {
                        (&settings.choices, settings.organism == "mouse")
                    }
                    _ => (
                        enrichment,
                        analysis
                            .reads
                            .as_ref()
                            .is_some_and(|reads| reads.selection.organism == ReadsOrganism::Mouse),
                    ),
                };
                let organism = if mouse {
                    "org.Mm.eg.db"
                } else {
                    "org.Hs.eg.db"
                };
                match choices.method {
                    QuickEnrichMethod::ClusterProfiler => {
                        packages.insert("clusterProfiler");
                        if choices.sets.is_go() {
                            packages.insert(organism);
                        } else {
                            packages.insert("fgsea");
                            match choices.sets {
                                QuickGeneSets::Gmt => {}
                                QuickGeneSets::Transfac => packages.extend(["msigdbr"]),
                                _ => packages.extend(["geneset", "AnnotationDbi", organism]),
                            }
                        }
                    }
                    QuickEnrichMethod::GProfiler => packages.extend(["gprofiler2"]),
                    QuickEnrichMethod::Fgsea => packages.extend(["fgsea", "ggrepel", "ggridges"]),
                }
            }
            _ => {}
        }
    }
    if !packages.is_empty() {
        packages.insert("jsonlite");
    }
    packages
}

const MISSING: &str = "SANDHILL_MISSING_R\t";

pub(crate) fn check_code(packages: &BTreeSet<&str>) -> String {
    let names = packages
        .iter()
        .map(|name| format!("\"{name}\""))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "local({{\n  packages <- c({names})\n  missing <- packages[!vapply(packages, requireNamespace, logical(1), quietly = TRUE)]\n  if (length(missing)) cat(paste0(\"SANDHILL_MISSING_R\\t\", missing), sep = \"\\n\")\n}})"
    )
}

pub(crate) fn problem(stdout: &str, packages: &BTreeSet<&str>, at: Step) -> Option<QuickProblem> {
    let missing: BTreeSet<&str> = stdout
        .lines()
        .filter_map(|line| line.strip_prefix(MISSING))
        .filter(|name| packages.contains(name))
        .collect();
    if missing.is_empty() {
        return None;
    }
    let missing_packages: Vec<String> = missing.iter().map(|name| (*name).to_owned()).collect();
    let mut message = format!("Missing R packages: {}.", missing_packages.join(", "));
    for (label, required) in QUALITY
        .iter()
        .filter(|_| matches!(at, Step::Samples | Step::Quality))
    {
        let missing_for_figure: Vec<&str> = required
            .iter()
            .copied()
            .filter(|name| missing.contains(name))
            .collect();
        if !missing_for_figure.is_empty() {
            message.push_str(&format!(
                " {label} was not drawn (needs {}).",
                missing_for_figure.join(", ")
            ));
        }
    }
    message.push_str(" Open R and Python on this device, select the R used by this analysis, and add the missing packages under Bulk ATAC-seq, Explore a Table, or Pathways and gene sets. Then retry the step.");
    Some(QuickProblem {
        message,
        missing_packages,
        python_compatibility: None,
        doublet_fallback: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_packages_name_every_affected_quality_figure() {
        let mut packages: BTreeSet<_> = QUALITY
            .iter()
            .flat_map(|(_, packages)| packages.iter().copied())
            .collect();
        packages.extend(["ChIPseeker", "txdbmaker"]);
        let problem = problem(
            "SANDHILL_MISSING_R\tggsci\nSANDHILL_MISSING_R\tpheatmap\nSANDHILL_MISSING_R\tChIPseeker\nSANDHILL_MISSING_R\ttxdbmaker\n",
            &packages,
            Step::Quality,
        ).unwrap();
        assert_eq!(
            problem.missing_packages,
            ["ChIPseeker", "ggsci", "pheatmap", "txdbmaker"]
        );
        for (label, _) in QUALITY {
            assert!(problem.message.contains(&format!("{label} was not drawn")));
        }
        assert!(problem.message.contains("Open R and Python"));
    }

    /// A Guide step's Install goes through the package plan, which picks
    /// each package's source: every package a step can say is missing is
    /// one Sandhill knows, so none rests on a guess or on Bioconductor's
    /// list being reachable, and PubOmixR comes from its pinned commit.
    #[test]
    fn every_package_a_step_names_has_a_known_source() {
        use super::super::{package_plan, setup};
        let known = |name: &str| {
            setup::source_of(name).is_some()
                || package_plan::kits()
                    .flat_map(|kit| kit.r)
                    .any(|(known, _)| *known == name)
        };
        let named = [
            // `remaining`, every branch.
            "readxl",
            "ggplot2",
            "ggsci",
            "ggrepel",
            "pheatmap",
            "ChIPseeker",
            "txdbmaker",
            "rtracklayer",
            "AnnotationDbi",
            "GenomicRanges",
            "IRanges",
            "GenomeInfoDb",
            "PubOmixR",
            "DESeq2",
            "apeglm",
            "edgeR",
            "limma",
            "sva",
            "RUVSeq",
            "monaLisa",
            "TFBSTools",
            "Biostrings",
            "Rsamtools",
            "SummarizedExperiment",
            "BiocParallel",
            "RSQLite",
            "tibble",
            "patchwork",
            "org.Hs.eg.db",
            "clusterProfiler",
            "fgsea",
            "msigdbr",
            "geneset",
            "gprofiler2",
            "ggridges",
            "jsonlite",
            // quick.R's `need_packages` with names of their own.
            "tximport",
            "ComplexHeatmap",
            "enrichit",
            "writexl",
            "Seurat",
            "SeuratObject",
            "scop",
            "speckle",
            // Compare groups of the image, RT-qPCR and Western blot Guides.
            "emmeans",
            "multcomp",
            "nlme",
            "survival",
        ];
        let unknown: Vec<_> = named.iter().filter(|name| !known(name)).collect();
        assert!(unknown.is_empty(), "no known source: {unknown:?}");
        for name in ["fgsea", "DESeq2", "ChIPseeker", "monaLisa", "TFBSTools"] {
            assert!(package_plan::bioconductor(name), "{name}");
        }
        for name in ["ggplot2", "ggridges", "msigdbr", "emmeans"] {
            assert!(!package_plan::bioconductor(name), "{name}");
        }
        assert_eq!(setup::github_pin("PubOmixR"), Some(setup::PUBOMIXR));
    }
}
