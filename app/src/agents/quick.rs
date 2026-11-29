//! Explore a Table's AI helper (`app/src/agents/quick.rs`): the agent's
//! Explore tools (the session's state, suggested facts, making a plot),
//! the card's suggestions and Accept. An AI suggestion takes a click
//! before a plot uses it (`docs/decisions/window.md`). Explore
//! conversations start with the session's tables as @ chips
//! (`docs/decisions/agents.md`, Juanjose, 2026-11-19).

use anyhow::Context as _;
use sandhill_proto::{
    AppRequest, Call, Known, QuickAgentTool, QuickCard, QuickFrom, QuickMake, QuickSuggestion,
    QuickTable, QuickTableKind,
};
use serde_json::{Value, json};

use crate::quick::{
    Quick, from_label, ids_label, kind_label, missing, plot_label, plots_for, values_label,
};
use crate::workbench::Workbench;

/// An explored session's tables, as the new conversation's @ chips, as
/// today's app (`app/src/agents/quick.rs`): the table files at the top of
/// the session's folder when it first loads, then each table added to it
/// (docs/decisions/agents.md, Juanjose, 2026-11-19; guided analyses too,
/// 2026-11-21). They are ordinary chips the user can remove, and messages
/// still carry only what the box holds.
pub fn seed_explore_files(wb: &Workbench) {
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let listed = daemon.call::<Vec<sandhill_proto::DirEntry>>(Call::ListDir {
        path: project,
        sizes: false,
        marks: false,
    });
    let wb = wb.clone();
    wb.clone().task(async move {
        match listed.await {
            Ok(entries) => {
                let mut files: Vec<String> = entries
                    .into_iter()
                    .filter(|e| {
                        e.kind == sandhill_proto::EntryKind::File && crate::quick::is_table(&e.name)
                    })
                    .map(|e| e.name)
                    .collect();
                files.sort_unstable();
                add_explore_files(&wb, files);
            }
            Err(err) => wb.agents.problem.set(Some(format!(
                "The session's tables couldn't be listed: {err:#}"
            ))),
        }
    });
}

/// Tables added to an explored session join the new conversation's chips.
pub fn add_explore_files(wb: &Workbench, files: Vec<String>) {
    if wb.with_quick_untracked(|_| ()).is_none() || files.is_empty() {
        return;
    }
    wb.agents.drafts.update(|all| {
        let draft = all.entry(None).or_default();
        for file in files {
            let chip = super::composer::Mention::file(&file).item;
            if !draft
                .refs
                .iter()
                .any(|item| super::composer::same_ref(item, &chip))
            {
                draft.refs.push(chip);
            }
        }
    });
}

