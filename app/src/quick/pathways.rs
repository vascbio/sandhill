//! Find Enriched Pathways with PubOmixR (Juanjose, 2026-11-21;
//! `docs/design/pubomixr-plan.md`): the choices kept on the card, the
//! request for a results table, and the plots of a result. Explore's card
//! and the guided Pathways step share them; `view::quick::pathways` draws
//! the choices.

use sandhill_proto::{
    GeneIds, Known, QuickCard, QuickCardTable, QuickEnrichChoices, QuickEnrichMethod,
    QuickEnrichSettings, QuickGeneSets, QuickPlot, QuickRequest, QuickResult, QuickSettings,
    QuickTable,
};

use super::{comparison, plot_label, usable, variable_name};

pub const METHODS: [QuickEnrichMethod; 3] = [
    QuickEnrichMethod::ClusterProfiler,
    QuickEnrichMethod::GProfiler,
    QuickEnrichMethod::Fgsea,
];

pub fn method_label(method: QuickEnrichMethod) -> &'static str {
    match method {
        QuickEnrichMethod::ClusterProfiler => "Over-representation (clusterProfiler)",
        QuickEnrichMethod::GProfiler => "Over-representation (g:Profiler)",
        QuickEnrichMethod::Fgsea => "GSEA (fgsea)",
    }
}

/// The line under a method, when it needs one.
pub fn method_note(method: QuickEnrichMethod) -> Option<&'static str> {
    match method {
        QuickEnrichMethod::ClusterProfiler => None,
        QuickEnrichMethod::GProfiler => {
            Some("Sends the gene lists to the g:Profiler website (biit.cs.ut.ee); needs internet.")
        }
        QuickEnrichMethod::Fgsea => Some(
            "Ranks every tested gene by fold change and p-value; the changed-genes cutoffs don't apply.",
        ),
    }
}

/// What the method finds, said first.
pub fn method_explanation(method: QuickEnrichMethod) -> &'static str {
    if method.is_gsea() {
        "Gene sets whose genes gather at the top or the bottom when every tested gene is ranked from higher to lower."
    } else {
        "Gene sets shared by more of the changed genes than chance would give, for the genes higher and lower apart, with every tested gene as the background."
    }
}

pub fn sets_label(sets: QuickGeneSets) -> &'static str {
    match sets {
        QuickGeneSets::GoBp => "GO biological process",
        QuickGeneSets::GoCc => "GO cellular component",
        QuickGeneSets::GoMf => "GO molecular function",
        // Its licence is said in its note, not its name (Juanjose,
        // 2026-12-16, pathways-plan P1: a menu, not a row of buttons).
        QuickGeneSets::Kegg => "KEGG pathways",
        QuickGeneSets::Reactome => "Reactome",
        QuickGeneSets::WikiPathways => "WikiPathways",
        // g:Profiler's are TRANSFAC; PubOmixR's for the others MSigDB's GTRD.
        QuickGeneSets::Transfac => "Transcription factor targets",
        QuickGeneSets::Gmt => "My own GMT file…",
    }
}

/// The lines under the gene sets chosen: where they come from.
pub fn sets_notes(choices: &QuickEnrichChoices) -> Vec<String> {
    let mut notes = Vec::new();
    let g_profiler = choices.method == QuickEnrichMethod::GProfiler;
    match choices.sets {
        QuickGeneSets::Gmt => {
            if let Some(gmt) = &choices.gmt {
                notes.push(format!(
                    "Gene sets from {}.",
                    crate::panes::files::names::base_name(gmt)
                ));
            }
            if g_profiler {
                notes.push("g:Profiler gets the file too.".into());
            }
            return notes;
        }
        QuickGeneSets::Transfac => {
            notes.push("TRANSFAC with g:Profiler; GTRD from MSigDB with the others.".into())
        }
        QuickGeneSets::Kegg => notes.push("Free for academic use.".into()),
        _ => {}
    }
    // With g:Profiler, the method's own line says it needs internet.
    if !g_profiler {
        let offline = choices.method == QuickEnrichMethod::ClusterProfiler && choices.sets.is_go();
        notes.push(
            if offline {
                "Works offline."
            } else {
                "Downloaded once into results/genesets, then offline."
            }
            .into(),
        );
    }
    notes
}

