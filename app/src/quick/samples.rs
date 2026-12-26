//! Your samples (`app/src/quick/samples.rs`; `docs/design/your-samples-plan.md`):
//! the factors each sample is in, their levels and reference, the samples
//! kept, factors combined, and the sample sheet shared with the project's R
//! session. Its drawing is [`view`]; the guided analysis (`quick::guided`)
//! gives it the samples, their checks and what keeping one does.

#[path = "samples_view.rs"]
pub mod view;

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::Write as _;

use nsh_core::prelude::{Signal, signal};
use sandhill_proto::{
    GuidedLeftOut, GuidedStepId, QuickCard, QuickColumn, QuickFactor, QuickRequest,
};

use super::{Edit, Quick, factors};
use crate::workbench::Workbench;

/// The R variable Your samples shows the sample sheet as.
pub const TABLE: &str = "samples";

/// The panel open below the samples table.
#[derive(Clone, Debug)]
pub enum SampleEdit {
    AddFactor,
    RenameFactor(String),
    AddLevel(String),
    Levels(String),
    Combine(Vec<FactorChoice>),
    /// Samples just left out, waiting for an optional reason.
    Reason(Vec<String>),
    /// Fill from Names… for this factor (`Guide::fill` holds its rows).
    FillNames(String),
    /// Levels… with level `.1` of factor `.0` (named `.2`) renamed in its
    /// row (Q1361).
    RenameLevel(String, usize, String),
}

/// Why `name` can't be level `index` of `factor` (Juanjose, 2026-12-14,
/// Q1361): `Some(reason)`; `None` when it can. The level's own name is no
/// change and offers nothing (`LevelName::Same`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LevelName {
    New(String),
    Same,
    Refused(String),
}

pub fn level_name(factor: &QuickFactor, index: usize, name: &str) -> LevelName {
    let name = name.trim();
    if name.is_empty() {
        return LevelName::Refused("A level needs a name.".into());
    }
    if factor.levels.get(index).is_some_and(|l| l == name) {
        return LevelName::Same;
    }
    if factor
        .levels
        .iter()
        .enumerate()
        .any(|(at, level)| at != index && level == name)
    {
        return LevelName::Refused(format!(
            "{} already has a level called {name}.",
            factor.name
        ));
    }
    LevelName::New(name.to_string())
}

/// The rows picked in Your samples' table (Juanjose, 2026-12-14, Q1360
/// A): a level chosen on one of several picked rows sets them all.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SampleSelection {
    /// In the table's order.
    pub samples: Vec<String>,
    /// The row a Shift-click extends from: the last one clicked.
    pub anchor: Option<String>,
}

impl SampleSelection {
    pub fn has(&self, sample: &str) -> bool {
        self.samples.iter().any(|s| s == sample)
    }

    /// A click on `sample`'s row in a table of `order`: that row alone;
    /// with Shift the rows from the last one clicked to it; with ⌘ the
    /// row added or taken out (Shift and ⌘: the rows added).
    pub fn click(&self, order: &[String], sample: &str, shift: bool, cmd: bool) -> Self {
        let at = |name: &str| order.iter().position(|s| s == name);
        let Some(here) = at(sample) else {
            return self.clone();
        };
        let mut picked: Vec<String> = if shift {
            let from = self.anchor.as_deref().and_then(at).unwrap_or(here);
            let range = &order[from.min(here)..=from.max(here)];
            let mut picked = if cmd {
                self.samples.clone()
            } else {
                Vec::new()
            };
            picked.extend(range.iter().cloned());
            picked
        } else if cmd {
            let mut picked = self.samples.clone();
            if self.has(sample) {
                picked.retain(|s| s != sample);
            } else {
                picked.push(sample.to_string());
            }
            picked
        } else {
            vec![sample.to_string()]
        };
        picked.sort_by_key(|s| at(s));
        picked.dedup();
        let anchor = if shift {
            self.anchor.clone().filter(|a| at(a).is_some())
        } else {
            None
        }
        .or_else(|| Some(sample.to_string()));
        Self {
            samples: picked,
            anchor,
        }
    }