/// The agent's Explore tools, for the project's session.
pub fn on_quick_request(wb: &Workbench, tool: QuickAgentTool, request: AppRequest) {
    let Some(daemon) = wb.daemon() else { return };
    let id = request.id;
    let outcome = (|| -> anyhow::Result<Value> {
        let quick = wb
            .with_quick_untracked(Quick::clone)
            .context("Open this session in Explore a Table first.")?;
        match tool {
            QuickAgentTool::State => Ok(with_clusters(state(&quick), &quick, wb)),
            QuickAgentTool::Suggest => {
                anyhow::ensure!(
                    quick.card_read,
                    "Wait for the Explore card to finish loading."
                );
                let mut input = serde_json::from_value::<QuickSuggestion>(request.params)
                    .context("The suggestion does not match the Explore card's facts.")?;
                let name = input.table.clone().or(quick.shown.clone());
                let table = name
                    .as_deref()
                    .and_then(|name| quick.tables.iter().find(|table| table.name == name))
                    .cloned();
                anyhow::ensure!(
                    input.table.is_none() || table.is_some(),
                    "No loaded table has that name. Use a table name from quick_state."
                );
                let names = input.cluster_names.take();
                let mut reply = Suggested::default();
                wb.update_quick(|q| reply = suggest(&mut q.card, table.as_ref(), input));
                // A single-cell analysis's cluster names wait in the Guide
                // for Use.
                if let Some(names) = names {
                    let kind = quick.analysis.as_ref().map(|a| a.kind);
                    let clusters = crate::quick::single_cell::analysis(&quick)
                        .map(crate::quick::single_cell::clusters)
                        .unwrap_or_default();
                    let mut accepted = Vec::new();
                    for mut name in names {
                        match crate::quick::single_cell::validate_suggestion(kind, &clusters, &name)
                        {
                            Ok(()) => {
                                name.name = name.name.trim().to_owned();
                                accepted.push(name);
                            }
                            Err(reason) => reply.skipped.push(json!({
                                "fact": "cluster_names", "cluster": name.cluster, "reason": reason,
                            })),
                        }
                    }
                    if !accepted.is_empty() {
                        wb.guide.sc.update(|sc| {
                            for name in accepted {
                                sc.suggestions.insert(name.cluster.clone(), name);
                            }
                        });
                        reply.set.push("cluster_names");
                    }
                }
                Ok(reply.into_json())
            }
            QuickAgentTool::Make => {
                let input = serde_json::from_value::<QuickMake>(request.params)
                    .context("Choose a plot name listed by quick_state.")?;
                wb.quick_run_plot(
                    input.plot,
                    input.table.as_deref(),
                    input.gene.as_deref().unwrap_or_default(),
                    Some(id),
                )?;
                Ok(Value::Null)
            }
        }
    })();
    let (result, error) = match outcome {
        Ok(_) if tool == QuickAgentTool::Make => return, // The template answers when it finishes.
        Ok(result)
            if tool == QuickAgentTool::Suggest
                && result["set"]
                    .as_array()
                    .is_some_and(|set| set.iter().any(|field| field != "cluster_names")) =>
        {
            wb.quick_save_card_answer(Some((id, result)));
            return;
        }
        Ok(result) => (Some(result), None),
        Err(err) => (None, Some(format!("{err:#}"))),
    };
    daemon.fire(Call::Answer { id, result, error });
}

