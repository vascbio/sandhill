//! Experiment design (Juanjose, 2026-12-07,
//! `docs/design/experiment-design-plan.md`): the suggestions worked out
//! from the answers by the rules in `assets/quick/design-rules.json`,
//! Work It Out's sample-size arithmetic, and Make the Sheet's files in
//! `design/`. No R, Python, server or AI helper runs.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::sync::LazyLock;

use anyhow::{Context, Result, bail};
use sandhill_proto::{
    DESIGN_FOLDER, DESIGN_SAMPLES, DESIGN_SHEET_TEXT, DESIGN_SUMMARY, DesignAdvice, DesignAnswers,
    DesignCollected, DesignSamples, DesignSheet, DesignSource, DesignSuggestion, DesignVariation,
    GuidedStatus, GuidedStepId, WorkItOutRow, design_batches, design_sample_names,
    design_work_it_out_line,
};
use serde::Deserialize;

use crate::files::write_atomic;

use super::guided::{read, record_lock, save_record};

/// The rules, read once.
static RULES: LazyLock<Rules> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../assets/quick/design-rules.json"))
        .expect("design-rules.json is valid")
});

/// The sheet's PDF needs Quarto 1.4 or later, which includes Typst.
pub const QUARTO_TYPST: (u32, u32) = (1, 4);
/// The `.qmd` the PDF is made from; removed once it is made.
const SHEET_QMD: &str = "design/sequencing-request.qmd";

#[derive(Debug, Deserialize)]
pub(crate) struct Rules {
    pub version: u32,
    pub checked: String,
    pub sources: Vec<Source>,
    pub settings: Vec<Setting>,
    pub rules: Vec<Rule>,
}

/// A source with the sentence it was checked against: the citation, the
/// quote and the date are for review and the tests; the page shows the
/// short name and opens the address.
#[derive(Debug, Deserialize)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) struct Source {
    pub id: String,
    pub short: String,
    pub citation: String,
    pub url: String,
    pub quote: String,
    pub checked: String,
}

#[derive(Debug, Deserialize)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) struct Setting {
    pub id: String,
    pub label: String,
    /// `suggest`, `prepare` or `note`.
    pub group: String,
    /// Shown for every complete set of answers.
    #[serde(default)]
    pub always: bool,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Rule {
    pub id: String,
    pub setting: String,
    /// Alternatives: one matches when each of its answers is listed.
    pub when: Vec<BTreeMap<String, Vec<String>>>,
    #[serde(default = "yes")]
    pub show: bool,
    #[serde(default)]
    pub suggest: String,
    #[serde(default)]
    pub why: String,
    /// In the summary line and the rail.
    #[serde(default)]
    pub short: String,
    #[serde(default)]
    pub rail: String,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub rule_of_thumb: bool,
    pub checked: String,
    /// A reads rule's lower bound, for Read quality's note.
    #[serde(default)]
    pub reads_from: Option<u64>,
}

fn yes() -> bool {
    true
}

impl Rule {
    fn matches(&self, facts: &BTreeMap<&'static str, String>) -> bool {
        self.when.iter().any(|alternative| {
            alternative.iter().all(|(key, allowed)| {
                facts
                    .get(key.as_str())
                    .is_some_and(|value| allowed.iter().any(|a| a == value))
            })
        })
    }
}

pub(crate) fn rules() -> &'static Rules {
    &RULES
}

fn wire<T: serde::Serialize>(value: T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// The answers as the rules name them. An answer that doesn't apply (how
/// whole blood is kept, say) is left out, so a rule asking for it fails.
pub(crate) fn facts(answers: &DesignAnswers) -> BTreeMap<&'static str, String> {
    let mut facts = BTreeMap::new();
    let mut put = |key: &'static str, value: String| {
        facts.insert(key, value);
    };
    let blood = answers.samples == Some(DesignSamples::WholeBlood);
    if let Some(samples) = answers.samples {
        put("samples", wire(samples));
    }
    if !blood && let Some(kept) = answers.kept {
        put("kept", wire(kept));
    }
    if answers.samples == Some(DesignSamples::Tissue) {
        put(
            "rich-in-blood",
            if answers.rich_in_blood { "yes" } else { "no" }.into(),
        );
    }
    if blood && let Some(tubes) = answers.collected_in {
        put("collected-in", wire(tubes));
    }
    if let Some(organism) = answers.organism {
        put("organism", wire(organism));
    }
    if let Some(find) = answers.find {
        put("find", wire(find));
    }
    if let Some(rna) = answers.rna {
        put("rna", wire(rna));
    }
    if let Some(amount) = answers.amount {
        put("amount", wire(amount));
    }
    if let Some(quality) = answers.quality {
        put("quality", wire(quality));
    }
    put("paired", if answers.paired { "yes" } else { "no" }.into());
    if let Some(collected) = answers.collected {
        put("collected", wire(collected));
    }
    put(
        "group-size",
        match answers.smallest_group() {
            0..=2 => "under-3",
            3..=5 => "3-to-5",
            6..=11 => "6-to-11",
            _ => "12-or-more",
        }
        .into(),
    );
    facts
}