/// The gene sets by name, as the menu and the help say them: the file's
/// name for one's own GMT file.
pub fn sets_name(choices: &QuickEnrichChoices) -> String {
    match (choices.sets, choices.gmt.as_deref()) {
        (QuickGeneSets::Gmt, Some(gmt)) => crate::panes::files::names::base_name(gmt).to_string(),
        (QuickGeneSets::Gmt, None) => "My own GMT file".into(),
        (sets, _) => sets_label(sets).into(),
    }
}

/// The cutoffs a run takes, after the term cutoff only what the method
/// takes (pathways-plan P3): "gene sets of 10 to 500 genes" but with
/// g:Profiler; whether similar GO terms are merged only for
/// clusterProfiler on GO.
fn cutoff_clauses(choices: &QuickEnrichChoices) -> Vec<String> {
    let mut clauses = vec![format!("adjusted p below {}", choices.term_padj)];
    if sizes_apply(choices) {
        clauses.push(format!(
            "gene sets of {} to {} genes",
            choices.min_size, choices.max_size
        ));
    }
    if simplify_applies(choices) {
        clauses.push(
            if choices.simplify {
                "similar GO terms merged"
            } else {
                "similar GO terms not merged"
            }
            .into(),
        );
    }
    clauses
}

/// The cutoffs' line on the page, before its Change…: "Terms: adjusted p
/// below 0.05, gene sets of 10 to 500 genes, similar GO terms not merged."
pub fn cutoffs_words(choices: &QuickEnrichChoices) -> String {
    format!("Terms: {}.", cutoff_clauses(choices).join(", "))
}

/// What a result was found with, over the results (pathways-plan, fault 1:
/// the choices shown could differ from the run's, and nothing said so).
pub fn found_with(settings: &QuickEnrichSettings) -> String {
    let choices = &settings.choices;
    let mut parts = vec![
        format!("Found with {}", method_label(choices.method)),
        sets_name(choices),
    ];
    if settings.regions.is_some() && choices.promoters_only {
        parts.push("only regions at promoters".into());
    }
    parts.push(format!("terms with {}", cutoff_clauses(choices).join(", ")));
    parts.join(" · ")
}

/// The one line while it runs (pathways-plan, as Find changed genes' F2).
pub fn running_words(choices: &QuickEnrichChoices, comparisons: usize) -> String {
    let compared = match comparisons {
        1 => "1 comparison".to_string(),
        n => format!("{n} comparisons"),
    };
    format!(
        "{} · {} · {compared} · terms with {}",
        method_label(choices.method),
        sets_name(choices),
        cutoff_clauses(choices).join(", ")
    )
}

/// Merging similar GO terms is clusterProfiler's, on GO.
pub fn simplify_applies(choices: &QuickEnrichChoices) -> bool {
    choices.method == QuickEnrichMethod::ClusterProfiler && choices.sets.is_go()
}

/// g:Profiler takes no gene set sizes: PubOmixR doesn't pass them.
pub fn sizes_apply(choices: &QuickEnrichChoices) -> bool {
    choices.method != QuickEnrichMethod::GProfiler
}

/// `kept` with the numbers as typed; an empty field is its default, as its
/// placeholder shows.
pub fn typed_choices(
    kept: &QuickEnrichChoices,
    term_padj: &str,
    min_size: &str,
    max_size: &str,
) -> Result<QuickEnrichChoices, &'static str> {
    let defaults = QuickEnrichChoices::default();
    let number = |text: &str, default: f64| match text.trim() {
        "" => Some(default),
        text => text.parse::<f64>().ok().filter(|v| v.is_finite()),
    };
    let whole = |text: &str, default: u32| match text.trim() {
        "" => Some(default),
        text => text.parse::<u32>().ok(),
    };
    let mut choices = kept.clone();
    choices.term_padj = number(term_padj, defaults.term_padj)
        .ok_or("Type the adjusted p for terms as a number, like 0.05.")?;
    if sizes_apply(kept) {
        let sizes = whole(min_size, defaults.min_size).zip(whole(max_size, defaults.max_size));
        (choices.min_size, choices.max_size) =
            sizes.ok_or("Type the gene set sizes as whole numbers, like 10 and 500.")?;
    }
    Ok(choices)
}