    /// The samples a level chosen on `sample`'s row sets: every picked
    /// one when it is one of several, else it alone.
    pub fn targets(&self, sample: &str) -> Vec<String> {
        if self.samples.len() > 1 && self.has(sample) {
            self.samples.clone()
        } else {
            vec![sample.to_string()]
        }
    }
}

/// A factor's column dragged in the header (Q1362): from column `from`,
/// landing at `to`, the pointer having started at `start` (page x).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColumnDrag {
    pub from: usize,
    pub to: usize,
    pub start: f32,
}

/// Where a column dragged from `from` by `dx` lands, given each factor
/// column's `(x, width)` in the header: the column under its middle, no
/// further left than `first` (a column the first can't leave holds it).
pub fn landing(cells: &[(f32, f32)], from: usize, dx: f32, first: usize) -> usize {
    let Some(&(x, w)) = cells.get(from) else {
        return from;
    };
    let middle = x + w / 2.0 + dx;
    let at = cells
        .iter()
        .position(|&(x, w)| middle < x + w)
        .unwrap_or(cells.len().saturating_sub(1));
    at.max(first)
}

/// Fill from Names…' rows as edited (Q1360 B): nothing changes the card
/// until Apply.
#[derive(Clone, PartialEq)]
pub struct FillNames {
    pub factor: String,
    /// The parts of the names that make groups, and the one shown.
    pub parts: Vec<super::name_fill::Part>,
    pub part: usize,
    pub rows: Vec<FillRow>,
}

/// A row: names containing `text` get `level`, unless it is dropped.
#[derive(Clone, Copy, PartialEq)]
pub struct FillRow {
    pub text: Signal<String>,
    pub level: Signal<String>,
    pub dropped: Signal<bool>,
}

impl FillNames {
    /// The panel for `factor` over `names`, the first part shown; its
    /// fields' signals made with `make` (under the window's owner).
    pub fn new(factor: String, names: &[&str], make: impl Fn(&str) -> Signal<String>) -> Self {
        let parts = super::name_fill::propose(names);
        let mut fill = FillNames {
            factor,
            parts,
            part: 0,
            rows: Vec::new(),
        };
        fill.show(0, make);
        fill
    }

    /// Shows part `part`'s rows.
    pub fn show(&mut self, part: usize, make: impl Fn(&str) -> Signal<String>) {
        self.part = part;
        self.rows = self
            .parts
            .get(part)
            .map(|p| {
                p.rows
                    .iter()
                    .map(|row| FillRow {
                        text: make(&row.text),
                        level: make(&row.level),
                        dropped: signal(false),
                    })
                    .collect()
            })
            .unwrap_or_default();
    }

    /// The rows as edited, one for each (tracked): a dropped row matches
    /// nothing.
    pub fn rows_all(&self) -> Vec<super::name_fill::Row> {
        self.rows
            .iter()
            .map(|row| {
                if row.dropped.get() {
                    super::name_fill::Row {
                        text: String::new(),
                        level: String::new(),
                    }
                } else {
                    super::name_fill::Row {
                        text: row.text.get(),
                        level: row.level.get(),
                    }
                }
            })
            .collect()
    }
}

pub fn available_factor_name(card: &QuickCard, name: &str) -> bool {
    !name.is_empty() && name != "." && factors(card).iter().all(|f| f.name != name)
}

#[derive(Clone, Debug)]
pub struct SheetColumn {
    pub table: String,
    pub key: String,
    pub name: String,
}

#[derive(Clone, Debug)]
pub enum FactorPart {
    Existing(String),
    Sheet(SheetColumn, Option<QuickFactor>),
}

#[derive(Clone, Debug)]
pub struct FactorChoice {
    pub part: FactorPart,
    pub selected: bool,
}

impl FactorChoice {
    pub fn name(&self) -> &str {
        match &self.part {
            FactorPart::Existing(name) => name,
            FactorPart::Sheet(column, _) => &column.name,
        }
    }
}