/// For every setting, the first rule that matches, in the settings' order.
pub(crate) fn picked(answers: &DesignAnswers) -> Vec<(&'static Setting, Option<&'static Rule>)> {
    let facts = facts(answers);
    rules()
        .settings
        .iter()
        .map(|setting| {
            let rule = rules()
                .rules
                .iter()
                .find(|rule| rule.setting == setting.id && rule.matches(&facts));
            (setting, rule)
        })
        .collect()
}

fn fill(text: &str, answers: &DesignAnswers) -> String {
    text.replace("{planned}", &answers.smallest_group().to_string())
        .replace("{total}", &answers.total_samples().to_string())
}

fn source(id: &str) -> Option<DesignSource> {
    rules()
        .sources
        .iter()
        .find(|source| source.id == id)
        .map(|source| DesignSource {
            id: source.id.clone(),
            short: source.short.clone(),
            url: source.url.clone(),
        })
}

/// Work It Out's sources: Hart et al.'s formula, edgeR's typical variation.
pub fn work_it_out_sources() -> Vec<DesignSource> {
    ["S8", "S9"].into_iter().filter_map(source).collect()
}

/// What the page shows for `answers`.
pub fn advise(answers: &DesignAnswers) -> DesignAdvice {
    let rules = rules();
    let mut advice = DesignAdvice {
        complete: answers.complete(),
        summary: String::new(),
        rail: String::new(),
        suggestions: Vec::new(),
        work_it_out: work_it_out_table(),
        work_it_out_sources: work_it_out_sources(),
        rules_version: rules.version,
        rules_checked: rules.checked.clone(),
    };
    if !advice.complete {
        return advice;
    }
    let picked = picked(answers);
    let short = |setting: &str, field: fn(&Rule) -> &str| {
        picked
            .iter()
            .find(|(s, _)| s.id == setting)
            .and_then(|(_, rule)| *rule)
            .filter(|rule| rule.show)
            .map(|rule| fill(field(rule), answers))
            .filter(|text| !text.is_empty())
    };
    let mut samples = short("samples", |r| &r.short).unwrap_or_default();
    if let Some(pairs) = short("pairs", |r| &r.short) {
        samples = format!("{samples}, {pairs}");
    }
    advice.summary = [
        short("library", |r| &r.short),
        short("reads", |r| &r.short),
        short("layout", |r| &r.short),
        Some(samples),
    ]
    .into_iter()
    .flatten()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(" · ");
    advice.rail = [
        short("library", |r| &r.rail),
        short("layout", |r| &r.rail),
        short("reads", |r| &r.rail),
        short("samples", |r| &r.rail),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    advice.suggestions = picked
        .into_iter()
        .filter_map(|(setting, rule)| {
            let rule = rule.filter(|rule| rule.show)?;
            Some(DesignSuggestion {
                rule: rule.id.clone(),
                setting: setting.id.clone(),
                label: setting.label.clone(),
                group: setting.group.clone(),
                suggest: fill(&rule.suggest, answers),
                why: fill(&rule.why, answers),
                sources: rule.sources.iter().filter_map(|id| source(id)).collect(),
                rule_of_thumb: rule.rule_of_thumb,
                checked: rule.checked.clone(),
                min_reads: rule.reads_from,
            })
        })
        .collect();
    advice
}

// ---- Work It Out -----------------------------------------------------------

/// Two-sided α = 0.01 (Hart et al.'s Figure 3; RNASeqPower's "α = .01 for
/// any given site").
pub const Z_ALPHA: f64 = 2.576;
/// 80% power, "8 times in 10".
pub const Z_POWER: f64 = 0.842;
/// Reads on the gene: Hart et al.'s worked example and RNASeqPower's.
pub const DEPTH: f64 = 20.0;
/// How much samples vary (the biological coefficient of variation), from
/// edgeR's guide: people or outbred animals, and inbred ones.
pub const CV_PEOPLE: f64 = 0.4;
pub const CV_INBRED: f64 = 0.1;
pub const FOLDS: [f64; 3] = [1.5, 2.0, 3.0];

/// Hart et al.'s equation 1: n per group = 2 (z₁₋α/₂ + z_β)² (1/μ + σ²) /
/// (ln Δ)², unrounded. The paper prints the denominator as "log_e Δ²";
/// only (ln Δ)² gives its worked example's 18.
pub fn per_group(z_alpha: f64, z_power: f64, depth: f64, cv: f64, fold: f64) -> f64 {
    2.0 * (z_alpha + z_power).powi(2) * (1.0 / depth + cv * cv) / fold.ln().powi(2)
}

/// Rounded up, and never below the rule's floor of 3.
pub fn samples_per_group(fold: f64, variation: DesignVariation) -> u32 {
    let cv = match variation {
        DesignVariation::Inbred => CV_INBRED,
        DesignVariation::People | DesignVariation::NotSure => CV_PEOPLE,
    };
    // The arithmetic's rounding must not lift an exact whole number.
    let n = (per_group(Z_ALPHA, Z_POWER, DEPTH, cv, fold) - 1e-9).ceil();
    (n.max(0.0) as u32).max(3)
}

fn work_it_out_table() -> Vec<WorkItOutRow> {
    FOLDS
        .iter()
        .map(|&fold| WorkItOutRow {
            fold,
            people: samples_per_group(fold, DesignVariation::People),
            inbred: samples_per_group(fold, DesignVariation::Inbred),
        })
        .collect()
}

// ---- The record --------------------------------------------------------------

/// Saves the answers and the suggestions they get. A change after the
/// sheet was made leaves the step to be made again; nothing else changes.
pub fn save(project: &Path, answers: DesignAnswers) -> Result<DesignAdvice> {
    let _lock = record_lock(project)?;
    let mut analysis = read(project)?;
    let advice = advise(&answers);
    let design = analysis
        .design
        .as_mut()
        .context("This analysis has no Experiment design step.")?;
    let same = |a: &DesignAnswers, b: &DesignAnswers| {
        DesignAnswers {
            work_it_out: None,
            ..a.clone()
        } == DesignAnswers {
            work_it_out: None,
            ..b.clone()
        }
    };
    let changed = !design.answers.as_ref().is_some_and(|a| same(a, &answers));
    design.answers = Some(answers);
    design.suggestions = advice.suggestions.clone();
    design.rules_version = advice.rules_version;
    design.rules_checked = advice.rules_checked.clone();
    if changed
        && let Some(step) = analysis
            .steps
            .iter_mut()
            .find(|step| step.id == GuidedStepId::Design)
        && step.status != GuidedStatus::NotRun
    {
        // The sheet no longer says what the answers do.
        step.status = GuidedStatus::NotRun;
    }
    save_record(project, &analysis)?;
    Ok(advice)
}

/// Writes the sheet's text, the samples list and the summary, and the
/// `.qmd` the PDF is made from. Returns the files written and the `.qmd`.
pub fn write_sheet(project: &Path, date: &str) -> Result<(Vec<String>, String)> {
    let _lock = record_lock(project)?;
    let analysis = read(project)?;
    let design = analysis
        .design
        .as_ref()
        .context("This analysis has no Experiment design step.")?;
    let answers = design
        .answers
        .as_ref()
        .context("Fill in Experiment design first.")?;
    if !answers.complete() {
        bail!("Answer every question first: the sheet needs them all.");
    }
    let advice = advise(answers);
    let folder = project.join(DESIGN_FOLDER);
    std::fs::create_dir_all(&folder)?;
    anyhow::ensure!(
        folder.symlink_metadata()?.is_dir(),
        "design/ isn't a folder in the analysis."
    );
    let sheet = Sheet::new(&analysis.name, answers, &advice, date);
    let files = [
        (DESIGN_SHEET_TEXT, sheet.text()),
        (DESIGN_SAMPLES, sheet.samples_csv()),
        (DESIGN_SUMMARY, sheet.summary_md()),
    ];
    for (file, text) in &files {
        write_atomic(&project.join(file), text.as_bytes())
            .with_context(|| format!("cannot write {file}"))?;
    }
    write_atomic(&project.join(SHEET_QMD), sheet.qmd().as_bytes())
        .with_context(|| format!("cannot write {SHEET_QMD}"))?;
    Ok((
        files.iter().map(|(file, _)| (*file).to_owned()).collect(),
        SHEET_QMD.to_owned(),
    ))
}

/// Records what Make the Sheet made, and marks the step done with its
/// sentence and its methods paragraph.
pub fn finish_sheet(project: &Path, sheet: &DesignSheet) -> Result<()> {
    let _ = std::fs::remove_file(project.join(SHEET_QMD));
    let _lock = record_lock(project)?;
    let mut analysis = read(project)?;
    let design = analysis
        .design
        .as_mut()
        .context("This analysis has no Experiment design step.")?;
    let answers = design
        .answers
        .clone()
        .context("Fill in Experiment design first.")?;
    let advice = advise(&answers);
    design.suggestions = advice.suggestions.clone();
    design.rules_version = advice.rules_version;
    design.rules_checked = advice.rules_checked.clone();
    design.sheet = Some(sheet.clone());
    let mut methods = methods_paragraph(&answers, &advice, design.start);
    // The reads are there (a plan whose reads came, or an analysis made
    // from them and filled in later): how they differ, again.
    let samples = analysis
        .reads
        .as_ref()
        .map(|reads| reads.selection.samples.clone());
    if let Some(samples) = &samples {
        design.compared = compare_reads(&answers, samples);
        if let Some(sentence) = as_sequenced(&design.compared) {
            methods.push(' ');
            methods.push_str(&sentence);
        }
    }
    let compared = design.compared.clone();
    if let Some(step) = analysis
        .steps
        .iter_mut()
        .find(|step| step.id == GuidedStepId::Design)
    {
        step.status = GuidedStatus::Done;
        // The report's sentence; the rail's short form is in the facts.
        step.sentence = Some(advice.summary.clone());
        step.facts = serde_json::json!({ "rail": advice.rail });
        step.methods = Some(methods);
        step.outputs = sheet.files.clone();
        step.outputs.extend(sheet.pdf.clone());
    }
    save_record(project, &analysis)?;
    match samples {
        Some(samples) => write_as_sequenced(project, &samples, &compared),
        None => Ok(()),
    }
}

/// Quarto's version from `quarto --version`: "1.6.40" → (1, 6).
pub fn quarto_version(said: &str) -> Option<(u32, u32)> {
    let line = said.lines().next()?.trim();
    let mut parts = line.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    Some((major, minor))
}

/// Why there is no PDF.
pub fn no_pdf(found: Option<(u32, u32)>) -> String {
    match found {
        None => "No PDF: Quarto isn't installed, and the PDF needs Quarto 1.4 or later. The plain text has everything; install Quarto from https://quarto.org/docs/get-started/ and make the sheet again for the PDF.".into(),
        Some((major, minor)) => format!(
            "No PDF: this Quarto is {major}.{minor}, and the PDF needs Quarto 1.4 or later. The plain text has everything; update Quarto and make the sheet again for the PDF."
        ),
    }
}

/// The report's paragraph: what was planned and suggested. Only a plan
/// made before any data says it was planned before sequencing.
pub fn methods_paragraph(
    answers: &DesignAnswers,
    advice: &DesignAdvice,
    start: sandhill_proto::DesignStart,
) -> String {
    let date = super::report_bulk::long_date(&advice.rules_checked);
    let pick = |setting: &str| {
        advice
            .suggestions
            .iter()
            .find(|s| s.setting == setting)
            .map(|s| lower_first(&s.suggest))
            .unwrap_or_default()
    };
    let when = match start {
        sandhill_proto::DesignStart::Planned => {
            "The experiment was planned in Sandhill before sequencing"
        }
        sandhill_proto::DesignStart::FromData => {
            "The experiment's design was recorded in Sandhill after sequencing"
        }
    };
    format!(
        "{when}, with suggestions checked against published sources on {date}: {}; the suggested library was {}; {}; {}.",
        samples_words(answers),
        pick("library"),
        pick("layout"),
        pick("reads"),
    )
}

fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        // "RNA", "UMIs", "DV200": keep a capital that starts a word in capitals.
        Some(_) if chars.next().is_some_and(char::is_uppercase) => text.to_owned(),
        Some(first) => first
            .to_lowercase()
            .chain(text[first.len_utf8()..].chars())
            .collect(),
        None => String::new(),
    }
}