/// A short name for a result's gene sets, in its R names: `go_bp`.
fn sets_slug(choices: &QuickEnrichChoices) -> String {
    match choices.sets {
        QuickGeneSets::GoBp => "go_bp".into(),
        QuickGeneSets::GoCc => "go_cc".into(),
        QuickGeneSets::GoMf => "go_mf".into(),
        QuickGeneSets::Kegg => "kegg".into(),
        QuickGeneSets::Reactome => "reactome".into(),
        QuickGeneSets::WikiPathways => "wikipathways".into(),
        QuickGeneSets::Transfac => "tf_targets".into(),
        // The file's own name, made plain: `hallmark` for `hallmark.gmt`.
        QuickGeneSets::Gmt => choices
            .gmt
            .as_deref()
            .map(crate::panes::files::names::base_name)
            .and_then(|name| name.rsplit_once('.').map(|(stem, _)| stem))
            .map(|stem| {
                stem.chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                    .collect::<String>()
            })
            .filter(|stem| stem.chars().any(|c| c.is_ascii_alphanumeric()))
            .unwrap_or_else(|| "gmt".into()),
    }
}

/// What the tables of a result are named after its object.
const TABLE_ENDINGS: [&str; 3] = ["_up", "_down", "_gsea"];

/// A result's R names, new in the session: its object `de_go_bp`, and
/// `de_go_bp_up` and `de_go_bp_down` for over-representation or
/// `de_go_bp_gsea` for GSEA. An object is taken when any table named after
/// it is, so a new run never writes over an earlier one's files.
fn result_names(
    table: &str,
    choices: &QuickEnrichChoices,
    taken: &[String],
) -> (String, Vec<String>) {
    let mut taken = taken.to_vec();
    let stems: Vec<String> = taken
        .iter()
        .filter_map(|name| {
            TABLE_ENDINGS
                .iter()
                .find_map(|ending| name.strip_suffix(ending))
                .map(str::to_string)
        })
        .collect();
    taken.extend(stems);
    let object = variable_name(&format!("{table}_{}", sets_slug(choices)), None, &taken);
    let tables = if choices.method.is_gsea() {
        vec![format!("{object}_gsea")]
    } else {
        vec![format!("{object}_up"), format!("{object}_down")]
    };
    (object, tables)
}

/// The Find Enriched Pathways request for a results `table` with
/// `choices`, its names new among `taken`; or what it still needs, in
/// plain words. `loaded` is the table as loaded, whose p-value column GSEA
/// ranks by.
pub fn enrich_request(
    card: &QuickCard,
    table: &QuickCardTable,
    loaded: Option<&QuickTable>,
    choices: &QuickEnrichChoices,
    taken: &[String],
) -> Result<QuickRequest, &'static str> {
    let organism = usable(&card.organism)
        .filter(|o| o == "human" || o == "mouse")
        .ok_or("Pathways need human or mouse genes for now. Say which on the card.")?;
    let gene = usable(&table.gene).ok_or("Say which column has the gene IDs first.")?;
    let ids: GeneIds = usable(&table.gene_ids)
        .ok_or("Say whether the gene IDs are Ensembl, Entrez or gene symbols first.")?;
    let fc = usable(&table.fc).ok_or("Say which column has the fold change first.")?;
    let padj = usable(&table.padj).ok_or("Say which column has the adjusted p-value first.")?;
    let pvalue = loaded.and_then(|t| t.recognition.pvalue.clone());
    if choices.method.is_gsea() && pvalue.is_none() {
        return Err(if loaded.is_none() {
            "GSEA ranks genes by their p-values, found when the table loads. Wait for it to load."
        } else {
            "GSEA ranks genes by their p-values, and Sandhill found no p-value column in this table. Choose over-representation instead."
        });
    }
    validate_choices(choices)?;
    let (object, tables) = result_names(&table.name, choices, taken);
    let mut choices = choices.clone();
    choices.simplify &= simplify_applies(&choices);
    Ok(QuickRequest::Enrich {
        table: table.name.clone(),
        settings: Box::new(QuickEnrichSettings {
            gene,
            ids,
            organism,
            fc,
            padj,
            pvalue,
            cutoffs: card.cutoffs,
            choices,
            comparison: comparison(card, table).and_then(Known::usable).cloned(),
            object,
            tables,
            directory: "results".into(),
            regions: None,
        }),
    })
}