/// Combine Factors…'s ticks: every factor, then each sample sheet column
/// that could be one.
pub fn factor_choices(quick: &Quick) -> Vec<FactorChoice> {
    let mut choices: Vec<_> = factors(&quick.card)
        .iter()
        .map(|factor| FactorChoice {
            part: FactorPart::Existing(factor.name.clone()),
            selected: false,
        })
        .collect();
    for (sheet, key) in super::sheet_columns(quick) {
        for name in sheet_factor_columns(&sheet.columns, &key, &quick.card) {
            choices.push(FactorChoice {
                part: FactorPart::Sheet(
                    SheetColumn {
                        table: sheet.name.clone(),
                        key: key.clone(),
                        name: name.to_owned(),
                    },
                    None,
                ),
                selected: false,
            });
        }
    }
    choices
}

pub fn combined_factor(card: &QuickCard, choices: &[FactorChoice]) -> Option<QuickFactor> {
    let parts = choices
        .iter()
        .filter(|choice| choice.selected)
        .map(|choice| match &choice.part {
            FactorPart::Existing(name) => factors(card).iter().find(|factor| factor.name == *name),
            FactorPart::Sheet(_, factor) => factor.as_ref(),
        })
        .collect::<Option<Vec<_>>>()?;
    QuickFactor::combine(&parts)
}

/// The samples left out in Your samples, with their reasons.
pub fn left_out(quick: &Quick) -> &[GuidedLeftOut] {
    quick
        .analysis
        .as_ref()
        .and_then(|analysis| {
            analysis
                .steps
                .iter()
                .find(|step| step.id == GuidedStepId::Samples)
        })
        .map_or(&[], |step| step.left_out.as_slice())
}

/// The sheet's columns + Factor offers: varying, not the sample key or an
/// ID, and not already a factor.
pub fn sheet_factor_columns<'a>(
    columns: &'a [QuickColumn],
    key: &str,
    card: &QuickCard,
) -> impl Iterator<Item = &'a str> {
    columns.iter().filter_map(move |column| {
        let name = column.name.as_str();
        (column.distinct > 1
            && name != key
            && !name.eq_ignore_ascii_case("sample")
            && !name.eq_ignore_ascii_case("GSM")
            && available_factor_name(card, name))
        .then_some(name)
    })
}

impl SampleEdit {
    /// The name field's button, for the panels that type a name.
    pub fn label(&self) -> Option<&'static str> {
        Some(match self {
            Self::AddFactor => "Add Factor",
            Self::RenameFactor(_) => "Rename Factor",
            Self::AddLevel(_) => "Add Level",
            Self::RenameLevel(..) => "Rename",
            _ => return None,
        })
    }

    pub fn valid(&self, card: &QuickCard, name: &str) -> bool {
        match self {
            Self::AddFactor => available_factor_name(card, name),
            Self::RenameFactor(factor) => {
                available_factor_name(card, name) && factors(card).iter().any(|f| f.name == *factor)
            }
            Self::AddLevel(factor) => {
                !name.is_empty()
                    && factors(card)
                        .iter()
                        .find(|f| f.name == *factor)
                        .is_some_and(|f| f.levels.iter().all(|level| level != name))
            }
            _ => false,
        }
    }

    pub fn into_edit(self, name: String) -> Option<Edit> {
        Some(match self {
            Self::AddFactor => Edit::AddFactor(QuickFactor::from_pairs(name, Vec::new())),
            Self::RenameFactor(factor) => Edit::RenameFactor(factor, name),
            Self::AddLevel(factor) => Edit::AddLevel(factor, name),
            _ => return None,
        })
    }
}

pub fn assignments(factor: &QuickFactor) -> HashMap<&str, &str> {
    factor
        .assignments
        .iter()
        .filter(|(_, level)| !level.trim().is_empty())
        .map(|(sample, level)| (sample.as_str(), level.as_str()))
        .collect()
}