/// "frozen tissue from 6 people, normal and tumour from each, in batches".
fn samples_words(answers: &DesignAnswers) -> String {
    let kind = match answers.samples {
        Some(DesignSamples::WholeBlood) => "whole blood".to_owned(),
        Some(samples) => {
            let kept = answers
                .kept
                .map(|kept| match kept {
                    sandhill_proto::DesignKept::Ffpe => "FFPE".to_owned(),
                    kept => kept.label().to_lowercase(),
                })
                .unwrap_or_default();
            format!("{kept} {}", samples.label().to_lowercase())
                .trim()
                .to_owned()
        }
        None => "samples".into(),
    };
    let groups: Vec<String> = answers
        .groups
        .iter()
        .map(|g| format!("{} {}", g.name.trim(), g.samples))
        .collect();
    let mut out = format!(
        "{kind}, {} samples in {} groups ({})",
        answers.total_samples(),
        answers.groups.len(),
        groups.join(", ")
    );
    if answers.paired {
        out.push_str(", paired");
    }
    match answers.batch_count() {
        Some(n) => {
            write!(out, ", collected in {n} batches").expect("writing to a string cannot fail")
        }
        None if answers.collected == Some(DesignCollected::InBatches) => {
            out.push_str(", collected in batches");
        }
        None => {}
    }
    out
}