fn validate_choices(choices: &QuickEnrichChoices) -> Result<(), &'static str> {
    if choices.sets == QuickGeneSets::Gmt && choices.gmt.is_none() {
        return Err("Choose a GMT file of gene symbols first.");
    }
    if !(choices.term_padj > 0. && choices.term_padj <= 1.) {
        return Err("Choose an adjusted p for terms above 0 and at most 1, like 0.05.");
    }
    if choices.min_size == 0 || choices.min_size > choices.max_size {
        return Err(
            "Choose gene set sizes of at least 1, the smallest no larger than the largest.",
        );
    }
    Ok(())
}

/// A result's plots: the first is drawn after the run, the others are a
/// click away.
pub fn result_plots(method: QuickEnrichMethod) -> &'static [QuickPlot] {
    if method.is_gsea() {
        &[
            QuickPlot::GseaVolcano,
            QuickPlot::GseaRidge,
            QuickPlot::GseaBar,
        ]
    } else {
        &[QuickPlot::EnrichmentDot, QuickPlot::EnrichmentBar]
    }
}

/// A result's plot on its button.
pub fn plot_button(plot: QuickPlot) -> &'static str {
    match plot {
        QuickPlot::EnrichmentDot => "Dot Plot",
        QuickPlot::GseaVolcano => "Volcano Plot",
        QuickPlot::GseaRidge => "Ridge Plot",
        _ => "Bar Plot",
    }
}

/// Draws `plot` of a result, from its object (or `results/<object>.rds`
/// after a restart), titled by what it compares.
pub fn plot_request(plot: QuickPlot, settings: &QuickEnrichSettings) -> QuickRequest {
    QuickRequest::Plot {
        plot,
        table: settings.object.clone(),
        settings: Box::new(QuickSettings {
            comparison: settings.comparison.clone(),
            // Regions' panels say "More open in" (the figure's options).
            regions: settings.regions.is_some(),
            ..QuickSettings::default()
        }),
        output: None,
    }
}

/// Whether a result found terms or gene sets to plot.
pub fn found_any(result: &QuickResult) -> bool {
    ["up", "down"]
        .into_iter()
        .any(|side| result.facts[side].as_u64().is_some_and(|n| n > 0))
}

/// The results among `requests`: each Find Enriched Pathways run's table
/// and settings.
pub fn enrich_runs(
    requests: &[QuickRequest],
) -> impl Iterator<Item = (&String, &QuickEnrichSettings)> {
    requests.iter().filter_map(|request| match request {
        QuickRequest::Enrich { table, settings } => Some((table, &**settings)),
        _ => None,
    })
}

/// A result as Explore lists it: "GO biological process, GSEA".
pub fn run_label(settings: &QuickEnrichSettings) -> String {
    let choices = &settings.choices;
    let sets = match choices.sets {
        QuickGeneSets::Gmt => choices
            .gmt
            .as_deref()
            .map_or("my own gene sets", crate::panes::files::names::base_name),
        QuickGeneSets::Kegg => "KEGG pathways",
        sets => sets_label(sets),
    };
    let method = match choices.method {
        QuickEnrichMethod::ClusterProfiler => "clusterProfiler",
        QuickEnrichMethod::GProfiler => "g:Profiler",
        QuickEnrichMethod::Fgsea => "GSEA",
    };
    format!("{sets}, {method}")
}

