//! The session's work on the workbench (`app/src/quick.rs`'s `impl
//! Workbench`): reading and saving the card, running Sandhill's R
//! templates in the project's R session, and the card's edits. The
//! session lives in `Workbench::quick`; nothing here holds it across an
//! await, and no closure given to `update_quick` reaches the workbench
//! again (nsh's signals take the value out while it changes).

use sandhill_proto::{Call, QuickCardTable, QuickRequest, QuickResult};
use serde_json::Value;

use super::{Edit, GuideRecord, Inputs, Item, Quick, apply, merge};
use crate::workbench::Workbench;

impl Quick {
    /// A session for a project whose record says it has a Guide, with its
    /// fields owned by the current owner (the window's).
    pub fn new(record: GuideRecord) -> Self {
        Quick {
            record,
            inputs: Some(Inputs::new()),
            ..Quick::default()
        }
    }
}

impl Workbench {
    /// `f` of the session, when the project has one (tracked: a `dynamic`
    /// calling it draws again when the session changes).
    pub fn with_quick<R>(&self, f: impl FnOnce(&Quick) -> R) -> Option<R> {
        self.quick.with(|q| q.as_ref().map(f))
    }

    /// `f` of the session, untracked: for actions.
    pub fn with_quick_untracked<R>(&self, f: impl FnOnce(&Quick) -> R) -> Option<R> {
        self.quick.with_untracked(|q| q.as_ref().map(f))
    }

    /// Changes the session, when there is one. `f` must not reach the
    /// workbench's session again.
    pub fn update_quick(&self, f: impl FnOnce(&mut Quick)) {
        if self.quick.with_untracked(Option::is_some) {
            self.quick.update(|q| {
                if let Some(q) = q {
                    f(q)
                }
            });
        }
    }

    /// The project has a Guide (an explored table or a guided analysis).
    pub fn has_quick(&self) -> bool {
        self.quick.with_untracked(Option::is_some)
    }

    /// The project opened with `record` (or none): its session is made,
    /// kept or dropped, as `open_panes` does today.
    pub fn quick_set_record(&self, record: Option<GuideRecord>) {
        match record {
            Some(record) if self.has_quick() => self.update_quick(|q| q.record = record),
            Some(record) => {
                let quick = self.in_window(|| Quick::new(record));
                self.quick.set(Some(quick));
            }
            None => self.quick.set(None),
        }
    }

    /// The text typed in one of the card's fields.
    pub fn quick_input(&self, pick: fn(&Inputs) -> nsh_core::prelude::Signal<String>) -> String {
        self.with_quick_untracked(|q| q.inputs.map(|i| pick(&i).get_untracked()))
            .flatten()
            .unwrap_or_default()
    }

    /// The card entry of the table shown.
    pub fn quick_table(&self) -> Option<QuickCardTable> {
        self.with_quick_untracked(|quick| {
            let shown = quick.shown.as_deref()?;
            quick.card.tables.iter().find(|t| t.name == shown).cloned()
        })
        .flatten()
    }

    pub fn quick_save_card(&self) {
        self.quick_save_card_answer(None);
    }