// ---- The sheet -----------------------------------------------------------------

/// One planned sample's row.
struct Row {
    sample: String,
    group: String,
    person: Option<String>,
    /// From 1, when the number of batches is set (question 860).
    batch: Option<u32>,
}

struct Sheet<'a> {
    name: &'a str,
    answers: &'a DesignAnswers,
    advice: &'a DesignAdvice,
    date: String,
    rows: Vec<Row>,
}

impl<'a> Sheet<'a> {
    fn new(
        name: &'a str,
        answers: &'a DesignAnswers,
        advice: &'a DesignAdvice,
        date: &str,
    ) -> Self {
        let names = design_sample_names(&answers.groups, answers.paired);
        let batches = answers
            .batch_count()
            .map(|n| design_batches(&answers.groups, answers.paired, n));
        let rows = answers
            .groups
            .iter()
            .zip(names)
            .enumerate()
            .flat_map(|(group_ix, (group, samples))| {
                let batches = batches.as_ref().map(|b| &b[group_ix]);
                samples
                    .into_iter()
                    .enumerate()
                    .map(move |(ix, sample)| Row {
                        sample,
                        group: group.name.trim().to_owned(),
                        person: answers.paired.then(|| format!("P{}", ix + 1)),
                        batch: batches.and_then(|b| b.get(ix).copied()),
                    })
            })
            .collect();
        Self {
            name,
            answers,
            advice,
            date: super::report_bulk::long_date(date),
            rows,
        }
    }

