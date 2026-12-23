//! Experiment design (Juanjose, 2026-12-07,
//! `docs/design/done/experiment-design-plan.md`): the suggestions worked
//! out from the answers by the rules in `assets/quick/design-rules.json`,
//! for Bulk RNA-seq and Bulk ATAC-seq, Work It Out's sample-size
//! arithmetic, Make the Sheet's files in `design/`, and how the reads
//! that came differ from the plan. No R, Python, server or AI helper runs.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::sync::LazyLock;

use anyhow::{Context, Result, bail};
use sandhill_proto::{
    DESIGN_FOLDER, DESIGN_SAMPLES, DESIGN_SHEET_TEXT, DESIGN_SUMMARY, DesignAdvice, DesignAnswers,
    DesignCollected, DesignSamples, DesignSequenced, DesignSheet, DesignSource, DesignSuggestion,
    DesignVariation, GuidedKind, GuidedStatus, GuidedStepId, WorkItOutRow, design_batches,
    design_sample_names, design_work_it_out_line,
};
use serde::Deserialize;

use crate::files::write_atomic;

use self::bench::plural;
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
    /// Each kind's summary and rail lines: the settings in order, those in
    /// one list joined with a comma.
    pub kinds: Vec<KindLines>,
    pub sources: Vec<Source>,
    pub settings: Vec<Setting>,
    pub rules: Vec<Rule>,
    /// ChIP-seq, CUT&RUN and CUT&Tag side by side while the method isn't
    /// decided: each row's cell for each method, the first that matches.
    #[serde(default)]
    pub compare: Vec<CompareRule>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct CompareRule {
    pub row: String,
    pub label: String,
    pub method: sandhill_proto::ChipMethod,
    pub when: Vec<BTreeMap<String, Vec<String>>>,
    pub text: String,
    #[serde(default)]
    pub mark: Option<sandhill_proto::ChipCompareMark>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct KindLines {
    pub kind: GuidedKind,
    pub summary: Vec<Vec<String>>,
    pub rail: Vec<Vec<String>>,
    /// The day this kind's rules were checked, when not the file's.
    #[serde(default)]
    pub checked: Option<String>,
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
    pub kind: GuidedKind,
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
    pub kind: GuidedKind,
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
    /// A layout rule's paired reads (true), single-end (false) or either,
    /// and its shortest read, for Your reads' comparison.
    #[serde(default)]
    pub paired: Option<bool>,
    #[serde(default)]
    pub length_from: Option<u32>,
    /// A chip-cut method rule's best fits, marked in the three side by side.
    #[serde(default)]
    pub best: Vec<sandhill_proto::ChipMethod>,
    /// Sandhill's own rule (Q1229, Q1234), which names no source.
    #[serde(default)]
    #[cfg_attr(not(test), allow(dead_code))]
    pub own: bool,
}

fn yes() -> bool {
    true
}

/// One of `when`'s alternatives holds: each of its answers is listed.
pub(crate) fn matches(
    when: &[BTreeMap<String, Vec<String>>],
    facts: &BTreeMap<&'static str, String>,
) -> bool {
    when.iter().any(|alternative| {
        alternative.iter().all(|(key, allowed)| {
            facts
                .get(key.as_str())
                .is_some_and(|value| allowed.iter().any(|a| a == value))
        })
    })
}

impl Rule {
    fn matches(&self, facts: &BTreeMap<&'static str, String>) -> bool {
        matches(&self.when, facts)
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
    if let Some(cells) = answers.cells {
        put("cells", wire(cells));
    }
    if answers.atac() && answers.samples == Some(DesignSamples::Tissue) {
        put(
            "mito-rich",
            if answers.mito_rich { "yes" } else { "no" }.into(),
        );
    }
    put(
        "replicates",
        match answers.smallest_group() {
            0 | 1 => "one",
            2 => "two",
            _ => "three-or-more",
        }
        .into(),
    );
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
    if answers.bench() {
        bench::facts(answers, &mut facts);
    }
    if answers.chip_cut() {
        chip::facts(answers, &mut facts);
    }
    facts
}

/// For every setting of the plan's kind, the first rule of that kind that
/// matches, in the settings' order.
pub(crate) fn picked(answers: &DesignAnswers) -> Vec<(&'static Setting, Option<&'static Rule>)> {
    let facts = facts(answers);
    rules()
        .settings
        .iter()
        .filter(|setting| setting.kind == answers.kind)
        .map(|setting| {
            let rule = rules().rules.iter().find(|rule| {
                rule.kind == setting.kind && rule.setting == setting.id && rule.matches(&facts)
            });
            (setting, rule)
        })
        .collect()
}

fn fill(text: &str, answers: &DesignAnswers, words: &[(&'static str, String)]) -> String {
    let mut text = text
        .replace("{planned}", &answers.smallest_group().to_string())
        .replace("{total}", &answers.total_samples().to_string());
    for (key, value) in words {
        text = text.replace(&format!("{{{key}}}"), value);
    }
    text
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
    let lines = rules.kinds.iter().find(|k| k.kind == answers.kind);
    let layout = if answers.bench() {
        bench::layout(answers)
    } else {
        None
    };
    let mut words = bench::words(answers, layout.as_ref());
    words.extend(chip::words(answers));
    let mut advice = DesignAdvice {
        complete: answers.complete(),
        summary: String::new(),
        rail: String::new(),
        suggestions: Vec::new(),
        // Work It Out is the RNA-seq and ATAC-seq Guides' own.
        work_it_out: if answers.bench() || answers.chip_cut() {
            Vec::new()
        } else {
            work_it_out_table()
        },
        work_it_out_sources: if answers.bench() || answers.chip_cut() {
            Vec::new()
        } else {
            work_it_out_sources()
        },
        rules_version: rules.version,
        rules_checked: lines
            .and_then(|k| k.checked.clone())
            .unwrap_or_else(|| rules.checked.clone()),
        layout,
        compare: None,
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
            .map(|rule| fill(field(rule), answers, &words))
            .filter(|text| !text.is_empty())
    };
    // The kind's order: each list's settings that show, joined with a
    // comma, the lists with a dot.
    let line = |order: &[Vec<String>], field: fn(&Rule) -> &str| {
        order
            .iter()
            .map(|settings| {
                settings
                    .iter()
                    .filter_map(|setting| short(setting, field))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    };
    if let Some(lines) = lines {
        advice.summary = line(&lines.summary, |r| &r.short);
        advice.rail = line(&lines.rail, |r| &r.rail);
    }
    // ChIP-seq, CUT&RUN and CUT&Tag: the method first; not decided yet,
    // the three side by side, the method's reason and the notes alone
    // (Q1249).
    let undecided = answers.chip_cut()
        && answers
            .chip
            .as_ref()
            .is_some_and(|chip| chip.decided().is_none());
    if answers.chip_cut() {
        advice.summary = chip::with_method(answers, std::mem::take(&mut advice.summary));
        advice.rail = chip::with_method(answers, std::mem::take(&mut advice.rail));
    }
    if undecided {
        let method = picked
            .iter()
            .find(|(s, _)| s.id == "method")
            .and_then(|(_, rule)| *rule)
            .filter(|rule| rule.show);
        advice.summary = String::new();
        advice.rail = method
            .map(|rule| fill(&rule.rail, answers, &words))
            .unwrap_or_default();
        advice.compare = chip::compare(answers, method, &words);
    }
    advice.suggestions = picked
        .into_iter()
        .filter(|(setting, _)| !undecided || setting.id == "method" || setting.group == "note")
        .filter_map(|(setting, rule)| {
            let rule = rule.filter(|rule| rule.show)?;
            Some(DesignSuggestion {
                rule: rule.id.clone(),
                setting: setting.id.clone(),
                label: setting.label.clone(),
                group: setting.group.clone(),
                suggest: fill(&rule.suggest, answers, &words),
                why: fill(&rule.why, answers, &words),
                sources: rule.sources.iter().filter_map(|id| source(id)).collect(),
                rule_of_thumb: rule.rule_of_thumb,
                checked: rule.checked.clone(),
                min_reads: rule.reads_from,
                paired: rule.paired,
                length_from: rule.length_from,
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
    let answers = answers.for_kind(analysis.kind);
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
    // A plan's antibody sets its steps before the reads come: Motifs only
    // for a transcription factor (Q981).
    if analysis.kind == GuidedKind::ChipCut && analysis.reads.is_none() {
        let order = analysis.step_order();
        analysis.steps.retain(|step| order.contains(&step.id));
        analysis.add_missing_steps();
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
    if !answers.sheet_ready() {
        bail!("Choose a method first: each asks the facility for different reads.");
    }
    let advice = advise(answers);
    if answers.bench() {
        return bench::write(project, &analysis.name, answers, &advice, date);
    }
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
    for qmd in [SHEET_QMD, bench::LOADING_ORDER_QMD, bench::PLATE_LAYOUT_QMD] {
        let _ = std::fs::remove_file(project.join(qmd));
    }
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
    if answers.bench() {
        let methods = bench::methods(&answers, &advice);
        if let Some(step) = analysis
            .steps
            .iter_mut()
            .find(|step| step.id == GuidedStepId::Design)
        {
            step.status = GuidedStatus::Done;
            step.sentence = Some(advice.summary.clone());
            step.facts = serde_json::json!({ "rail": advice.rail });
            step.methods = Some(methods);
            step.outputs = sheet.files.clone();
            step.outputs.extend(sheet.pdf.clone());
        }
        return save_record(project, &analysis);
    }
    // The reads are there (a plan whose reads came, or an analysis made
    // from them and filled in later): how they differ, again.
    let samples = analysis
        .reads
        .as_ref()
        .map(|reads| reads.selection.samples.clone());
    if let Some(samples) = &samples {
        let length = measure_length(samples);
        let sequenced = sequenced(&answers, samples, length);
        design.compared = compare_reads(&answers, &advice.suggestions, &sequenced);
        design.sequenced = Some(sequenced);
    }
    let methods = methods_with_reads(&answers, &advice, design);
    let kept = design.clone();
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
    let quality = read_quality_facts(&analysis);
    write_as_sequenced(project, &answers, &kept, quality.as_ref())
}

/// Quarto's version from `quarto --version`: "1.6.40" → (1, 6).
pub fn quarto_version(said: &str) -> Option<(u32, u32)> {
    let line = said.lines().next()?.trim();
    let mut parts = line.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    Some((major, minor))
}

/// Why there is no PDF. `own`: Everything in one folder, where Sandhill
/// looks for Quarto only in its own R (phase 5's real run: the sheet said
/// to install Quarto on a Mac that had it).
pub fn no_pdf(found: Option<(u32, u32)>, own: bool) -> String {
    match found {
        None if own => "No PDF: Sandhill’s own R has no Quarto, and the PDF needs Quarto 1.4 or later. The plain text has everything; add the Plots and reports kit (Add Packages…, then Add Kits…, on Welcome) and make the sheet again for the PDF.".into(),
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
    let find = |setting: &str| {
        advice
            .suggestions
            .iter()
            .find(|s| s.setting == setting)
            .map(|s| lower_first(&s.suggest))
    };
    let pick = |setting: &str| find(setting).unwrap_or_default();
    let when = match start {
        sandhill_proto::DesignStart::Planned => {
            "The experiment was planned in Sandhill before sequencing"
        }
        sandhill_proto::DesignStart::FromData => {
            "The experiment's design was recorded in Sandhill after sequencing"
        }
    };
    if answers.chip_cut() {
        return chip::methods(answers, when, &date);
    }
    let library = if answers.atac() {
        // "ATAC-seq on 50,000 live cells …" or "… isolate nuclei: …".
        let on = find("nuclei").or_else(|| find("cells")).unwrap_or_default();
        format!("ATAC-seq, {on}")
    } else {
        pick("library")
    };
    format!(
        "{when}, with suggestions checked against published sources on {date}: {}; the suggested library was {}; {}; {}.",
        samples_words(answers),
        library,
        pick("layout"),
        pick("reads"),
    )
}

/// The step's paragraph: the plan's, then how the reads that came differ.
pub(crate) fn methods_with_reads(
    answers: &DesignAnswers,
    advice: &DesignAdvice,
    design: &sandhill_proto::GuidedDesign,
) -> String {
    let mut methods = methods_paragraph(answers, advice, design.start);
    if let Some(sentence) = design
        .sequenced
        .as_ref()
        .and_then(|sequenced| as_sequenced(answers, &advice.suggestions, sequenced))
    {
        methods.push(' ');
        methods.push_str(&sentence);
    }
    methods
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

/// "6 samples in 2 groups (Control 3, Treated 3)".
fn samples_in_groups(answers: &DesignAnswers) -> String {
    format!(
        "{} in {} ({})",
        plural(answers.total_samples() as usize, "sample", "samples"),
        plural(answers.groups.len(), "group", "groups"),
        answers.groups_counted().join(", ")
    )
}

/// "3 batches", "1 batch".
fn batches_words(n: u32) -> String {
    plural(n as usize, "batch", "batches")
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
    let mut out = format!("{kind}, {}", samples_in_groups(answers));
    if answers.paired {
        out.push_str(", paired");
    }
    match answers.batch_count() {
        Some(n) => write!(out, ", collected in {}", batches_words(n))
            .expect("writing to a string cannot fail"),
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
    /// The sample's number in its group: ATAC-seq's replicate.
    replicate: usize,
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
                        replicate: ix + 1,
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
        if self.answers.atac() {
            return self.atac_lines();
        }
        if self.answers.chip_cut() {
            return chip::lines(self.answers, self.advice);
        }
        let a = self.answers;
        let mut number = format!("{} (", a.total_samples());
        let groups = a.groups_counted();
        number.push_str(&groups.join(", "));
        number.push(')');
        if a.paired {
            let people = a.groups.iter().map(|g| g.samples).max().unwrap_or(0);
            let (one, many) = if a.organism == Some(sandhill_proto::DesignOrganism::Human) {
                ("person", "people")
            } else {
                ("animal", "animals")
            };
            write!(
                number,
                "; paired: one of each group from {}{}",
                if people == 1 { "" } else { "each of " },
                plural(people as usize, one, many)
            )
            .expect("writing to a string cannot fail");
        }
        if let Some(n) = a.batch_count() {
            write!(
                number,
                "; collected in {}, as in the table below",
                batches_words(n)
            )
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
                            sandhill_proto::DesignKept::Fixed => "Fixed",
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

    /// The samples line: how many, by group, and the batches.
    fn number(&self) -> String {
        let a = self.answers;
        let groups = a.groups_counted();
        let mut number = format!("{} ({})", a.total_samples(), groups.join(", "));
        if let Some(n) = a.batch_count() {
            write!(
                number,
                "; collected in {}, as in the table below",
                batches_words(n)
            )
            .expect("writing to a string cannot fail");
        }
        number
    }

    /// Bulk ATAC-seq's lines: cells or nuclei instead of RNA.
    fn atac_lines(&self) -> Vec<(&'static str, String)> {
        let a = self.answers;
        let what = match (a.kept, a.samples) {
            (Some(kept), Some(samples)) => {
                format!("{} {}", kept.label(), samples.label().to_lowercase())
            }
            (None, Some(samples)) => samples.label().to_owned(),
            _ => String::new(),
        };
        let cells = match a.cells {
            Some(sandhill_proto::DesignCells::NotCounted) => {
                "cells or nuclei not counted yet".to_owned()
            }
            Some(cells) => format!("{} cells or nuclei each", cells.label().to_lowercase()),
            None => String::new(),
        };
        let pick = |setting: &str| self.suggestion(setting).map(|s| s.suggest.clone());
        let mut library = format!(
            "ATAC-seq; {}",
            pick("nuclei")
                .or_else(|| pick("cells"))
                .map(|s| lower_first(&s))
                .unwrap_or_default()
        );
        if let Some(mito) = pick("mitochondria") {
            write!(library, ". Mitochondria: {}", lower_first(&mito))
                .expect("writing to a string cannot fail");
        }
        vec![
            ("Samples", self.number()),
            (
                "Organism",
                a.organism.map(|o| o.sheet_name().to_owned()).unwrap_or_default(),
            ),
            ("Kind", format!("{what}; {cells}")),
            ("Library", library),
            ("Reads", pick("layout").unwrap_or_default()),
            ("Depth", pick("reads").unwrap_or_default()),
            (
                "Send back",
                "gzipped FASTQ files with each sample’s name in its file names, the files’ md5 checksums, and your run’s quality report".into(),
            ),
        ]
    }

    /// The table's columns: Sample, Group, then Person when paired, Batch
    /// when in batches, and the RNA numbers to fill in; for ATAC-seq the
    /// replicate, then the batch and the cells counted.
    fn header(&self) -> Vec<&'static str> {
        if self.answers.chip_cut() {
            return chip::HEADER.to_vec();
        }
        if self.answers.atac() {
            let mut header = vec!["Sample", "Group", "Replicate"];
            if self.batches() {
                header.push("Batch");
            }
            header.push("Cells counted");
            return header;
        }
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
        if self.answers.atac() {
            cells.push(row.replicate.to_string());
            if self.batches() {
                cells.push(row.batch.map(|n| n.to_string()).unwrap_or_default());
            }
            cells.push(String::new());
            return cells;
        }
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

    /// The table's rows: each planned sample's, or for ChIP-seq, CUT&RUN
    /// and CUT&Tag each library's, the controls after the samples.
    fn table(&self) -> Vec<Vec<String>> {
        if self.answers.chip_cut() {
            return chip::rows(self.answers);
        }
        self.rows.iter().map(|row| self.row(row)).collect()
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
        let rows = self.table();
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
        if self.answers.chip_cut() {
            return chip::samples_csv(self.answers);
        }
        let atac = self.answers.atac();
        let mut header = vec!["sample", "group"];
        if atac {
            header.push("replicate");
        }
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
            if atac {
                cells.push(row.replicate.to_string());
            }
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
        for (label, value) in chip::answers_md(a) {
            answer(label, Some(value));
        }
        if !a.chip_cut() {
            answer("Samples", a.samples.map(|s| s.label().to_owned()));
        }
        if !blood && !a.chip_cut() {
            answer("Kept as", a.kept.map(|k| k.label().to_owned()));
        }
        if a.atac() {
            if a.samples == Some(DesignSamples::Tissue) && a.mito_rich {
                answer("Rich in mitochondria", Some("yes".into()));
            }
            answer(
                "Cells or nuclei per sample",
                a.cells.map(|c| c.label().to_owned()),
            );
        }
        if a.samples == Some(DesignSamples::Tissue) && a.rich_in_blood {
            answer("Rich in blood", Some("yes".into()));
        }
        if blood {
            answer("Collected in", a.collected_in.map(|t| t.label().to_owned()));
        }
        if !a.chip_cut() {
            answer("Organism", a.organism.map(|o| o.label().to_owned()));
        }
        answer("To find", a.find.map(|f| f.label().to_owned()));
        if !a.atac() && !a.chip_cut() {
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
        }
        let groups = a.groups_counted();
        answer("Groups", Some(groups.join(", ")));
        if !a.atac() && !a.chip_cut() {
            answer("Paired", Some(if a.paired { "yes" } else { "no" }.into()));
        }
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
        out.push_str(if a.chip_cut() {
            "## The libraries\n\n"
        } else {
            "## The samples\n\n"
        });
        out.push_str(&markdown_table(&self.header(), &self.table()));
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
        out.push_str(if self.answers.chip_cut() {
            "## The libraries\n\n"
        } else {
            "## The samples\n\n"
        });
        out.push_str(&markdown_table(&self.header(), &self.table()));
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

pub(super) fn markdown_table(header: &[&str], rows: &[Vec<String>]) -> String {
    let mut out = format!("| {} |\n", header.join(" | "));
    out.push_str(&format!("|{}|\n", vec!["---"; header.len()].join("|")));
    for row in rows {
        let cells: Vec<String> = row.iter().map(|c| md_escape(c)).collect();
        out.push_str(&format!("| {} |\n", cells.join(" | ")));
    }
    out
}

// ---- When the reads come --------------------------------------------------

/// The shortest first read of any included sample's lanes, both reads,
/// read from the files themselves; none when none could be read.
pub fn measure_length(samples: &[sandhill_proto::ReadsSample]) -> Option<u32> {
    samples
        .iter()
        .filter(|s| s.included)
        .flat_map(|s| &s.lanes)
        .flat_map(|lane| std::iter::once(&lane.read1).chain(&lane.read2))
        .filter_map(|file| super::reads::first_read_length(Path::new(&file.path)))
        .min()
}

/// What the reads that came are, against the plan's samples: how many,
/// paired or not, how long, and the planned names missing or new.
pub fn sequenced(
    answers: &DesignAnswers,
    samples: &[sandhill_proto::ReadsSample],
    length: Option<u32>,
) -> DesignSequenced {
    let planned = planned_names(answers);
    let included: Vec<&sandhill_proto::ReadsSample> =
        samples.iter().filter(|s| s.included).collect();
    let arrived: Vec<&str> = included.iter().map(|s| s.sample_name()).collect();
    let has = |names: &[&str], name: &str| names.iter().any(|n| n.eq_ignore_ascii_case(name));
    let missing: Vec<String> = planned
        .iter()
        .filter(|name| !has(&arrived, name))
        .cloned()
        .collect();
    let extra: Vec<String> = arrived
        .iter()
        .filter(|name| !planned.iter().any(|p| p.eq_ignore_ascii_case(name)))
        .map(|name| (*name).to_owned())
        .collect();
    DesignSequenced {
        samples: included.len() as u32,
        paired: included
            .iter()
            .filter(|s| !s.lanes.is_empty() && s.lanes.iter().all(|lane| lane.read2.is_some()))
            .count() as u32,
        length,
        planned: planned.len() as u32,
        missing,
        extra,
    }
}

/// The names the plan gives the tubes: each sample's, and for ChIP-seq,
/// CUT&RUN and CUT&Tag each control's after them.
pub fn planned_names(answers: &DesignAnswers) -> Vec<String> {
    if answers.chip_cut() {
        return sandhill_proto::design_chip_libraries(answers)
            .into_iter()
            .map(|library| library.name)
            .collect();
    }
    design_sample_names(&answers.groups, answers.paired)
        .into_iter()
        .flatten()
        .collect()
}

/// "samples", or "libraries" for ChIP-seq, CUT&RUN and CUT&Tag, whose
/// controls are planned too.
fn things(answers: &DesignAnswers) -> &'static str {
    if answers.chip_cut() {
        "libraries"
    } else {
        "samples"
    }
}

/// "P1_N, P2_N, P3_N, P4_N and 2 more".
fn listed(names: &[String]) -> String {
    let shown: Vec<&str> = names.iter().map(String::as_str).take(4).collect();
    let more = names.len().saturating_sub(shown.len());
    let mut out = shown.join(", ");
    if more > 0 {
        write!(out, " and {more} more").expect("writing to a string cannot fail");
    }
    out
}

/// The layout the plan suggested, in the words the lines use: "paired-end,
/// 2×100 or longer", "single-end 50", "reads of 50 bases or longer".
fn planned_layout(layout: &DesignSuggestion) -> Option<String> {
    let from = layout.length_from;
    Some(match (layout.paired, from) {
        (Some(true), Some(n)) => format!("paired-end, 2×{n} or longer"),
        (Some(true), None) => "paired-end".into(),
        (Some(false), Some(n)) => format!("single-end {n}"),
        (Some(false), None) => "single-end".into(),
        (None, Some(n)) => format!("reads of {n} bases or longer"),
        (None, None) => return None,
    })
}

/// Where the reads' layout or length differs from the plan's: the plan's
/// words and the reads' ("these reads are single-end 75").
fn layout_differs(
    suggestions: &[DesignSuggestion],
    sequenced: &DesignSequenced,
) -> Option<(String, String)> {
    let layout = suggestions.iter().find(|s| s.setting == "layout")?;
    let single = sequenced.paired < sequenced.samples;
    let unpaired = layout.paired == Some(true) && single;
    let short = matches!(
        (layout.length_from, sequenced.length),
        (Some(from), Some(n)) if n < from
    );
    if !unpaired && !short {
        return None;
    }
    let these = if sequenced.paired > 0 && single {
        "some of these reads are single-end".to_owned()
    } else if single {
        format!("these reads are {}", sequenced.layout())
    } else {
        // Paired, too short: "2×36".
        format!(
            "these reads are {}",
            sequenced.layout().trim_start_matches("paired-end ")
        )
    };
    Some((planned_layout(layout)?, these))
}

/// How the reads that came differ from the plan, one plain line each
/// (section 6): the planned samples' names, and the layout and read
/// length the plan suggested. The reads win: they are used as they are.
pub fn compare_reads(
    answers: &DesignAnswers,
    suggestions: &[DesignSuggestion],
    sequenced: &DesignSequenced,
) -> Vec<String> {
    let mut lines = Vec::new();
    let counted = format!(
        "Planned {} {}; {} arrived.",
        sequenced.planned,
        things(answers),
        sequenced.samples
    );
    if sequenced.named() {
        // Some names are the plan's: what is missing and what is new.
        if answers.chip_cut()
            && sequenced.samples == sequenced.planned
            && sequenced.missing.is_empty()
            && sequenced.extra.is_empty()
        {
            // As drawn (`reads-from-plan`): the controls are counted too.
            lines.push(format!(
                "Planned {} libraries; all {} arrived.",
                sequenced.planned, sequenced.samples
            ));
        } else if sequenced.samples != sequenced.planned || !sequenced.missing.is_empty() {
            let mut line = counted;
            if !sequenced.missing.is_empty() {
                let verb = if sequenced.missing.len() == 1 {
                    "is"
                } else {
                    "are"
                };
                write!(line, " {} {verb} missing.", listed(&sequenced.missing))
                    .expect("writing to a string cannot fail");
            }
            lines.push(line);
        }
        if !sequenced.extra.is_empty() {
            let verb = if sequenced.extra.len() == 1 {
                "wasn’t"
            } else {
                "weren’t"
            };
            lines.push(format!("{} {verb} in the plan.", listed(&sequenced.extra)));
        }
    } else if sequenced.samples > 0 {
        if sequenced.samples != sequenced.planned {
            lines.push(counted);
        }
        lines.push(
            "None of the samples is named as planned: Your reads matches the sample sheet to them."
                .into(),
        );
    }
    if let Some((planned, these)) = layout_differs(suggestions, sequenced) {
        let used = if answers.atac() {
            "Sandhill finds the peaks in them as they are."
        } else if answers.chip_cut() {
            "They are used as they are."
        } else {
            "They are counted as they are."
        };
        lines.push(format!("Planned {planned}; {these}. {used}"));
    }
    lines
}

/// The report's sentence on how the reads differ, after the plan's: "The
/// reads arrived as paired-end 2×75 (paired-end, 2×100 or longer was
/// planned), and 11 of the 12 planned samples were sequenced (P4_T was
/// not)."
pub fn as_sequenced(
    answers: &DesignAnswers,
    suggestions: &[DesignSuggestion],
    sequenced: &DesignSequenced,
) -> Option<String> {
    let mut parts = Vec::new();
    if let Some((planned, _)) = layout_differs(suggestions, sequenced) {
        parts.push(format!(
            "the reads arrived as {} ({planned} was planned)",
            sequenced.layout()
        ));
    }
    let named = sequenced.named();
    if named && !sequenced.missing.is_empty() {
        let verb = if sequenced.missing.len() == 1 {
            "was"
        } else {
            "were"
        };
        parts.push(format!(
            "{} of the {} planned {} were sequenced ({} {verb} not)",
            sequenced.samples - sequenced.extra.len() as u32,
            sequenced.planned,
            things(answers),
            listed(&sequenced.missing)
        ));
    }
    if named && !sequenced.extra.is_empty() {
        let verb = if sequenced.extra.len() == 1 {
            "was"
        } else {
            "were"
        };
        parts.push(format!(
            "{} {verb} sequenced as well, though not planned",
            listed(&sequenced.extra)
        ));
    }
    if !named && sequenced.samples > 0 {
        parts.push(format!(
            "{} {} were sequenced, {} planned, none named as planned",
            sequenced.samples,
            things(answers),
            sequenced.planned
        ));
    }
    if parts.is_empty() {
        return None;
    }
    let mut sentence = parts.join(", and ");
    if let Some(first) = sentence.get(..1) {
        sentence.replace_range(..1, &first.to_uppercase());
    }
    sentence.push('.');
    Some(sentence)
}

/// Read quality's measurements, as its step records them.
pub fn read_quality_facts(
    analysis: &sandhill_proto::GuidedAnalysis,
) -> Option<sandhill_proto::ReadsQuality> {
    analysis
        .steps
        .iter()
        .find(|step| step.id == GuidedStepId::ReadQuality)
        .filter(|step| matches!(step.status, GuidedStatus::Done | GuidedStatus::Warning))
        .and_then(|step| serde_json::from_value(step.facts.clone()).ok())
}

/// The Design step's paragraph for the report: as recorded, then what Read
/// quality found against the plan (stranded, the reads' median).
pub fn report_paragraph(analysis: &sandhill_proto::GuidedAnalysis, recorded: &str) -> String {
    let mut text = recorded.trim().to_owned();
    if let (Some(design), Some(quality)) =
        (analysis.design.as_deref(), read_quality_facts(analysis))
    {
        for sentence in sandhill_proto::design_quality_report(design, &quality) {
            text.push(' ');
            text.push_str(&sentence);
        }
    }
    text
}

/// design.md's "As sequenced": a table with the plan beside what came,
/// once the reads came; Read quality's rows once it measured them.
pub fn write_as_sequenced(
    project: &Path,
    answers: &DesignAnswers,
    design: &sandhill_proto::GuidedDesign,
    quality: Option<&sandhill_proto::ReadsQuality>,
) -> Result<()> {
    let Some(sequenced) = &design.sequenced else {
        return Ok(());
    };
    let path = project.join(DESIGN_SUMMARY);
    let Ok(mut text) = std::fs::read_to_string(&path) else {
        return Ok(());
    };
    let before = text.clone();
    if let Some(at) = text.find("\n## As sequenced\n") {
        text.truncate(at + 1);
    }
    let shown = |setting: &str| design.suggestions.iter().find(|s| s.setting == setting);
    let groups = answers.groups_counted();
    let mut arrived = format!("{} arrived", sequenced.samples);
    if !sequenced.named() {
        arrived.push_str(", none named as planned");
    } else if !sequenced.missing.is_empty() {
        let verb = if sequenced.missing.len() == 1 {
            "is"
        } else {
            "are"
        };
        write!(arrived, "; {} {verb} missing", listed(&sequenced.missing))
            .expect("writing to a string cannot fail");
    }
    if sequenced.named() && !sequenced.extra.is_empty() {
        write!(arrived, "; {} not planned", listed(&sequenced.extra))
            .expect("writing to a string cannot fail");
    }
    let mut rows = vec![[
        if answers.chip_cut() {
            "Libraries"
        } else {
            "Samples"
        }
        .to_owned(),
        format!("{} ({})", sequenced.planned, groups.join(", ")),
        arrived,
    ]];
    let mut layout = sequenced.layout();
    if let Some(first) = layout.get(..1) {
        layout.replace_range(..1, &first.to_uppercase());
    }
    rows.push([
        "Reads".to_owned(),
        shown("layout")
            .map(|s| s.suggest.clone())
            .unwrap_or_default(),
        layout,
    ]);
    if let Some(quality) = quality {
        if shown("strand").is_some() {
            let typed: Vec<&str> = quality
                .samples
                .iter()
                .filter_map(|s| s.library_type.as_deref())
                .collect();
            let unstranded = typed.iter().filter(|t| t.ends_with('U')).count();
            if !typed.is_empty() {
                rows.push([
                    "Strand".to_owned(),
                    "Stranded".to_owned(),
                    match unstranded {
                        0 => "Stranded (Salmon)".to_owned(),
                        n if n == typed.len() => "Unstranded (Salmon)".to_owned(),
                        n => format!("{n} of {} samples unstranded (Salmon)", typed.len()),
                    },
                ]);
            }
        }
        if let (Some(reads), Some(median)) = (shown("reads"), quality.median_reads) {
            rows.push([
                "Reads per sample".to_owned(),
                reads.suggest.clone(),
                format!("Median {:.1} million", median / 1e6),
            ]);
        }
    }
    write!(
        text,
        "\n## As sequenced\n\nThe reads are used as they are: where they differ from the plan, the reads win.\n\n"
    )
    .expect("writing to a string cannot fail");
    let rows: Vec<Vec<String>> = rows.into_iter().map(Vec::from).collect();
    text.push_str(&markdown_table(&["", "As planned", "As sequenced"], &rows));
    if !design.compared.is_empty() {
        text.push('\n');
        for line in &design.compared {
            writeln!(text, "- {line}").expect("writing to a string cannot fail");
        }
    }
    if text == before {
        return Ok(());
    }
    write_atomic(&path, text.as_bytes()).context("cannot write design/design.md")
}

/// Read quality was measured: design.md's As sequenced gets its rows.
pub fn note_quality(project: &Path) -> Result<()> {
    let analysis = read(project)?;
    let Some(design) = analysis.design.as_deref() else {
        return Ok(());
    };
    let (Some(answers), Some(_)) = (&design.answers, &design.sequenced) else {
        return Ok(());
    };
    let quality = read_quality_facts(&analysis);
    write_as_sequenced(project, answers, design, quality.as_ref())
}

/// The day Make the Sheet ran.
pub fn today() -> String {
    super::record::today()
}

mod bench;
mod chip;

pub(crate) use bench::amount as bench_amount;

#[cfg(test)]
mod sentence_tests;
#[cfg(test)]
mod tests;
