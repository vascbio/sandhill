//! The sample sheet shown by the Guide and shared with the project's R session.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::Write as _;

use gpui_kit::*;
use sandhill_proto::{
    Call, GuidedStepId, Known, QuickCard, QuickColumn, QuickFactor, QuickRequest, QuickResult,
    RunStarted, SessionStatus,
};

use super::single_cell::{self, ReadSample};
use super::{Edit, Quick, factors, guided};
use crate::workbench::Workbench;

pub(super) const TABLE: &str = "samples";

pub(crate) enum SampleEdit {
    AddFactor,
    RenameFactor(String),
    AddLevel(String),
}

pub(super) fn available_factor_name(card: &QuickCard, name: &str) -> bool {
    !name.is_empty() && name != "." && factors(card).iter().all(|f| f.name != name)
}

pub(crate) fn sheet_factor_columns<'a>(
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
    pub(crate) fn label(&self) -> &'static str {
        match self {
            Self::AddFactor => "Add Factor",
            Self::RenameFactor(_) => "Rename Factor",
            Self::AddLevel(_) => "Add Level",
        }
    }

    pub(crate) fn target(&self) -> Option<&str> {
        match self {
            Self::AddFactor => None,
            Self::RenameFactor(factor) | Self::AddLevel(factor) => Some(factor),
        }
    }

    pub(crate) fn valid(&self, card: &QuickCard, name: &str) -> bool {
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
        }
    }

    pub(crate) fn into_edit(self, name: String) -> Edit {
        match self {
            Self::AddFactor => Edit::AddFactor(QuickFactor::from_pairs(name, Vec::new())),
            Self::RenameFactor(factor) => Edit::RenameFactor(factor, name),
            Self::AddLevel(factor) => Edit::AddLevel(factor, name),
        }
    }
}

pub(crate) fn assignments(factor: &QuickFactor) -> HashMap<&str, &str> {
    factor
        .assignments
        .iter()
        .filter(|(_, level)| !level.trim().is_empty())
        .map(|(sample, level)| (sample.as_str(), level.as_str()))
        .collect()
}

pub(crate) fn condition(quick: &Quick) -> Option<&QuickFactor> {
    let factors = factors(&quick.card);
    if single_cell::analysis(quick).is_some() {
        single_cell::sample_condition_factor(factors)
    } else {
        factors.first()
    }
}

pub(crate) fn summary<'a>(
    quick: &Quick,
    samples: impl ExactSizeIterator<Item = &'a str>,
) -> String {
    summary_text(samples, condition(quick))
}

fn summary_text<'a>(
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

fn table_code<'a>(
    samples: impl ExactSizeIterator<Item = &'a str> + Clone,
    factors: &[QuickFactor],
    read: &[ReadSample],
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
    let metrics = if read.is_empty() {
        &[][..]
    } else {
        for field in [|s: &ReadSample| s.cells, |s: &ReadSample| s.genes] {
            code.extend_from_slice(b", ");
            vector(&mut code, read.iter().map(field), |code, n| {
                write!(code, "{n}").expect("writing to a vector cannot fail");
            });
        }
        &["cells", "genes"][..]
    };

    // Give the fixed fields their names even if the imported sheet has a
    // factor called sample, cells or genes.
    let mut names = Vec::with_capacity(1 + metrics.len() + factors.len());
    names.push(Cow::Borrowed("sample"));
    names.extend(metrics.iter().copied().map(Cow::Borrowed));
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
            .chain(names[1 + metrics.len()..].iter().map(Cow::as_ref))
            .chain(metrics.iter().copied()),
        r_string,
    );
    code.extend_from_slice(b"))");
    Some(String::from_utf8(code).expect("R code is UTF-8"))
}

impl Workbench {
    pub(crate) fn guided_samples_session(&self) -> Option<&str> {
        let session = self.quick.as_ref()?.loaded_in.as_deref()?;
        (self.loose.id() == Some(session)
            || self
                .console_sessions
                .live
                .iter()
                .any(|info| info.id == session && info.status == SessionStatus::Running))
        .then_some(session)
    }

    pub(crate) fn guided_open_samples_table(&mut self, cx: &mut Context<Self>) {
        self.guided_sync_samples(true, cx);
    }