    fn suggestion(&self, setting: &str) -> Option<&DesignSuggestion> {
        self.advice
            .suggestions
            .iter()
            .find(|s| s.setting == setting)
    }

    fn batches(&self) -> bool {
        self.answers.collected == Some(DesignCollected::InBatches)
    }

    /// (label, value) lines of the sheet, in order.
    fn lines(&self) -> Vec<(&'static str, String)> {
        let a = self.answers;
        let mut number = format!("{} (", a.total_samples());
        let groups: Vec<String> = a
            .groups
            .iter()
            .map(|g| format!("{} {}", g.name.trim(), g.samples))
            .collect();
        number.push_str(&groups.join(", "));
        number.push(')');
        if a.paired {
            let people = a.groups.iter().map(|g| g.samples).max().unwrap_or(0);
            let who = if a.organism == Some(sandhill_proto::DesignOrganism::Human) {
                "people"
            } else {
                "animals"
            };
            write!(
                number,
                "; paired: one of each group from each of {people} {who}"
            )
            .expect("writing to a string cannot fail");
        }
        if let Some(n) = a.batch_count() {
            write!(number, "; collected in {n} batches, as in the table below")
                .expect("writing to a string cannot fail");
        }
        let kind = {
            let what = match a.samples {
                Some(DesignSamples::WholeBlood) => format!(
                    "Whole blood{}",
                    a.collected_in
                        .map(|tubes| format!(", {}", tubes.label().to_lowercase()))
                        .unwrap_or_default()
                ),
                Some(samples) => format!(
                    "{} {}",
                    a.kept
                        .map(|k| match k {
                            sandhill_proto::DesignKept::Ffpe => "FFPE",
                            sandhill_proto::DesignKept::Fresh => "Fresh",
                            sandhill_proto::DesignKept::Frozen => "Frozen",
                        })
                        .unwrap_or(""),
                    samples.label().to_lowercase()
                )
                .trim()
                .to_owned(),
                None => String::new(),
            };
            let rna = match a.rna {
                Some(sandhill_proto::DesignRna::Small) => "total RNA with small RNA kept",
                _ => "total RNA",
            };
            let amount = a
                .amount
                .map(|x| match x {
                    sandhill_proto::DesignAmount::NotMeasured => {
                        "amount not measured yet".to_owned()
                    }
                    x => format!("{} each", x.label().to_lowercase()),
                })
                .unwrap_or_default();
            let quality = a
                .quality
                .map(|q| match q {
                    sandhill_proto::DesignQuality::NotMeasured if a.asks_dv200() => {
                        "DV200 not measured yet".to_owned()
                    }
                    sandhill_proto::DesignQuality::NotMeasured => "RIN not measured yet".to_owned(),
                    sandhill_proto::DesignQuality::RinUnder5 => "RIN under 5".to_owned(),
                    sandhill_proto::DesignQuality::Dv200From30To55 => "DV200 30 to 55%".to_owned(),
                    sandhill_proto::DesignQuality::Dv200Under30 => "DV200 under 30%".to_owned(),
                    q => q.label().to_owned(),
                })
                .unwrap_or_default();
            format!("{what}; {rna}, {amount}, {quality}")
        };
        let mut library = self
            .suggestion("library")
            .map(|s| s.suggest.clone())
            .unwrap_or_default();
        if let Some(extraction) = self.suggestion("extraction") {
            write!(
                library,
                ". Extraction: {}",
                lower_first(&extraction.suggest)
            )
            .expect("writing to a string cannot fail");
        }
        let extras = self
            .suggestion("umis")
            .map(|s| s.suggest.clone())
            .unwrap_or_default();
        let mut depth = self
            .suggestion("reads")
            .map(|s| s.suggest.clone())
            .unwrap_or_default();
        for more in ["reads-degraded", "reads-blood"] {
            if let Some(more) = self.suggestion(more) {
                write!(depth, "; {}", lower_first(&more.suggest))
                    .expect("writing to a string cannot fail");
            }
        }
        vec![
            ("Samples", number),
            (
                "Organism",
                a.organism.map(|o| o.sheet_name().to_owned()).unwrap_or_default(),
            ),
            ("Kind", kind),
            ("Library", library),
            ("Extras", extras),
            (
                "Reads",
                self.suggestion("layout")
                    .map(|s| s.suggest.clone())
                    .unwrap_or_default(),
            ),
            ("Depth", depth),
            (
                "Send back",
                "gzipped FASTQ files with each sample’s name in its file names, the files’ md5 checksums, and your run’s quality report".into(),
            ),
        ]
    }