/// Accept or Accept All on the card's suggestions.
pub fn quick_accept(wb: &Workbench, pick: Option<(Option<String>, &'static str)>) {
    let mut changed = false;
    wb.update_quick(|quick| {
        changed = accept(
            &mut quick.card,
            pick.as_ref()
                .map(|(table, field)| (table.as_deref(), *field)),
        )
    });
    if changed {
        wb.quick_save_card();
    }
}

fn state(quick: &Quick) -> Value {
    let card = &quick.card;
    let templates: Vec<_> = quick
        .tables
        .iter()
        .filter_map(|table| {
            let known = card.tables.iter().find(|known| known.name == table.name)?;
            let kind = known
                .kind
                .usable()
                .copied()
                .unwrap_or(QuickTableKind::Unknown);
            let plots: Vec<_> = plots_for(kind)
                .iter()
                .map(|&plot| {
                    json!({
                        "plot": plot,
                        "name": plot_label(plot),
                        "missing": missing(known, plot, ""),
                    })
                })
                .collect();
            Some(json!({"table": table.name, "plots": plots}))
        })
        .collect();
    let state = json!({
        "card": {
            "tables": card.tables,
            "organism": card.organism,
            "comparison": card.comparison,
            "factors": card.factors,
            "cutoffs": {
                "value": card.cutoffs,
                "from": if card.cutoffs == Default::default() { "default" } else { "told" },
            },
        },
        "tables": quick.tables,
        "shown": quick.shown,
        "templates": templates,
        "busy": quick.busy,
        "ready": quick.card_read && quick.loaded_in.is_some() && quick.busy.is_none(),
        "error": quick.error,
    });
    state
}

/// A single-cell analysis's clusters join the state: their cells, top
/// markers and the name typed so far.
fn with_clusters(mut state: Value, quick: &Quick, wb: &Workbench) -> Value {
    if let Some(analysis) = crate::quick::single_cell::analysis(quick) {
        let names = wb.guide.sc.with_untracked(|sc| sc.names.clone());
        state["clusters"] = Value::Array(
            crate::quick::single_cell::clusters(analysis)
                .into_iter()
                .map(|cluster| {
                    let label = names
                        .get(&cluster.cluster)
                        .map(|field| field.label())
                        .filter(|label| !label.is_empty());
                    json!({"cluster": cluster.cluster, "cells": cluster.cells, "top_markers": cluster.genes, "name": label})
                })
                .collect(),
        );
    }
    state
}

#[derive(Default)]
struct Suggested {
    set: Vec<&'static str>,
    skipped: Vec<Value>,
}

impl Suggested {
    fn into_json(self) -> Value {
        json!({"set": self.set, "skipped": self.skipped})
    }

    fn skip(&mut self, fact: &'static str, reason: &'static str) {
        self.skipped.push(json!({"fact": fact, "reason": reason}));
    }

    fn set<T>(
        &mut self,
        field: &'static str,
        slot: &mut Option<Known<T>>,
        value: Option<T>,
        check: impl FnOnce(&T) -> bool,
        invalid: &'static str,
    ) -> bool {
        let Some(value) = value else { return false };
        if let Some(known) = slot.as_ref().filter(|k| k.usable().is_some()) {
            self.skip(field, from_label(known.from));
        } else if !check(&value) {
            self.skip(field, invalid);
        } else {
            *slot = Some(Known {
                value,
                from: QuickFrom::Suggested,
            });
            self.set.push(field);
            return true;
        }
        false
    }
}

fn suggest(card: &mut QuickCard, loaded: Option<&QuickTable>, input: QuickSuggestion) -> Suggested {
    let mut reply = Suggested::default();
    let text = |name: &String| !name.trim().is_empty();
    let mut table =
        loaded.and_then(|loaded| card.tables.iter_mut().find(|t| t.name == loaded.name));
    reply.set(
        "organism",
        &mut card.organism,
        input.organism,
        text,
        "Name an organism.",
    );
    reply.set(
        "comparison",
        &mut card.comparison,
        input.comparison,
        |c| text(&c.higher) && text(&c.lower) && c.higher.trim() != c.lower.trim(),
        "Name two different groups.",
    );
    reply.set(
        "factors",
        &mut card.factors,
        input.factors,
        |factors| {
            !factors.is_empty() && factors.iter().enumerate().all(|(i, factor)| {
                text(&factor.name) && factor.name != "." && !factors[..i].iter().any(|f| f.name == factor.name)
                    && factor.levels.len() >= 2
                    && factor.levels.iter().enumerate().all(|(i, level)| text(level) && !factor.levels[..i].contains(level))
                    && !factor.assignments.is_empty()
                    && factor.assignments.iter().enumerate().all(|(i, (sample, level))| {
                        text(sample) && factor.levels.contains(level)
                            && !factor.assignments[..i].iter().any(|(other, _)| other == sample)
                    })
            })
        },
        "Give each factor a different name, put its reference level first, and give each sample one level.",
    );
    macro_rules! table_fact {
        ($field:ident, $check:expr, $invalid:expr) => {{
            if let Some(table) = table.as_deref_mut() {
                reply.set(
                    stringify!($field),
                    &mut table.$field,
                    input.$field,
                    $check,
                    $invalid,
                )
            } else {
                if input.$field.is_some() {
                    reply.skip(stringify!($field), "Choose a loaded table for this fact.");
                }
                false
            }
        }};
    }
    if let Some(kind) = input.kind {
        match table.as_deref_mut() {
            // Found Unknown records that no kind could be found, not an identified kind.
            Some(t)
                if t.kind.from == QuickFrom::Suggested
                    || (t.kind.from == QuickFrom::Found
                        && t.kind.value == QuickTableKind::Unknown) =>
            {
                if kind == QuickTableKind::Unknown {
                    reply.skip("kind", "Suggest a kind the table could be.");
                } else {
                    t.kind = Known {
                        value: kind,
                        from: QuickFrom::Suggested,
                    };
                    reply.set.push("kind");
                }
            }
            Some(t) => reply.skip("kind", from_label(t.kind.from)),
            None => reply.skip("kind", "Choose a loaded table for this fact."),
        }
    }
    let column =
        |name: &String| loaded.is_some_and(|t| t.columns.iter().any(|col| col.name == *name));
    let bad_column = "Use a column name from the loaded table.";
    table_fact!(gene, column, bad_column);
    table_fact!(fc, column, bad_column);
    table_fact!(padj, column, bad_column);
    if table_fact!(mean, column, bad_column) {
        table
            .as_deref_mut()
            .expect("a mean was set on the table")
            .mean_log = input.mean_log.unwrap_or(false);
        if input.mean_log.is_some() {
            reply.set.push("mean_log");
        }
    } else if input.mean_log.is_some() {
        reply.skip("mean_log", "It goes with a new average expression column.");
    }
    table_fact!(term, column, bad_column);
    table_fact!(count, column, bad_column);
    table_fact!(ratio, column, bad_column);
    table_fact!(gene_ids, |_| true, "");
    table_fact!(values, |_| true, "");
    table_fact!(
        samples,
        |samples: &Vec<String>| !samples.is_empty()
            && samples
                .iter()
                .enumerate()
                .all(|(i, sample)| column(sample) && !samples[..i].contains(sample)),
        "List distinct sample columns from the loaded table."
    );
    reply
}

pub struct Suggestion<'a> {
    pub table: Option<&'a str>,
    pub field: &'static str,
    pub label: &'static str,
    pub value: String,
}