    /// Saves the card in the session folder; `answer` replies to an agent's
    /// request once it is saved.
    pub fn quick_save_card_answer(&self, answer: Option<(u64, Value)>) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some(card) = self.with_quick_untracked(|q| q.card.clone()) else {
            return;
        };
        let saved = daemon.call_in_order::<Value>(Call::SaveQuickCard { project, card });
        let wb = self.clone();
        self.task(async move {
            let saved = saved
                .await
                .map_err(|err| format!("The card couldn't be saved: {err:#}"));
            if let Some((id, result)) = answer {
                daemon.fire(Call::Answer {
                    id,
                    result: saved.as_ref().ok().map(|_| result),
                    error: saved.as_ref().err().cloned(),
                });
            }
            if let Err(err) = saved {
                wb.update_quick(|q| q.error = Some(err));
            }
        });
    }

    /// Shows a problem in the Guide (`guided_fail`).
    pub fn quick_fail(&self, message: &str) {
        let message = message.to_string();
        self.update_quick(|q| q.error = Some(message));
    }

    /// Puts the tables a run made on the card; returns those with rows
    /// (`guided_add_tables`).
    pub fn quick_add_tables(
        &self,
        tables: impl IntoIterator<Item = sandhill_proto::QuickTable>,
    ) -> Vec<String> {
        let mut made = Vec::new();
        let tables: Vec<_> = tables.into_iter().collect();
        self.update_quick(|quick| {
            for table in tables {
                merge(&mut quick.card, &table);
                quick.tables.retain(|t| t.name != table.name);
                if table.rows > 0 {
                    made.push(table.name.clone());
                }
                quick.tables.push(table);
            }
        });
        self.quick_save_card();
        made
    }

    /// Runs `requests` one after another in the session's R, then `done`
    /// with what each returned; the first failure stops them and shows in
    /// the Guide. Explore's form of `guided_run` (no step, no inputs to
    /// check); guided steps keep their own.
    pub fn quick_run(
        &self,
        busy: &str,
        requests: Vec<QuickRequest>,
        done: impl FnOnce(&Workbench, Vec<QuickRequest>, Vec<QuickResult>) + 'static,
    ) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some((loaded, running)) =
            self.with_quick_untracked(|q| (q.loaded_in.clone(), q.busy.is_some()))
        else {
            return;
        };
        let Some(session) = loaded else {
            self.quick_fail("R isn't ready yet. Wait for the tables to load.");
            return;
        };
        if running {
            return;
        }
        let busy = busy.to_string();
        self.update_quick(|q| {
            q.busy = Some(busy);
            q.error = None;
            q.sentence = None;
        });
        let wb = self.clone();
        self.task(async move {
            let mut results = Vec::new();
            let mut failed = None;
            for request in &requests {
                let run = daemon.call::<QuickResult>(Call::QuickRun {
                    session: session.clone(),
                    project: project.clone(),
                    request: request.clone(),
                    guided_step: None,
                });
                match run.await {
                    Ok(result) => results.push(result),
                    Err(err) => {
                        failed = Some(format!("{err:#}"));
                        break;
                    }
                }
            }
            if wb.project_path().as_deref() != Some(&project)
                || wb
                    .with_quick_untracked(|q| q.loaded_in.as_deref() != Some(&session))
                    .unwrap_or(true)
            {
                return;
            }
            wb.update_quick(|q| {
                q.busy = None;
                q.made = true;
            });
            match failed {
                Some(err) => wb.update_quick(|q| q.error = Some(err)),
                None => done(&wb, requests, results),
            }
        });
    }

    /// A change to the card, kept at once.
    pub fn quick_edit(&self, edit: Edit) {
        let stays = matches!(
            edit,
            Edit::Group(..)
                | Edit::AddLevel(..)
                | Edit::AddFactor(_)
                | Edit::CombineFactors(_)
                | Edit::RenameFactor(..)
                | Edit::RemoveFactor(_)
                | Edit::ReferenceLevel(..)
                | Edit::MoveLevel(..)
                | Edit::RemoveLevel(..)
        );
        self.update_quick(|quick| {
            let shown = quick.shown.clone();
            apply(&mut quick.card, shown.as_deref(), edit);
            if !stays {
                quick.open = None;
            }
        });
        self.quick_save_card();
        // A factor changed: guided analyses (T2) and Your samples (T3) hook
        // in here (`sc_conditions_changed`, `guided_sync_samples`).
    }

    /// Opens or closes a fact on the card.
    pub fn quick_toggle(&self, item: Item) {
        self.update_quick(|quick| {
            quick.open = if quick.open == Some(item) {
                None
            } else {
                Some(item)
            };
        });
    }
}