    /// The table's columns: Sample, Group, then Person when paired, Batch
    /// when in batches, and the RNA numbers to fill in.
    fn header(&self) -> Vec<&'static str> {
        let mut header = vec!["Sample", "Group"];
        if self.answers.paired {
            header.push("Person");
        }
        if self.batches() {
            header.push("Batch");
        }
        header.push("RNA (ng/µl)");
        header.push(if self.answers.asks_dv200() {
            "DV200"
        } else {
            "RIN"
        });
        header
    }

    fn row(&self, row: &Row) -> Vec<String> {
        let mut cells = vec![row.sample.clone(), row.group.clone()];
        if self.answers.paired {
            cells.push(row.person.clone().unwrap_or_default());
        }
        if self.batches() {
            cells.push(row.batch.map(|n| n.to_string()).unwrap_or_default());
        }
        cells.push(String::new());
        cells.push(String::new());
        cells
    }

    fn footer(&self) -> String {
        format!(
            "Sandhill’s suggestions from your answers, checked against published sources on {}. Your facility’s own advice comes first: please tell us if your usual settings differ.",
            super::report_bulk::long_date(&self.advice.rules_checked)
        )
    }

    fn text(&self) -> String {
        let mut out = format!("Sequencing request\n{} · {}\n\n", self.name, self.date);
        for (label, value) in self.lines() {
            writeln!(out, "{label}: {value}").expect("writing to a string cannot fail");
        }
        out.push('\n');
        let header = self.header();
        let rows: Vec<Vec<String>> = self.rows.iter().map(|row| self.row(row)).collect();
        let widths: Vec<usize> = (0..header.len())
            .map(|col| {
                rows.iter()
                    .map(|row| row[col].chars().count())
                    .chain([header[col].chars().count()])
                    .max()
                    .unwrap_or(0)
            })
            .collect();
        let line = |cells: Vec<&str>| -> String {
            cells
                .iter()
                .zip(&widths)
                .map(|(cell, width)| format!("{cell:<width$}"))
                .collect::<Vec<_>>()
                .join("  ")
                .trim_end()
                .to_owned()
        };
        out.push_str(&line(header.clone()));
        out.push('\n');
        for row in &rows {
            out.push_str(&line(row.iter().map(String::as_str).collect()));
            out.push('\n');
        }
        out.push('\n');
        out.push_str(&self.footer());
        out.push('\n');
        out
    }

    /// Sandhill's own sample-sheet kind: sample, then group, then person
    /// when paired and batch when in batches (filled in when the number of
    /// batches is set, else left to fill in).
    fn samples_csv(&self) -> String {
        let mut header = vec!["sample", "group"];
        if self.answers.paired {
            header.push("person");
        }
        if self.batches() {
            header.push("batch");
        }
        let mut out = header.join(",");
        out.push('\n');
        for row in &self.rows {
            let mut cells = vec![csv(&row.sample), csv(&row.group)];
            if let Some(person) = &row.person {
                cells.push(csv(person));
            }
            if self.batches() {
                cells.push(row.batch.map(|n| n.to_string()).unwrap_or_default());
            }
            out.push_str(&cells.join(","));
            out.push('\n');
        }
        out
    }

    fn summary_md(&self) -> String {
        let a = self.answers;
        let mut out = format!(
            "# Experiment design: {}\n\nMade on {} with Sandhill’s rules (version {}, checked against their sources on {}). Your facility’s own advice comes first.\n\n## Answers\n\n",
            self.name,
            self.date,
            self.advice.rules_version,
            super::report_bulk::long_date(&self.advice.rules_checked)
        );
        let mut answer = |label: &str, value: Option<String>| {
            if let Some(value) = value.filter(|v| !v.is_empty()) {
                writeln!(out, "- **{label}:** {value}").expect("writing to a string cannot fail");
            }
        };
        let blood = a.samples == Some(DesignSamples::WholeBlood);
        answer("Samples", a.samples.map(|s| s.label().to_owned()));
        if !blood {
            answer("Kept as", a.kept.map(|k| k.label().to_owned()));
        }
        if a.samples == Some(DesignSamples::Tissue) && a.rich_in_blood {
            answer("Rich in blood", Some("yes".into()));
        }
        if blood {
            answer("Collected in", a.collected_in.map(|t| t.label().to_owned()));
        }
        answer("Organism", a.organism.map(|o| o.label().to_owned()));
        answer("To find", a.find.map(|f| f.label().to_owned()));
        answer("RNA", a.rna.map(|r| r.label().to_owned()));
        answer("RNA per sample", a.amount.map(|x| x.label().to_owned()));
        answer(
            if a.asks_dv200() {
                "DV200"
            } else {
                "RNA quality"
            },
            a.quality.map(|q| q.label().to_owned()),
        );
        let groups: Vec<String> = a
            .groups
            .iter()
            .map(|g| format!("{} {}", g.name.trim(), g.samples))
            .collect();
        answer("Groups", Some(groups.join(", ")));
        answer("Paired", Some(if a.paired { "yes" } else { "no" }.into()));
        answer("Collected", a.collected.map(|c| c.label().to_owned()));
        answer("Batches", a.batch_count().map(|n| n.to_string()));
        out.push_str(&format!("\n## As planned\n\n{}\n\n", self.advice.summary));
        for (group, title) in [
            ("note", None),
            ("suggest", Some("What Sandhill suggests")),
            ("prepare", Some("Before sequencing")),
        ] {
            let items: Vec<&DesignSuggestion> = self
                .advice
                .suggestions
                .iter()
                .filter(|s| s.group == group)
                .collect();
            if items.is_empty() {
                continue;
            }
            if let Some(title) = title {
                out.push_str(&format!("## {title}\n\n"));
            }
            for s in items {
                let mut line = if group == "note" {
                    s.suggest.clone()
                } else {
                    format!("- **{}:** {}.", s.label, s.suggest.trim_end_matches('.'))
                };
                if !s.why.is_empty() {
                    write!(line, " {}", s.why).expect("writing to a string cannot fail");
                }
                let sources: Vec<String> = s
                    .sources
                    .iter()
                    .map(|src| format!("[{}]({})", src.short, src.url))
                    .collect();
                if !sources.is_empty() {
                    write!(line, " Source: {}.", sources.join("; "))
                        .expect("writing to a string cannot fail");
                }
                if s.rule_of_thumb {
                    line.push_str(" *Rule of thumb.*");
                }
                out.push_str(&line);
                out.push_str("\n\n");
            }
        }
        if let Some(choice) = a.work_it_out {
            let n = samples_per_group(choice.fold, choice.variation);
            out.push_str(&format!(
                "## Work It Out\n\nAbout {n} samples per group finds a {}-fold change in a gene with about 20 reads per sample, 8 times in 10, for {} (Hart et al. 2013, with edgeR’s typical variation). A rough guide, not a promise.\n\n",
                fold_words(choice.fold),
                choice.variation.label().to_lowercase()
            ));
            if let Some(line) = design_work_it_out_line(a, n, choice.fold) {
                out.push_str(&line);
                out.push_str("\n\n");
            }
        }
        out.push_str("## The samples\n\n");
        out.push_str(&markdown_table(
            &self.header(),
            &self.rows.iter().map(|r| self.row(r)).collect::<Vec<_>>(),
        ));
        out.push('\n');
        out
    }

    /// The PDF's source: Markdown alone, so Quarto starts no R.
    fn qmd(&self) -> String {
        let mut out = format!(
            "---\ntitle: \"Sequencing request\"\nsubtitle: {}\nformat:\n  typst:\n    papersize: a4\n    margin:\n      x: 2cm\n      y: 1.8cm\n    fontsize: 10pt\nengine: markdown\n---\n\n",
            serde_json::to_string(&format!("{} · {}", self.name, self.date))
                .expect("a string always serializes")
        );
        for (label, value) in self.lines() {
            writeln!(out, "**{label}:** {}\\", md_escape(&value))
                .expect("writing to a string cannot fail");
        }
        out.push('\n');
        out.push_str("## The samples\n\n");
        out.push_str(&markdown_table(
            &self.header(),
            &self.rows.iter().map(|r| self.row(r)).collect::<Vec<_>>(),
        ));
        out.push('\n');
        out.push_str(&md_escape(&self.footer()));
        out.push('\n');
        out
    }
}