pub fn suggestions(card: &QuickCard) -> Vec<Suggestion<'_>> {
    let mut rows = Vec::new();
    macro_rules! row {
        ($table:expr, $field:ident, $known:expr, $label:literal, $text:expr) => {
            if let Some(known) = $known.filter(|k| k.from == QuickFrom::Suggested) {
                rows.push(Suggestion {
                    table: $table,
                    field: stringify!($field),
                    label: $label,
                    value: ($text)(&known.value),
                });
            }
        };
    }
    row!(
        None,
        organism,
        card.organism.as_ref(),
        "Organism",
        String::clone
    );
    row!(
        None,
        comparison,
        card.comparison.as_ref(),
        "Positive means",
        |c: &sandhill_proto::QuickComparison| format!("higher in {} than in {}", c.higher, c.lower)
    );
    row!(
        None,
        factors,
        card.factors.as_ref(),
        "Sample factors",
        |factors: &Vec<sandhill_proto::QuickFactor>| factors
            .iter()
            .map(|f| {
                let assignments = f
                    .assignments
                    .iter()
                    .map(|(s, level)| format!("{s}: {level}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "{} (level order: {}): {assignments}",
                    f.name,
                    f.levels.join(", ")
                )
            })
            .collect::<Vec<_>>()
            .join("; ")
    );
    for t in &card.tables {
        let table = Some(t.name.as_str());
        row!(
            table,
            kind,
            Some(&t.kind),
            "Table kind",
            |k: &QuickTableKind| kind_label(*k).to_string()
        );
        row!(table, gene, t.gene.as_ref(), "Genes", String::clone);
        row!(
            table,
            gene_ids,
            t.gene_ids.as_ref(),
            "Gene IDs",
            |i: &sandhill_proto::GeneIds| { ids_label(*i).to_string() }
        );
        row!(table, fc, t.fc.as_ref(), "Fold change", String::clone);
        row!(table, padj, t.padj.as_ref(), "Adjusted p", String::clone);
        row!(
            table,
            mean,
            t.mean.as_ref(),
            "Average expression",
            |name: &String| if t.mean_log {
                format!("{name} (already logged)")
            } else {
                format!("{name} (not logged)")
            }
        );
        row!(
            table,
            samples,
            t.samples.as_ref(),
            "Sample columns",
            |s: &Vec<String>| s.join(", ")
        );
        row!(
            table,
            values,
            t.values.as_ref(),
            "Sample values",
            |v: &sandhill_proto::QuickValues| { values_label(*v).to_string() }
        );
        row!(table, term, t.term.as_ref(), "Terms", String::clone);
        row!(table, count, t.count.as_ref(), "Gene count", String::clone);
        row!(table, ratio, t.ratio.as_ref(), "Gene ratio", String::clone);
    }
    rows
}