pub fn level_counts<'a, 'b>(
    factor: &'a QuickFactor,
    samples: impl Iterator<Item = &'b str>,
) -> HashMap<&'a str, usize> {
    let assigned = assignments(factor);
    let mut counts = HashMap::new();
    for sample in samples {
        if let Some(&level) = assigned.get(sample) {
            *counts.entry(level).or_default() += 1;
        }
    }
    counts
}

/// "18 samples · 2 conditions (No treatment 9, Mechanical strain 9)".
pub fn summary_text<'a>(
    samples: impl ExactSizeIterator<Item = &'a str>,
    condition: Option<&QuickFactor>,
) -> String {
    let n = samples.len();
    let mut summary = format!("{n} {}", if n == 1 { "sample" } else { "samples" });
    if let Some(condition) = condition {
        let assigned = assignments(condition);
        let mut counts = HashMap::new();
        for level in samples.filter_map(|sample| assigned.get(sample)) {
            *counts.entry(*level).or_insert(0) += 1;
        }
        let sizes = condition
            .levels
            .iter()
            .filter_map(|level| Some((level, counts.get(level.as_str())?)));
        let k = sizes.clone().count();
        if k > 0 {
            let noun = if k == 1 { "condition" } else { "conditions" };
            write!(summary, " · {k} {noun} (").expect("writing to a string cannot fail");
            for (ix, (level, count)) in sizes.enumerate() {
                if ix > 0 {
                    summary.push_str(", ");
                }
                write!(summary, "{level} {count}").expect("writing to a string cannot fail");
            }
            summary.push(')');
        }
    }
    summary
}

/// Like Quick Run's R string literals, JSON string quoting handles quotes,
/// backslashes and newlines without treating a sample's name as R code.
fn r_string(code: &mut Vec<u8>, text: &str) {
    serde_json::to_writer(code, text).expect("a string always serializes");
}

fn vector<T>(code: &mut Vec<u8>, values: impl Iterator<Item = T>, push: impl Fn(&mut Vec<u8>, T)) {
    code.extend_from_slice(b"base::c(");
    for (ix, value) in values.enumerate() {
        if ix > 0 {
            code.extend_from_slice(b", ");
        }
        push(code, value);
    }
    code.push(b')');
}

/// The R code that makes `samples`: a column per factor (with its levels
/// in order) and, for single-cell, each sample's cells and genes.
pub fn table_code<'a>(
    samples: impl ExactSizeIterator<Item = &'a str> + Clone,
    factors: &[QuickFactor],
    metrics: &[(u64, u64)],
) -> Option<String> {
    if samples.len() == 0 {
        return None;
    }
    let mut code = b"samples <- base::list2DF(base::structure(base::list(".to_vec();
    vector(&mut code, samples.clone(), r_string);
    for factor in factors {
        let assigned = assignments(factor);
        code.extend_from_slice(b", base::factor(");
        vector(&mut code, samples.clone(), |code, sample| {
            if let Some(level) = assigned.get(sample) {
                r_string(code, level);
            } else {
                code.extend_from_slice(b"NA_character_");
            }
        });
        code.extend_from_slice(b", levels = ");
        vector(
            &mut code,
            factor.levels.iter().map(String::as_str),
            r_string,
        );
        code.push(b')');
    }
    let names_of_metrics = if metrics.is_empty() {
        &[][..]
    } else {
        for field in [|m: &(u64, u64)| m.0, |m: &(u64, u64)| m.1] {
            code.extend_from_slice(b", ");
            vector(&mut code, metrics.iter().map(field), |code, n| {
                write!(code, "{n}").expect("writing to a vector cannot fail");
            });
        }
        &["cells", "genes"][..]
    };
    // Give the fixed fields their names even if the imported sheet has a
    // factor called sample, cells or genes.
    let mut names = Vec::with_capacity(1 + names_of_metrics.len() + factors.len());
    names.push(Cow::Borrowed("sample"));
    names.extend(names_of_metrics.iter().copied().map(Cow::Borrowed));
    for factor in factors {
        let mut name = Cow::Borrowed(factor.name.as_str());
        let mut suffix = 2;
        while names.contains(&name) {
            name = Cow::Owned(format!("{}_{suffix}", factor.name));
            suffix += 1;
        }
        names.push(name);
    }
    code.extend_from_slice(b"), names = ");
    vector(
        &mut code,
        std::iter::once("sample")
            .chain(names[1 + names_of_metrics.len()..].iter().map(Cow::as_ref))
            .chain(names_of_metrics.iter().copied()),
        r_string,
    );
    code.extend_from_slice(b"))");
    Some(String::from_utf8(code).expect("R code is UTF-8"))
}