fn fold_words(fold: f64) -> String {
    if fold.fract() == 0.0 {
        format!("{fold:.0}")
    } else {
        format!("{fold}")
    }
}

fn csv(cell: &str) -> String {
    if cell.contains([',', '"', '\n']) {
        format!("\"{}\"", cell.replace('"', "\"\""))
    } else {
        cell.to_owned()
    }
}

/// Markdown's special characters, as text.
fn md_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(
            c,
            '\\' | '*' | '_' | '`' | '[' | ']' | '<' | '>' | '#' | '|' | '$' | '@'
        ) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn markdown_table(header: &[&str], rows: &[Vec<String>]) -> String {
    let mut out = format!("| {} |\n", header.join(" | "));
    out.push_str(&format!("|{}|\n", vec!["---"; header.len()].join("|")));
    for row in rows {
        let cells: Vec<String> = row.iter().map(|c| md_escape(c)).collect();
        out.push_str(&format!("| {} |\n", cells.join(" | ")));
    }
    out
}

// ---- When the reads come --------------------------------------------------

/// How the reads that came differ from the plan, one plain line each
/// (section 6). Only what the plan states is compared: the planned
/// samples' names, and paired reads where the plan needs them (splicing,
/// isoforms, new transcripts). The reads win: they are counted as they are.
pub fn compare_reads(
    answers: &DesignAnswers,
    samples: &[sandhill_proto::ReadsSample],
) -> Vec<String> {
    let mut lines = Vec::new();
    let planned: Vec<String> = design_sample_names(&answers.groups, answers.paired)
        .into_iter()
        .flatten()
        .collect();
    let arrived: Vec<&str> = samples
        .iter()
        .filter(|s| s.included)
        .map(|s| s.sample_name())
        .collect();
    let has = |names: &[&str], name: &str| names.iter().any(|n| n.eq_ignore_ascii_case(name));
    let missing: Vec<&str> = planned
        .iter()
        .map(String::as_str)
        .filter(|name| !has(&arrived, name))
        .collect();
    let extra: Vec<&str> = arrived
        .iter()
        .copied()
        .filter(|name| !planned.iter().any(|p| p.eq_ignore_ascii_case(name)))
        .collect();
    let listed = |names: &[&str]| -> String {
        let shown: Vec<&str> = names.iter().copied().take(4).collect();
        let more = names.len().saturating_sub(shown.len());
        let mut out = shown.join(", ");
        if more > 0 {
            write!(out, " and {more} more").expect("writing to a string cannot fail");
        }
        out
    };
    let counted = format!(
        "Planned {} samples; {} arrived.",
        planned.len(),
        arrived.len()
    );
    if arrived.len() > extra.len() {
        // Some names are the plan's: what is missing and what is new.
        if arrived.len() != planned.len() || !missing.is_empty() {
            let mut line = counted;
            if !missing.is_empty() {
                let verb = if missing.len() == 1 { "is" } else { "are" };
                write!(line, " {} {verb} missing.", listed(&missing))
                    .expect("writing to a string cannot fail");
            }
            lines.push(line);
        }
        if !extra.is_empty() {
            let verb = if extra.len() == 1 {
                "wasn’t"
            } else {
                "weren’t"
            };
            lines.push(format!("{} {verb} in the plan.", listed(&extra)));
        }
    } else if !arrived.is_empty() {
        if arrived.len() != planned.len() {
            lines.push(counted);
        }
        lines.push(
            "None of the samples is named as planned: Your reads matches the sample sheet to them."
                .into(),
        );
    }
    let paired_needed = matches!(
        answers.find,
        Some(sandhill_proto::DesignFind::Splicing | sandhill_proto::DesignFind::NewTranscripts)
    );
    let single = samples
        .iter()
        .filter(|s| s.included)
        .any(|s| s.lanes.iter().any(|lane| lane.read2.is_none()));
    if paired_needed && single {
        lines.push(
            "Planned paired-end reads for splicing and isoforms; some of these reads are single-end. They are counted as they are."
                .into(),
        );
    }
    lines
}