use crate::workbench::Workbench;

impl Workbench {
    /// The choices on the card with the numbers as typed.
    pub fn quick_typed_enrichment(&self) -> Result<QuickEnrichChoices, &'static str> {
        let kept = self
            .with_quick_untracked(|q| q.card.enrichment.clone())
            .unwrap_or_default();
        typed_choices(
            &kept,
            &self.quick_input(|i| i.term_padj),
            &self.quick_input(|i| i.min_size),
            &self.quick_input(|i| i.max_size),
        )
    }

    /// The request for a results `table` with the choices as typed.
    pub fn quick_enrich_request(
        &self,
        table: &QuickCardTable,
        taken: &[String],
    ) -> Result<QuickRequest, &'static str> {
        let choices = self.quick_typed_enrichment()?;
        self.with_quick_untracked(|quick| {
            let loaded = quick.tables.iter().find(|t| t.name == table.name);
            enrich_request(&quick.card, table, loaded, &choices, taken)
        })
        .unwrap_or(Err("R isn't ready yet."))
    }

    /// The names a new result can't take: the session's tables and the
    /// results made before.
    pub fn quick_enrich_taken(&self) -> Vec<String> {
        self.with_quick_untracked(|quick| {
            let recorded = quick
                .analysis
                .iter()
                .flat_map(|a| a.steps.iter().flat_map(|s| enrich_runs(&s.requests)));
            let objects = enrich_runs(&quick.enriched)
                .chain(recorded)
                .map(|(_, settings)| settings.object.clone());
            quick
                .card
                .tables
                .iter()
                .map(|t| t.name.clone())
                .chain(quick.outputs.iter().map(|(name, _)| name.clone()))
                .chain(objects)
                .collect()
        })
        .unwrap_or_default()
    }

    /// Changes the choices on the card, and keeps them.
    pub fn quick_set_enrichment(&self, change: impl FnOnce(&mut QuickEnrichChoices)) {
        if !self.has_quick() {
            return;
        }
        self.update_quick(|quick| change(&mut quick.card.enrichment));
        self.quick_save_card();
    }

    /// The numbers as typed are kept on the card when they read as numbers.
    pub fn quick_keep_typed_enrichment(&self) {
        if let Ok(choices) = self.quick_typed_enrichment()
            && self
                .with_quick_untracked(|q| q.card.enrichment != choices)
                .unwrap_or(false)
        {
            self.quick_set_enrichment(|kept| *kept = choices);
        }
    }

    /// Fills the number fields with the card's choices.
    pub fn quick_show_enrichment_numbers(&self) {
        let Some(Some((inputs, kept))) =
            self.with_quick_untracked(|q| q.inputs.map(|i| (i, q.card.enrichment.clone())))
        else {
            return;
        };
        inputs.term_padj.set(kept.term_padj.to_string());
        inputs.min_size.set(kept.min_size.to_string());
        inputs.max_size.set(kept.max_size.to_string());
    }

    /// My own GMT file…: the gene sets of a file the user chooses; the
    /// daemon copies one from outside the folder into `data/` when it runs.
    pub fn quick_choose_gmt(&self) {
        self.quick_set_enrichment(|choices| choices.sets = QuickGeneSets::Gmt);
        let wb = self.clone();
        self.task(async move {
            let dialog = nsh_core::file_dialog::OpenDialog::files().button_label("Choose");
            let Ok(Some(paths)) = crate::checks::pick_paths(dialog).await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let gmt = path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("gmt"));
            if !gmt {
                return wb.quick_fail("Choose a GMT file of gene symbols: its name ends in .gmt.");
            }
            let gmt = path.to_string_lossy().into_owned();
            wb.update_quick(|quick| quick.error = None);
            wb.quick_set_enrichment(|choices| choices.gmt = Some(gmt));
        });
    }

    /// After a run, the GMT file is the folder's copy, which later runs and
    /// the record use.
    pub fn quick_keep_gmt(&self, result: &QuickResult) {
        if let Some(gmt) = result.facts["gmt"].as_str() {
            let gmt = gmt.to_string();
            self.update_quick(|quick| quick.card.enrichment.gmt = Some(gmt));
        }
    }

    /// Explore's Find Enriched Pathways, from the results table shown; the
    /// card stays on it, with the result's plots.
    pub fn quick_enrich(&self) {
        let Some(table) = self.quick_table() else {
            return;
        };
        let request = match self.quick_enrich_request(&table, &self.quick_enrich_taken()) {
            Ok(request) => request,
            Err(message) => return self.quick_fail(message),
        };
        self.quick_run(
            "Finding enriched pathways…",
            vec![request],
            |wb, requests, mut results| {
                let result = results.pop().unwrap_or_default();
                wb.quick_keep_gmt(&result);
                let has_terms = found_any(&result);
                let made = wb.quick_add_tables(result.tables);
                let settings = enrich_runs(&requests).next().map(|(_, s)| s.clone());
                let sentence = result.sentence;
                wb.update_quick(|quick| {
                    quick.sentence = sentence;
                    quick.enriched.extend(requests);
                });
                if let Some(first) = made.first() {
                    wb.quick_view_output(first.clone());
                }
                if let Some(settings) = settings.filter(|_| has_terms) {
                    let plot = result_plots(settings.choices.method)[0];
                    wb.quick_draw_enrichment(plot, &settings);
                }
            },
        );
    }

    /// Draws one plot of a result, keeping what was said before (these
    /// plots say nothing of their own).
    pub fn quick_draw_enrichment(&self, plot: QuickPlot, settings: &QuickEnrichSettings) {
        let said = self.with_quick_untracked(|q| q.sentence.clone()).flatten();
        self.quick_run(
            &format!("Making the {}…", plot_label(plot).to_lowercase()),
            vec![plot_request(plot, settings)],
            move |wb, _, results| {
                let sentence = results.last().and_then(|r| r.sentence.clone()).or(said);
                wb.update_quick(|quick| quick.sentence = sentence);
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{
        cutoffs_words, enrich_request, found_with, running_words, sets_name, sets_notes,
        typed_choices,
    };
    use sandhill_proto::{
        GeneIds, Known, QuickCard, QuickCardTable, QuickComparison, QuickDifferentialInfo,
        QuickEnrichChoices, QuickEnrichMethod, QuickEnrichSettings, QuickGeneSets,
        QuickRecognition, QuickRequest, QuickTable, QuickTableKind,
    };

    fn results(name: &str) -> QuickCardTable {
        QuickCardTable {
            name: name.into(),
            file: format!("results/{name}.csv"),
            sheet: None,
            kind: Known::found(QuickTableKind::Results),
            measure: None,
            gene: Some(Known::found("gene".into())),
            gene_ids: Some(Known::found(GeneIds::Ensembl)),
            fc: Some(Known::found("log2FoldChange".into())),
            padj: Some(Known::found("padj".into())),
            mean: None,
            mean_log: false,
            samples: None,
            values: None,
            term: None,
            count: None,
            ratio: None,
            labels: None,
            differential: Some(QuickDifferentialInfo {
                comparison: Some(Known::found(QuickComparison {
                    higher: "GBM".into(),
                    lower: "control".into(),
                })),
                ..QuickDifferentialInfo::default()
            }),
            dates: 0,
            question: None,
        }
    }

    fn loaded(name: &str, pvalue: Option<&str>) -> QuickTable {
        QuickTable {
            name: name.into(),
            file: format!("results/{name}.csv"),
            sheet: None,
            rows: 100,
            columns: Vec::new(),
            recognition: QuickRecognition {
                kind: QuickTableKind::Results,
                tool: Some("DESeq2".into()),
                gene: Some("gene".into()),
                gene_ids: Some(GeneIds::Ensembl),
                organism: Some("human".into()),
                fc: Some("log2FoldChange".into()),
                padj: Some("padj".into()),
                pvalue: pvalue.map(str::to_string),
                mean: None,
                mean_log: false,
                samples: Vec::new(),
                values: None,
                groups: Vec::new(),
                sample_column: None,
                term: None,
                count: None,
                ratio: None,
                dates: 0,
                question: None,
            },
        }
    }

    fn card() -> QuickCard {
        QuickCard {
            organism: Some(Known::told("human".into())),
            ..QuickCard::default()
        }
    }

    fn with(method: QuickEnrichMethod) -> QuickEnrichChoices {
        QuickEnrichChoices {
            method,
            ..QuickEnrichChoices::default()
        }
    }

    /// The object and tables of a request.
    fn names(request: &QuickRequest) -> (String, Vec<String>) {
        match request {
            QuickRequest::Enrich { settings, .. } => {
                (settings.object.clone(), settings.tables.clone())
            }
            _ => unreachable!("an enrichment"),
        }
    }

    #[test]
    fn over_representation_makes_two_tables_and_gsea_one() {
        let table = results("de");
        let shown = loaded("de", Some("pvalue"));
        let request =
            |method| enrich_request(&card(), &table, Some(&shown), &with(method), &[]).unwrap();
        assert_eq!(
            names(&request(QuickEnrichMethod::ClusterProfiler)),
            (
                "de_go_bp".into(),
                vec!["de_go_bp_up".into(), "de_go_bp_down".into()]
            )
        );
        assert_eq!(names(&request(QuickEnrichMethod::GProfiler)).1.len(), 2);
        assert_eq!(
            names(&request(QuickEnrichMethod::Fgsea)),
            ("de_go_bp".into(), vec!["de_go_bp_gsea".into()])
        );
        let QuickRequest::Enrich { settings, .. } = request(QuickEnrichMethod::Fgsea) else {
            unreachable!("an enrichment");
        };
        assert_eq!(settings.pvalue.as_deref(), Some("pvalue"));
        assert_eq!(
            settings.comparison.map(|c| c.higher).as_deref(),
            Some("GBM")
        );
    }

    #[test]
    fn gsea_without_p_values_and_a_gmt_choice_without_a_file_are_refused() {
        let table = results("de");
        let gsea = with(QuickEnrichMethod::Fgsea);
        for loaded in [None, Some(loaded("de", None))] {
            let refused = enrich_request(&card(), &table, loaded.as_ref(), &gsea, &[]);
            assert!(refused.unwrap_err().contains("p-value"));
        }
        let shown = loaded("de", Some("pvalue"));
        let mut own = with(QuickEnrichMethod::ClusterProfiler);
        own.sets = QuickGeneSets::Gmt;
        let refused = enrich_request(&card(), &table, Some(&shown), &own, &[]);
        assert!(refused.unwrap_err().contains("GMT file"));
        own.gmt = Some("/Users/me/Downloads/Hallmark sets.gmt".into());
        let request = enrich_request(&card(), &table, Some(&shown), &own, &[]).unwrap();
        assert_eq!(names(&request).0, "de_Hallmark_sets");
    }

    #[test]
    fn names_are_new_even_when_an_earlier_result_used_the_other_method() {
        let table = results("de");
        let shown = loaded("de", Some("pvalue"));
        let ora = with(QuickEnrichMethod::ClusterProfiler);
        // An earlier GSEA left de_go_bp_gsea; its object de_go_bp is taken.
        let taken = vec!["de".to_string(), "de_go_bp_gsea".to_string()];
        let first = enrich_request(&card(), &table, Some(&shown), &ora, &taken).unwrap();
        let (object, tables) = names(&first);
        assert_eq!(object, "de_go_bp_2");
        assert_eq!(tables, ["de_go_bp_2_up", "de_go_bp_2_down"]);
        let mut taken = taken;
        taken.extend(tables);
        let second = enrich_request(&card(), &table, Some(&shown), &ora, &taken).unwrap();
        let (again, tables) = names(&second);
        assert_eq!(again, "de_go_bp_3");
        assert!(tables.iter().chain([&again]).all(|n| !taken.contains(n)));
    }

    #[test]
    fn the_cutoffs_and_the_runs_lines_say_only_what_the_method_takes() {
        let mut choices = QuickEnrichChoices::default();
        assert_eq!(
            cutoffs_words(&choices),
            "Terms: adjusted p below 0.05, gene sets of 10 to 500 genes, similar GO terms not merged."
        );
        assert_eq!(
            running_words(&choices, 3),
            "Over-representation (clusterProfiler) · GO biological process · 3 comparisons · terms with adjusted p below 0.05, gene sets of 10 to 500 genes, similar GO terms not merged"
        );
        choices.method = QuickEnrichMethod::GProfiler;
        assert_eq!(cutoffs_words(&choices), "Terms: adjusted p below 0.05.");
        choices.method = QuickEnrichMethod::Fgsea;
        choices.sets = QuickGeneSets::Kegg;
        assert_eq!(
            cutoffs_words(&choices),
            "Terms: adjusted p below 0.05, gene sets of 10 to 500 genes."
        );
        assert_eq!(sets_name(&choices), "KEGG pathways");
        assert_eq!(sets_notes(&choices)[0], "Free for academic use.");
        choices.sets = QuickGeneSets::Gmt;
        assert_eq!(sets_name(&choices), "My own GMT file");
        choices.gmt = Some("data/hallmark.gmt".into());
        assert_eq!(sets_name(&choices), "hallmark.gmt");
    }

    #[test]
    fn a_result_says_what_it_was_found_with() {
        let mut settings: QuickEnrichSettings = serde_json::from_value(serde_json::json!({
            "gene": "GeneID", "ids": "entrez", "organism": "human", "fc": "log2FoldChange",
            "padj": "padj", "pvalue": "pvalue", "cutoffs": {"padj": 0.05, "lfc": 1.0},
            "choices": {"method": "cluster_profiler", "sets": "go_bp", "term_padj": 0.05,
                        "min_size": 10, "max_size": 500, "simplify": true},
            "comparison": {"higher": "N052611", "lower": "N61311"},
            "object": "x_go_bp", "tables": ["x_go_bp_up", "x_go_bp_down"], "directory": "results"
        }))
        .unwrap();
        assert_eq!(
            found_with(&settings),
            "Found with Over-representation (clusterProfiler) · GO biological process · terms with adjusted p below 0.05, gene sets of 10 to 500 genes, similar GO terms merged"
        );
        settings.choices.method = QuickEnrichMethod::GProfiler;
        settings.choices.sets = QuickGeneSets::Reactome;
        assert_eq!(
            found_with(&settings),
            "Found with Over-representation (g:Profiler) · Reactome · terms with adjusted p below 0.05"
        );
    }

    #[test]
    fn an_empty_number_is_its_default_and_a_word_is_refused() {
        let kept = QuickEnrichChoices {
            term_padj: 0.01,
            ..QuickEnrichChoices::default()
        };
        let typed = typed_choices(&kept, "", " 15 ", "300").unwrap();
        assert_eq!(
            (typed.term_padj, typed.min_size, typed.max_size),
            (0.05, 15, 300)
        );
        assert!(typed_choices(&kept, "small", "10", "500").is_err());
        assert!(typed_choices(&kept, "0.05", "10.5", "500").is_err());
        // Sizes are refused before they reach R.
        let table = results("de");
        let shown = loaded("de", Some("pvalue"));
        let sizes = typed_choices(&kept, "0.05", "600", "500").unwrap();
        assert!(enrich_request(&card(), &table, Some(&shown), &sizes, &[]).is_err());
    }
}