impl Workbench {
    /// Opens a panel below the samples table, finishing a reason first.
    pub fn show_sample_edit(
        &self,
        edit: SampleEdit,
        finish_reason: impl FnOnce(Vec<String>, String),
    ) {
        self.quick_finish_sample_reason(finish_reason);
        let start = match &edit {
            SampleEdit::RenameFactor(name) | SampleEdit::RenameLevel(_, _, name) => name.clone(),
            _ => String::new(),
        };
        self.update_quick(|q| {
            if let Some(inputs) = q.inputs {
                if matches!(edit, SampleEdit::Reason(_)) {
                    inputs.reason.set(String::new());
                } else if edit.label().is_some() {
                    inputs.factor.set(start);
                }
            }
            q.sample_edit = Some(edit);
        });
    }

    /// Closes a Reason panel, handing its samples and the reason typed (if
    /// any) to `save`.
    pub fn quick_finish_sample_reason(&self, save: impl FnOnce(Vec<String>, String)) {
        let reason = self.with_quick_untracked(|q| match &q.sample_edit {
            Some(SampleEdit::Reason(samples)) => Some((
                samples.clone(),
                q.inputs
                    .map(|i| i.reason.get_untracked())
                    .unwrap_or_default(),
            )),
            _ => None,
        });
        let Some(Some((samples, reason))) = reason else {
            return;
        };
        self.update_quick(|q| q.sample_edit = None);
        let reason = reason.trim().to_owned();
        if !reason.is_empty() {
            save(samples, reason);
        }
    }

    /// + Factor → a sample sheet column: its values become a factor.
    pub fn quick_add_sheet_factor(&self, table: String, key: String, column: String) {
        self.quick_read_sheet_factor(
            SheetColumn {
                table,
                key,
                name: column,
            },
            |wb, factor| wb.quick_edit(Edit::AddFactor(factor)),
        );
    }

    /// A Combine Factors… tick; a sheet column's values are read the first
    /// time it is ticked.
    pub fn quick_toggle_combine_factor(&self, index: usize, selected: bool) {
        let read = self
            .with_quick_untracked(|q| match &q.sample_edit {
                Some(SampleEdit::Combine(choices)) => match choices.get(index) {
                    Some(FactorChoice {
                        part: FactorPart::Sheet(column, None),
                        ..
                    }) if selected => Some(column.clone()),
                    _ => None,
                },
                _ => None,
            })
            .flatten();
        if let Some(column) = read {
            self.quick_read_sheet_factor(column, move |wb, factor| {
                wb.update_quick(|q| {
                    if let Some(SampleEdit::Combine(choices)) = &mut q.sample_edit
                        && let Some(choice) = choices.get_mut(index)
                        && let FactorPart::Sheet(_, cached) = &mut choice.part
                    {
                        *cached = Some(factor);
                        choice.selected = true;
                    }
                });
            });
            return;
        }
        self.update_quick(|q| {
            if let Some(SampleEdit::Combine(choices)) = &mut q.sample_edit
                && let Some(choice) = choices.get_mut(index)
            {
                choice.selected = selected;
            }
        });
    }

    /// Combine Factors…'s Add Factor: the combined factor joins the others,
    /// which stay.
    pub fn quick_add_combined_factor(&self) {
        let mut choices = None;
        self.update_quick(|q| {
            if let Some(SampleEdit::Combine(c)) = q.sample_edit.take() {
                choices = Some(c);
            }
        });
        if let Some(choices) = choices {
            self.quick_edit(Edit::CombineFactors(choices));
        }
    }