/// design.md's "As sequenced", beside "As planned", once the reads came.
pub fn write_as_sequenced(
    project: &Path,
    samples: &[sandhill_proto::ReadsSample],
    compared: &[String],
) -> Result<()> {
    let path = project.join(DESIGN_SUMMARY);
    let Ok(mut text) = std::fs::read_to_string(&path) else {
        return Ok(());
    };
    if let Some(at) = text.find("\n## As sequenced\n") {
        text.truncate(at + 1);
    }
    let included: Vec<&sandhill_proto::ReadsSample> =
        samples.iter().filter(|s| s.included).collect();
    let paired = included
        .iter()
        .filter(|s| s.lanes.iter().all(|lane| lane.read2.is_some()))
        .count();
    let layout = match (paired, included.len()) {
        (p, n) if p == n => "paired-end",
        (0, _) => "single-end",
        _ => "single-end and paired-end",
    };
    write!(
        text,
        "\n## As sequenced\n\n{} samples arrived, {layout}. The reads are counted as they are.\n\n",
        included.len()
    )
    .expect("writing to a string cannot fail");
    for line in compared {
        writeln!(text, "- {line}").expect("writing to a string cannot fail");
    }
    write_atomic(&path, text.as_bytes()).context("cannot write design/design.md")
}

/// The report's sentence on how the reads differ, after the plan's.
pub fn as_sequenced(compared: &[String]) -> Option<String> {
    (!compared.is_empty()).then(|| format!("As sequenced: {}", compared.join(" ")))
}

/// The day Make the Sheet ran.
pub fn today() -> String {
    super::record::today()
}

#[cfg(test)]
mod tests;