    pub(crate) fn quick_add_sheet_factor(
        &mut self,
        table: String,
        key: String,
        column: String,
        cx: &mut Context<Self>,
    ) {
        let (Some(daemon), Some(project), Some(quick)) =
            (self.daemon(), self.project.clone(), &mut self.quick)
        else {
            return;
        };
        let Some(session) = quick.loaded_in.clone() else {
            return;
        };
        if quick.busy.is_some()
            || quick.sc.sheet_loading
            || !available_factor_name(&quick.card, &column)
        {
            return;
        }
        quick.busy = Some("Reading the sample sheet...".into());
        quick.error = None;
        let generation = self.generation;
        let read = daemon.call::<QuickResult>(Call::QuickRun {
            session,
            project,
            request: QuickRequest::Pairs {
                table,
                key,
                value: column.clone(),
            },
            guided_step: None,
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let read = read.await;
            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                let Some(quick) = &mut this.quick else {
                    return;
                };
                quick.busy = None;
                match read {
                    Ok(result) if !result.pairs.is_empty() => this.quick_edit(
                        Edit::AddFactor(QuickFactor::from_pairs(column, result.pairs)),
                        cx,
                    ),
                    Ok(_) => {
                        this.guided_fail("The sample sheet has no values for this factor.", cx)
                    }
                    Err(err) => {
                        this.guided_fail(&format!("The sample sheet couldn't be read: {err:#}"), cx)
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    /// Updates the data frame without starting a kernel. A visible run, like
    /// the other Guide actions, refreshes Variables and any open Explorer.
    pub(super) fn guided_sync_samples(&mut self, open: bool, cx: &mut Context<Self>) {
        let (Some(daemon), Some(quick), Some(session)) =
            (self.daemon(), &self.quick, self.guided_samples_session())
        else {
            return;
        };
        let Some(analysis) = &quick.analysis else {
            return;
        };
        let factors = factors(&quick.card);
        let code = if single_cell::analysis(quick).is_some() {
            let Some(step) = guided::step(analysis, GuidedStepId::Samples) else {
                return;
            };
            let read = single_cell::read_samples(step);
            table_code(read.iter().map(|row| row.sample.as_str()), factors, &read)
        } else {
            let Some(samples) = self
                .guided_counts()
                .and_then(|table| table.samples.as_ref())
                .and_then(Known::usable)
            else {
                return;
            };
            table_code(samples.iter().map(String::as_str), factors, &[])
        };
        let Some(code) = code else {
            return;
        };
        let started = daemon.call_in_order::<RunStarted>(Call::Execute {
            session: session.to_owned(),
            code,
            cell: None,
            quiet: false,
            by: Some("Sandhill".into()),
        });
        let handle = self.window_handle;
        let generation = self.generation;
        let session = session.to_owned();
        cx.spawn(async move |this, cx| {
            let started = started.await;
            if started.is_ok() && !open {
                return;
            }
            cx.update_window(handle, |_, window, cx| {
                this.update(cx, |this, cx| {
                    if this.generation != generation
                        || this.guided_samples_session() != Some(&session)
                    {
                        return;
                    }
                    match started {
                        Ok(_) => this.quick_view_output(TABLE.into(), window, cx),
                        Err(err) => this.guided_fail(
                            &format!("The sample table couldn't be made: {err:#}"),
                            cx,
                        ),
                    }
                })
                .ok();
            })
            .ok();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{sheet_factor_columns, summary_text};
    use sandhill_proto::{Known, QuickCard, QuickColumn, QuickColumnKind, QuickFactor};

    use crate::quick::{Edit, apply, factors};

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
    fn adding_a_sheet_factor_keeps_the_current_factor_and_sample_assignments() {
        let mut card = QuickCard::default();
        let condition =
            QuickFactor::from_pairs("condition".into(), vec![("GBM_3".into(), "GBM".into())]);
        let sex = QuickFactor::from_pairs(
            "Sex".into(),
            vec![
                ("GBM_3".into(), "male".into()),
                ("GBM_4".into(), "female".into()),
            ],
        );
        apply(&mut card, None, Edit::AddFactor(condition.clone()));
        apply(&mut card, None, Edit::AddFactor(sex.clone()));
        apply(
            &mut card,
            None,
            Edit::AddFactor(QuickFactor::from_pairs("Sex".into(), Vec::new())),
        );
        assert_eq!(factors(&card), [condition, sex]);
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
}