fn accept(card: &mut QuickCard, pick: Option<(Option<&str>, &str)>) -> bool {
    fn fact<T>(known: &mut Known<T>) -> bool {
        if known.from != QuickFrom::Suggested {
            return false;
        }
        known.from = QuickFrom::Told;
        true
    }
    let mut changed = false;
    let picked = |table, field| pick.is_none_or(|pick| pick == (table, field));
    macro_rules! fields {
        ($table:expr, $parent:ident; $($field:ident),+ $(,)?) => {
            $(if picked($table, stringify!($field)) {
                changed |= $parent.$field.as_mut().is_some_and(fact);
            })+
        };
    }
    fields!(None, card; organism, comparison, factors);
    for t in &mut card.tables {
        let table = Some(t.name.as_str());
        if picked(table, "kind") && fact(&mut t.kind) {
            t.question = None;
            changed = true;
        }
        fields!(table, t; gene, gene_ids, fc, padj, mean, samples, term, count, ratio);
        if picked(table, "values") && t.values.as_mut().is_some_and(fact) {
            t.question = None;
            changed = true;
        }
    }
    changed
}

impl super::Agents {
    /// A signed-in Codex or Claude helper is ready for an explored table or
    /// a guided analysis (`app/src/agents/quick.rs` `explore_ready`):
    /// installed, not turned off, and its account signed in. An account
    /// never checked counts as signed out until checked (Juanjose,
    /// 2026-11-29, question 395). Tracked.
    pub fn explore_ready(&self, host: &str) -> bool {
        let installed = self.installed.get();
        let accounts = self.accounts.get();
        ["codex", "claude"].into_iter().any(|kind| {
            if super::turned_off(kind)
                || !installed
                    .iter()
                    .any(|agent| agent.kind == kind && agent.path.is_some())
            {
                return false;
            }
            let id = crate::settings::agent_account(host, kind).unwrap_or_else(|| kind.to_string());
            accounts
                .iter()
                .any(|account| account.id == id && account.signed_in == Some(true))
        })
    }

    /// A guided analysis's AI tab says how to sign in (Juanjose,
    /// 2026-11-29, question 390): Codex or Claude Code is installed and on,
    /// and none is ready as [`Self::explore_ready`] says. With none
    /// installed, the message box says so instead. Tracked.
    pub fn needs_sign_in(&self, host: &str) -> bool {
        let installed = self.installed.get();
        ["codex", "claude"].into_iter().any(|kind| {
            !super::turned_off(kind)
                && installed
                    .iter()
                    .any(|agent| agent.kind == kind && agent.path.is_some())
        }) && !self.explore_ready(host)
    }
}

#[cfg(test)]
mod tests {
    use super::{accept, suggest, suggestions};
    use sandhill_proto::{Known, QuickCard, QuickComparison, QuickSuggestion};
    use serde_json::json;

    #[test]
    fn suggestions_cannot_replace_known_facts_or_enter_templates_unaccepted() {
        let mut card = QuickCard {
            organism: Some(Known::found("human".into())),
            ..Default::default()
        };
        let guess = QuickComparison {
            higher: "treated".into(),
            lower: "control".into(),
        };
        let report = suggest(
            &mut card,
            None,
            QuickSuggestion {
                organism: Some("mouse".into()),
                comparison: Some(guess.clone()),
                ..Default::default()
            },
        )
        .into_json();
        assert_eq!(report["set"], json!(["comparison"]));
        assert_eq!(report["skipped"][0]["fact"], "organism");
        assert_eq!(card.organism.as_ref().unwrap().value, "human");
        assert_eq!(suggestions(&card)[0].field, "comparison");
        assert!(card.comparison.as_ref().unwrap().usable().is_none());
        assert!(accept(&mut card, Some((None, "comparison"))));
        assert_eq!(card.comparison.unwrap(), Known::told(guess));
    }
}