    fn quick_read_sheet_factor(
        &self,
        SheetColumn { table, key, name }: SheetColumn,
        done: impl FnOnce(&Workbench, QuickFactor) + 'static,
    ) {
        let ok = self
            .with_quick_untracked(|q| q.busy.is_none() && available_factor_name(&q.card, &name))
            .unwrap_or(false);
        if !ok {
            return;
        }
        self.quick_run(
            "Reading the sample sheet...",
            vec![QuickRequest::Pairs {
                table,
                key,
                value: name.clone(),
            }],
            move |wb, _, results| match results.into_iter().next() {
                Some(result) if !result.pairs.is_empty() => {
                    done(wb, QuickFactor::from_pairs(name, result.pairs));
                }
                _ => wb.quick_fail("The sample sheet has no values for this factor."),
            },
        );
    }

    /// Makes `samples` in the project's R session from the samples and
    /// their factors, without starting a kernel; `open` shows it in the
    /// Data Explorer (Open as Table), also in Variables.
    pub fn guided_sync_samples(&self, open: bool) {
        let Some(daemon) = self.daemon() else { return };
        // The table is R code; a Python analysis's session is Python.
        if self.guide_is_python() {
            return;
        }
        let made = self
            .with_quick_untracked(|q| {
                let session = q.loaded_in.clone()?;
                let analysis = q.analysis.as_ref()?;
                let factors = factors(&q.card);
                let code = if analysis.kind == sandhill_proto::GuidedKind::SingleCell {
                    let step = analysis
                        .steps
                        .iter()
                        .find(|step| step.id == GuidedStepId::Samples)?;
                    let read = super::single_cell::read_samples(step);
                    let metrics: Vec<_> = read.iter().map(|r| (r.cells, r.genes)).collect();
                    table_code(read.iter().map(|r| r.sample.as_str()), factors, &metrics)
                } else {
                    let samples = super::guided::counts_table(q)?
                        .samples
                        .as_ref()
                        .and_then(sandhill_proto::Known::usable)?;
                    table_code(samples.iter().map(String::as_str), factors, &[])
                }?;
                Some((session, code))
            })
            .flatten();
        let Some((session, code)) = made else { return };
        let started =
            daemon.call_in_order::<sandhill_proto::RunStarted>(sandhill_proto::Call::Execute {
                session,
                code,
                cell: None,
                quiet: false,
                by: Some("Sandhill".into()),
                quarto_text: None,
                chunk_lines: None,
            });
        let wb = self.clone();
        self.task(async move {
            match started.await {
                Ok(_) if open => wb.quick_view_output(TABLE.into()),
                Ok(_) => {}
                Err(err) => {
                    let why = super::plain_error(&err);
                    wb.quick_fail(&format!("The sample table couldn't be made: {why}"));
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{
        FactorChoice, FactorPart, SampleSelection, SheetColumn, combined_factor, landing,
        level_counts, sheet_factor_columns, summary_text, table_code,
    };
    use sandhill_proto::{Known, QuickCard, QuickColumn, QuickColumnKind, QuickFactor};

    use crate::quick::{Edit, apply, factors};

    fn names(n: usize) -> Vec<String> {
        (1..=n).map(|i| format!("S{i}")).collect()
    }

    /// Q1360 A: a click picks a row alone, Shift the rows from the last one
    /// clicked, ⌘ adds or takes out one, Shift and ⌘ add the rows.
    #[test]
    fn clicks_pick_a_row_a_range_or_one_more() {
        let order = names(8);
        let one = SampleSelection::default().click(&order, "S3", false, false);
        assert_eq!(one.samples, ["S3"]);
        let range = one.click(&order, "S6", true, false);
        assert_eq!(range.samples, ["S3", "S4", "S5", "S6"]);
        // Upwards from the same row, the range replaces the last one.
        assert_eq!(
            range.click(&order, "S1", true, false).samples,
            ["S1", "S2", "S3"]
        );
        let less = range.click(&order, "S5", false, true);
        assert_eq!(less.samples, ["S3", "S4", "S6"]);
        let more = less.click(&order, "S8", false, true);
        assert_eq!(more.samples, ["S3", "S4", "S6", "S8"]);
        // ⌘ and Shift: from S8, the rows to S7 added.
        assert_eq!(
            more.click(&order, "S7", true, true).samples,
            ["S3", "S4", "S6", "S7", "S8"]
        );
        assert_eq!(more.click(&order, "S2", false, false).samples, ["S2"]);
        // A name not in the table changes nothing.
        assert_eq!(more.click(&order, "S9", false, false), more);
    }

    /// Q1362: a dragged column lands at the column under its middle,
    /// never left of a first factor that can't move.
    #[test]
    fn a_dragged_column_lands_under_its_middle() {
        let cells = [(0.0, 100.0), (100.0, 100.0), (200.0, 100.0), (300.0, 100.0)];
        assert_eq!(landing(&cells, 1, 0.0, 0), 1);
        assert_eq!(landing(&cells, 1, -60.0, 0), 0);
        assert_eq!(landing(&cells, 1, -40.0, 0), 1);
        assert_eq!(landing(&cells, 1, 160.0, 0), 3);
        assert_eq!(landing(&cells, 1, 900.0, 0), 3);
        assert_eq!(landing(&cells, 2, -250.0, 1), 1, "the first can't be left");
        assert_eq!(landing(&cells, 7, 10.0, 0), 7);
    }

    /// A level chosen on a picked row sets every picked row; on any other
    /// row, that row alone.
    #[test]
    fn a_level_sets_the_picked_rows_or_the_row_alone() {
        let order = names(5);
        let picked = SampleSelection::default()
            .click(&order, "S2", false, false)
            .click(&order, "S4", true, false);
        assert_eq!(picked.targets("S3"), ["S2", "S3", "S4"]);
        assert_eq!(picked.targets("S5"), ["S5"]);
        let alone = SampleSelection::default().click(&order, "S2", false, false);
        assert_eq!(alone.targets("S2"), ["S2"]);
    }

    #[test]
    fn offers_varying_sheet_columns_that_are_not_ids_or_existing_factors() {
        let columns = [
            ("sample", 13),
            ("GSM", 13),
            ("barcode", 13),
            ("Sex", 2),
            ("cell type", 1),
            ("source name", 3),
            ("tissue source", 4),
            ("condition", 3),
            ("empty", 0),
        ]
        .map(|(name, distinct)| QuickColumn {
            name: name.into(),
            kind: QuickColumnKind::Text,
            missing: 0,
            distinct,
            whole: false,
            min: None,
            max: None,
            examples: Vec::new(),
            patterns: Default::default(),
        });
        let card = QuickCard {
            factors: Some(Known::told(vec![QuickFactor::from_pairs(
                "condition".into(),
                Vec::new(),
            )])),
            ..QuickCard::default()
        };
        assert_eq!(
            sheet_factor_columns(&columns, "barcode", &card).collect::<Vec<_>>(),
            ["Sex", "source name", "tissue source"],
        );
    }

    #[test]
    fn choosing_a_reference_moves_it_first_without_shuffling_other_levels() {
        let assignments = vec![("s1".into(), "treated".into())];
        let factor = QuickFactor {
            name: "condition".into(),
            levels: ["control", "mild", "treated", "unused"]
                .map(str::to_owned)
                .to_vec(),
            assignments: assignments.clone(),
        };
        let mut card = QuickCard {
            factors: Some(Known::told(vec![factor])),
            ..QuickCard::default()
        };
        apply(&mut card, None, Edit::ReferenceLevel("condition".into(), 2));
        assert_eq!(
            factors(&card)[0].levels,
            ["treated", "control", "mild", "unused"]
        );
        apply(&mut card, None, Edit::MoveLevel("condition".into(), 3, 2));
        assert_eq!(
            factors(&card)[0].levels,
            ["treated", "control", "unused", "mild"]
        );
        apply(&mut card, None, Edit::MoveLevel("condition".into(), 0, 1));
        assert_eq!(
            factors(&card)[0].levels,
            ["control", "treated", "unused", "mild"]
        );
        assert_eq!(factors(&card)[0].assignments, assignments);
    }

    #[test]
    fn adding_the_previewed_combination_keeps_existing_factors_and_uses_sheet_values() {
        let genotype = QuickFactor::from_pairs(
            "genotype".into(),
            [("s1", "WT"), ("s2", "mutant"), ("s3", "WT"), ("s4", "WT")]
                .map(|(sample, value)| (sample.into(), value.into()))
                .to_vec(),
        );
        let treatment = QuickFactor::from_pairs(
            "treatment".into(),
            [("s1", "untreated"), ("s2", "drug"), ("s3", "untreated")]
                .map(|(sample, value)| (sample.into(), value.into()))
                .to_vec(),
        );
        let mut card = QuickCard {
            factors: Some(Known::told(vec![genotype.clone()])),
            ..QuickCard::default()
        };
        let choices = vec![
            FactorChoice {
                part: FactorPart::Existing("genotype".into()),
                selected: true,
            },
            FactorChoice {
                part: FactorPart::Sheet(
                    SheetColumn {
                        table: "sheet".into(),
                        key: "sample".into(),
                        name: "treatment".into(),
                    },
                    Some(treatment),
                ),
                selected: true,
            },
        ];
        assert!(combined_factor(&card, &choices[..1]).is_none());
        let preview = combined_factor(&card, &choices).unwrap();
        assert_eq!(preview.name, "genotype / treatment");
        assert_eq!(preview.levels, ["WT / untreated", "mutant / drug"]);
        assert_eq!(preview.assignments.len(), 3);
        let counts = level_counts(&preview, ["s1", "s2", "s3", "s4"].into_iter());
        assert_eq!((counts["WT / untreated"], counts["mutant / drug"]), (2, 1));
        apply(&mut card, None, Edit::CombineFactors(choices));
        assert_eq!(factors(&card), [genotype, preview]);
    }

    #[test]
    fn sample_summary_counts_only_assigned_samples_in_the_step() {
        let factor = QuickFactor {
            name: "condition".into(),
            levels: ["ctrl", "stim", "unused"].map(str::to_owned).to_vec(),
            assignments: [
                ("s1", "ctrl"),
                ("s2", "stim"),
                ("s3", "ctrl"),
                ("other", "unused"),
            ]
            .map(|(sample, level)| (sample.into(), level.into()))
            .to_vec(),
        };
        assert_eq!(
            summary_text(["s2", "s1", "s3", "s4"].into_iter(), Some(&factor)),
            "4 samples · 2 conditions (ctrl 2, stim 1)"
        );
        assert_eq!(
            summary_text(["s1"].into_iter(), Some(&factor)),
            "1 sample · 1 condition (ctrl 1)"
        );
        assert_eq!(summary_text(["s4"].into_iter(), Some(&factor)), "1 sample");
        assert_eq!(summary_text(["s1", "s2"].into_iter(), None), "2 samples");
    }

    #[test]
    fn the_sample_table_code_quotes_names_and_keeps_level_order() {
        let factor = QuickFactor {
            name: "sample".into(),
            levels: ["b\"q", "a"].map(str::to_owned).to_vec(),
            assignments: vec![("s1".into(), "a".into())],
        };
        let code = table_code(["s1", "s2"].into_iter(), &[factor], &[(10, 20), (30, 40)]).unwrap();
        assert_eq!(
            code,
            "samples <- base::list2DF(base::structure(base::list(base::c(\"s1\", \"s2\"), \
             base::factor(base::c(\"a\", NA_character_), levels = base::c(\"b\\\"q\", \"a\")), \
             base::c(10, 30), base::c(20, 40)), names = base::c(\"sample\", \"sample_2\", \
             \"cells\", \"genes\")))"
        );
        assert!(table_code([].into_iter(), &[], &[]).is_none());
    }
}
