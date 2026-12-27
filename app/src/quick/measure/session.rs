//! A typed table's work on the workbench: New Table…, the table's file
//! (`tables/<nae>.tsv`), What we know kept in step with the grid, and
//! Compare Groups run in the session's R: at once when what one row is is
//! answered, quietly again half a second after a number changes (Q1071),
//! with the newest result only ever shown.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, CompareAs, FileText, GroupFigureOptions, Known, MeasureFacts, OneRowIs, QuickCardTable,
    QuickRequest, QuickResult, QuickTableKind,
};
use serde_json::Value;

use super::grid::{Grid, Pos};
use super::named::Followed;
use super::view::{self, Actions, PageData};
use super::{
    ChooseDraft, LIVE_DELAY_MS, MeasureUi, NEW_GROUPS, NEW_ROWS, Outcome, TABLES, kept, spec,
};
use crate::quick::Quick;
use crate::workbench::Workbench;

thread_local! {
    /// Typed tables whose file is being read for the grid.
    static OPENING: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// A table of measurements' entry on the card, typed in Sandhill or read
/// from its file: told it is measurements by group.
pub(super) fn typed_table(name: String, file: String, facts: MeasureFacts) -> QuickCardTable {
    QuickCardTable {
        name,
        file,
        sheet: None,
        kind: Known::told(QuickTableKind::Measurements),
        measure: Some(facts),
        gene: None,
        gene_ids: None,
        fc: None,
        padj: None,
        mean: None,
        mean_log: false,
        samples: None,
        values: None,
        term: None,
        count: None,
        ratio: None,
        labels: None,
        differential: None,
        dates: 0,
        question: None,
    }
}

/// The screen state of the table `name`, when it is open.
fn ui_of(q: &Quick, name: &str) -> Option<MeasureUi> {
    q.measure
        .as_ref()
        .filter(|(table, _)| table == name)
        .map(|(_, ui)| *ui)
}

/// A table read from its file, with what What we know says of it.
pub(super) fn opened(facts: &mut MeasureFacts, grid: &mut Grid) {
    kept::open(facts, grid);
    if !facts.typed {
        // What we know follows the file's cells.
        facts.row_names = grid.names.iter().any(|n| !n.is_empty());
        spec::follow(facts, &Grid::new(0, 0), grid);
    }
}

impl Workbench {
    /// The screen state of the table `name`, when it is open.
    pub(super) fn measure_ui_of(&self, name: &str) -> Option<MeasureUi> {
        self.with_quick_untracked(|q| ui_of(q, name)).flatten()
    }

    /// The shown table's screen state.
    pub fn measure_ui(&self) -> Option<(String, MeasureUi)> {
        self.with_quick_untracked(|q| {
            let shown = q.shown.clone()?;
            ui_of(q, &shown).map(|ui| (shown, ui))
        })
        .flatten()
    }

    /// The shown typed table's card entry and screen state.
    fn measure_shown(&self) -> Option<(QuickCardTable, MeasureUi)> {
        self.with_quick_untracked(|q| {
            let table = crate::quick::view::shown_table(q)?;
            let ui = ui_of(q, &table.name)?;
            Some((table, ui))
        })
        .flatten()
    }

    /// New Table…: `tables/table-<n>.tsv` with three groups and five empty
    /// rows, told it is a table of measurements by group, shown with the
    /// first cell waiting for typing.
    pub fn quick_new_table(&self) {
        self.quick_new_table_from(
            Grid::new(NEW_GROUPS, NEW_ROWS),
            // No group holds a value yet: What we know says Groups are
            // still needed (`new-table`) until one does.
            MeasureFacts::new(Vec::new(), true, true),
            "table",
        );
    }

    /// A new typed table holding `grid`, its file `tables/<base>.tsv` (or
    /// `-2`, `-3`… after it when taken; New Table…'s own are `table-1`,
    /// `table-2`…), shown at once.
    pub fn quick_new_table_from(&self, grid: Grid, facts: MeasureFacts, base: &str) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some((files, names)) = self.with_quick_untracked(|q| {
            (
                q.card
                    .tables
                    .iter()
                    .map(|t| t.file.clone())
                    .collect::<Vec<_>>(),
                q.card
                    .tables
                    .iter()
                    .map(|t| t.name.clone())
                    .chain(q.tables.iter().map(|t| t.name.clone()))
                    .collect::<Vec<_>>(),
            )
        }) else {
            return;
        };
        let file = if base == "table" {
            let mut n = 1;
            while files.contains(&format!("{TABLES}/table-{n}.tsv")) {
                n += 1;
            }
            format!("{TABLES}/table-{n}.tsv")
        } else {
            let mut file = format!("{TABLES}/{base}.tsv");
            let mut n = 2;
            while files.contains(&file) {
                file = format!("{TABLES}/{base}-{n}.tsv");
                n += 1;
            }
            file
        };
        let name = crate::quick::variable_name(&file, None, &names);
        let written = daemon.call::<Value>(Call::WriteFile {
            path: format!("{project}/{file}"),
            text: grid.tsv(),
            expected_mtime_ms: None,
            base64: false,
            create: true,
        });
        let wb = self.clone();
        self.task(async move {
            if let Err(err) = written.await {
                wb.quick_fail(&format!("The new table couldn't be made: {err:#}"));
                return;
            }
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            let ui = wb.in_window(|| MeasureUi::new(grid.clone()));
            ui.wants_focus.set(true);
            let table = typed_table(name.clone(), file, facts);
            wb.update_quick(|q| {
                q.card.tables.push(table);
                q.shown = Some(name.clone());
                q.viewing = Some(name.clone());
                q.open = None;
                q.sentence = None;
                q.error = None;
                q.measure = Some((name, ui));
                q.made = true;
            });
            wb.quick_save_card();
        });
    }

    /// The cells of `table`, read from its file: one typed in Sandhill as
    /// it was written, any other (Excel, CSV, TSV, text) as the file holds
    /// it, each cell through the paste reader.
    pub(super) async fn measure_read(&self, table: &QuickCardTable) -> anyhow::Result<Grid> {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            anyhow::bail!("not connected");
        };
        let path = format!("{project}/{}", table.file);
        if table.measure.as_ref().is_none_or(|m| m.typed) {
            let file = daemon.call::<FileText>(Call::ReadFile { path }).await?;
            Ok(Grid::from_tsv(&file.text))
        } else {
            let rows = daemon
                .call::<Vec<Vec<String>>>(Call::QuickReadCells { path })
                .await?;
            Ok(grid_of_cells(&rows))
        }
    }

    /// Opens the typed table `name`'s grid from its file, once.
    pub fn measure_open(&self, name: String) {
        let Some(project) = self.project_path() else {
            return;
        };
        let Some(Some(table)) = self.with_quick_untracked(|q| {
            if ui_of(q, &name).is_some() {
                return None;
            }
            q.card.tables.iter().find(|t| t.name == name).cloned()
        }) else {
            return;
        };
        if !OPENING.with(|o| o.borrow_mut().insert(name.clone())) {
            return;
        }
        let wb = self.clone();
        self.task(async move {
            let read = wb.measure_read(&table).await;
            OPENING.with(|o| o.borrow_mut().remove(&name));
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            let mut grid = match read {
                Ok(grid) => grid,
                Err(err) => {
                    wb.quick_fail(&format!("{} can't be read: {err:#}", table.file));
                    return;
                }
            };
            if let Some(mut facts) = wb.measure_facts(&name) {
                let before = facts.clone();
                opened(&mut facts, &mut grid);
                if facts != before {
                    wb.measure_set_facts(&name, facts);
                    wb.quick_save_card();
                }
            }
            let ui = wb.in_window(|| MeasureUi::new(grid));
            wb.update_quick(|q| q.measure = Some((name, ui)));
            // A table answered before it was closed shows its result
            // again, quietly: it is in steps.R already.
            wb.measure_again();
        });
    }

    /// What Options…' dialog is made from for the typed table `name`: its
    /// page's data, the buttons' actions and its screen state.
    pub(crate) fn measure_options_parts(
        &self,
        name: &str,
    ) -> Option<(PageData, Actions, MeasureUi)> {
        self.with_quick_untracked(|q| {
            let table = q.card.tables.iter().find(|t| t.name == name)?;
            let facts = table.measure.clone()?;
            let ui = ui_of(q, name)?;
            Some((self.page_data(q, table, facts, false, 0.0), ui))
        })
        .flatten()
        .map(|(d, ui)| (d, self.measure_actions(), ui))
    }

    fn page_data(
        &self,
        q: &Quick,
        table: &QuickCardTable,
        facts: MeasureFacts,
        beside: bool,
        middle: f32,
    ) -> PageData {
        PageData {
            name: crate::panes::files::names::base_name(&table.file)
                .trim_end_matches(".tsv")
                .to_string(),
            file: table.file.clone(),
            editable: facts.typed,
            facts,
            r_ready: q.loaded_in.is_some(),
            asking: q.open == Some(crate::quick::Item::OneRow),
            beside,
            middle,
            on_page: self.page_of_table(&table.name),
        }
    }

    /// The page of the shown typed table, or None when it is not one.
    pub fn measure_page(&self, q: &Quick, beside: bool, middle: f32) -> Option<View> {
        let table = crate::quick::view::shown_table(q)?;
        let facts = table.measure.clone()?;
        let Some(ui) = ui_of(q, &table.name) else {
            let wb = self.clone();
            let name = table.name.clone();
            self.task(async move { wb.measure_open(name) });
            return Some(
                view()
                    .px(px(crate::look::PANE_PAD_X))
                    .py(px(crate::look::PANE_PAD_Y))
                    .child(crate::quick::view::line(
                        "Reading the table…",
                        crate::quick::view::gp().muted,
                    )),
            );
        };
        let d = self.page_data(q, &table, facts, beside, middle);
        Some(view::page(d, self.measure_actions(), ui))
    }

    /// What the page's buttons do here.
    fn measure_actions(&self) -> Actions {
        let wb = self.clone();
        let w = |f: fn(&Workbench)| -> Rc<dyn Fn()> {
            let wb = wb.clone();
            Rc::new(move || f(&wb))
        };
        let (one, leave, back, test, redraw, keep, cancel) = (
            wb.clone(),
            wb.clone(),
            wb.clone(),
            wb.clone(),
            wb.clone(),
            wb.clone(),
            wb.clone(),
        );
        Actions {
            changed: w(Workbench::measure_changed),
            typed: w(Workbench::measure_schedule),
            one_row: Rc::new(move |answer| one.measure_one_row(answer)),
            each_repeat: {
                let wb = self.clone();
                Rc::new(move |answer| wb.measure_each_repeat(answer))
            },
            two_way_layout: w(Workbench::measure_two_way_layout),
            xy_layout: w(Workbench::measure_xy_layout),
            groups_layout: w(Workbench::measure_groups_layout),
            numbers: {
                let wb = self.clone();
                Rc::new(move |n| wb.measure_numbers(n))
            },
            strata: {
                let wb = self.clone();
                Rc::new(move |c| wb.measure_strata(c))
            },
            add_to_page: {
                let wb = self.clone();
                Rc::new(move || {
                    if let Some((name, _)) = wb.measure_ui() {
                        wb.page_add_from_table(name);
                    }
                })
            },
            open_page: {
                let wb = self.clone();
                Rc::new(move |page| wb.page_open(page))
            },
            survival_layout: w(Workbench::measure_survival_layout),
            counts_layout: w(Workbench::measure_counts_layout),
            event_value: {
                let wb = self.clone();
                Rc::new(move |value| wb.measure_event_value(value))
            },
            each_count: {
                let wb = self.clone();
                Rc::new(move |answer| wb.measure_each_count(answer))
            },
            make_shares: w(Workbench::measure_make_shares),
            xy_repeat: {
                let wb = self.clone();
                Rc::new(move |answer| wb.measure_xy_repeat(answer))
            },
            compare: w(|wb| wb.measure_run(false, None)),
            leave_out: Rc::new(move |pos, reason| leave.measure_leave_out(pos, reason)),
            put_back: Rc::new(move |pos| back.measure_put_back(pos)),
            settle: {
                let wb = wb.clone();
                Rc::new(move |n, instead| wb.measure_settle_left_out(n, instead))
            },
            which_x: {
                let wb = wb.clone();
                Rc::new(move |names| wb.measure_which_x(names))
            },
            use_test: Rc::new(move |draft| test.measure_use_test(draft)),
            compare_ratios: w(|wb| {
                wb.measure_edit(|m| m.compare_as = CompareAs::Ratios);
                wb.measure_run(false, None);
            }),
            show_options: {
                let wb = self.clone();
                Rc::new(move |open| {
                    let name = open
                        .then(|| wb.measure_ui().map(|(name, _)| name))
                        .flatten();
                    wb.guide.measure_options.set(name);
                })
            },
            redraw: Rc::new(move |options| redraw.measure_redraw(options)),
            keep_options: Rc::new(move |options| {
                keep.measure_edit(|m| m.options = options.clone());
                keep.measure_run(false, None);
            }),
            // The figure as it was, drawn again.
            cancel_options: Rc::new(move |before| {
                if let Some((_, ui)) = cancel.measure_ui() {
                    ui.live.update(|l| {
                        l.change();
                    });
                }
                cancel.measure_run(true, Some(before));
            }),
            save_script: w(Workbench::measure_save_script),
            copy: Rc::new(|text| drop(set_clipboard_text(text))),
            // The figure in the plot window, whose Save draws it again at a
            // paper's size and format (Q1076).
            open_figure: w(Workbench::measure_open_figure),
            import: Some(w(Workbench::measure_import)),
            edit_copy: w(Workbench::measure_edit_copy),
            rename: {
                let wb = wb.clone();
                Rc::new(move |name| wb.measure_rename(name))
            },
        }
    }

    /// What we know of the table `name`.
    fn measure_facts(&self, name: &str) -> Option<MeasureFacts> {
        self.with_quick_untracked(|q| {
            q.card
                .tables
                .iter()
                .find(|t| t.name == name)
                .and_then(|t| t.measure.clone())
        })
        .flatten()
    }

    fn measure_set_facts(&self, name: &str, facts: MeasureFacts) {
        self.update_quick(|q| {
            if let Some(t) = q.card.tables.iter_mut().find(|t| t.name == name) {
                t.measure = Some(facts);
            }
        });
    }

    /// Changes the shown table's facts and keeps the card.
    pub fn measure_edit(&self, change: impl FnOnce(&mut MeasureFacts)) {
        let mut changed = false;
        self.update_quick(|q| {
            let Some(shown) = q.shown.clone() else { return };
            if let Some(m) = q
                .card
                .tables
                .iter_mut()
                .find(|t| t.name == shown)
                .and_then(|t| t.measure.as_mut())
            {
                let before = m.clone();
                change(m);
                changed = *m != before;
            }
        });
        if changed {
            self.quick_save_card();
        }
    }

    /// Renames the shown typed table to `new` (`tables/<new>.tsv`): the
    /// daemon moves its file and keeps `steps.R` running; the card follows
    /// here, and the result is worked out again under the new name.
    pub fn measure_rename(&self, new: String) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some((name, ui)) = self.measure_ui() else {
            return;
        };
        let Some(Some(table)) =
            self.with_quick_untracked(|q| q.card.tables.iter().find(|t| t.name == name).cloned())
        else {
            return;
        };
        let to = format!("{TABLES}/{new}.tsv");
        if to == table.file {
            ui.renaming.set(false);
            return;
        }
        if sandhill_daemon::quick::folder::typed_table_name(&to).is_none() {
            ui.name_problem.set(Some(
                "A name starts with a letter or digit, then letters, digits, spaces, - _ or ."
                    .into(),
            ));
            return;
        }
        let taken = self
            .with_quick_untracked(|q| {
                q.card
                    .tables
                    .iter()
                    .any(|t| t.name != name && t.file.eq_ignore_ascii_case(&to))
            })
            .unwrap_or(false);
        if taken {
            ui.name_problem.set(Some(format!(
                "This session already has a table called {new}."
            )));
            return;
        }
        let renamed = daemon.call::<Value>(Call::QuickRenameTable {
            project: project.clone(),
            from: table.file.clone(),
            to: to.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let renamed = renamed.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            if let Err(err) = renamed {
                ui.name_problem.set(Some(format!("{err:#}")));
                return;
            }
            wb.update_quick(|q| {
                let others: Vec<String> = q
                    .card
                    .tables
                    .iter()
                    .filter(|t| t.name != name)
                    .map(|t| t.name.clone())
                    .chain(q.tables.iter().map(|t| t.name.clone()))
                    .collect();
                let variable = crate::quick::variable_name(&to, None, &others);
                if let Some(t) = q.card.tables.iter_mut().find(|t| t.name == name) {
                    t.file = to.clone();
                    t.name = variable.clone();
                }
                for at in [&mut q.shown, &mut q.viewing] {
                    if at.as_deref() == Some(name.as_str()) {
                        *at = Some(variable.clone());
                    }
                }
                if let Some((n, _)) = &mut q.measure
                    && *n == name
                {
                    *n = variable;
                }
            });
            ui.renaming.set(false);
            ui.name_problem.set(None);
            wb.quick_save_card();
            // The figure, the results and the script follow the new name.
            wb.measure_run(true, None);
        });
    }

    /// Edit a Copy: the table read from its file, copied as a table of
    /// Sandhill's own (`tables/<name>.tsv`) with its facts, to type into;
    /// the file stays as it is.
    pub fn measure_edit_copy(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some((name, ui)) = self.measure_ui() else {
            return;
        };
        let Some(Some((table, files, names))) = self.with_quick_untracked(|q| {
            let table = q.card.tables.iter().find(|t| t.name == name).cloned()?;
            let files: Vec<String> = q.card.tables.iter().map(|t| t.file.clone()).collect();
            let names: Vec<String> = q
                .card
                .tables
                .iter()
                .map(|t| t.name.clone())
                .chain(q.tables.iter().map(|t| t.name.clone()))
                .collect();
            Some((table, files, names))
        }) else {
            return;
        };
        let Some(mut facts) = table.measure.clone() else {
            return;
        };
        let stem = crate::panes::files::names::base_name(&table.file);
        let stem = sandhill_proto::quick_table_stem(stem)
            .unwrap_or("table")
            .to_string();
        let mut file = format!("{TABLES}/{stem}.tsv");
        let mut n = 2;
        while files.iter().any(|f| f.eq_ignore_ascii_case(&file)) {
            file = format!("{TABLES}/{stem}-{n}.tsv");
            n += 1;
        }
        // The copy leaves out what the table does, each in its new place.
        let grid = ui.effective().copy();
        facts.typed = true;
        facts.row_names = true;
        facts.recorded = false;
        kept::follow(&mut facts, &Grid::new(0, 0), &grid);
        let written = daemon.call::<Value>(Call::WriteFile {
            path: format!("{project}/{file}"),
            text: grid.tsv(),
            expected_mtime_ms: None,
            base64: false,
            create: true,
        });
        let wb = self.clone();
        self.task(async move {
            if let Err(err) = written.await {
                wb.quick_fail(&format!("The copy couldn't be made: {err:#}"));
                return;
            }
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            let copy = crate::quick::variable_name(&file, None, &names);
            let ui = wb.in_window(|| MeasureUi::new(grid.clone()));
            ui.wants_focus.set(true);
            wb.update_quick(|q| {
                q.card.tables.push(typed_table(copy.clone(), file, facts));
                q.shown = Some(copy.clone());
                q.viewing = Some(copy.clone());
                q.measure = Some((copy, ui));
            });
            wb.quick_save_card();
            wb.measure_run(true, None);
        });
    }

    /// The grid's Import…: a file of measurements chosen and added to the
    /// session as a link, as Add Table… adds one (it stays where it is and
    /// is read again when the session opens), told it is measurements by
    /// group and shown, read from its file; Edit a Copy types into it.
    pub fn measure_import(&self) {
        let wb = self.clone();
        self.task(async move {
            let dialog = crate::checks::OpenDialog::files()
                .multiple(false)
                .button_label("Import");
            let Ok(Some(paths)) = crate::checks::pick_paths(dialog).await else {
                return;
            };
            let paths: Vec<String> = paths
                .into_iter()
                .map(|p| p.to_string_lossy().into_owned())
                .filter(|p| crate::quick::is_table(p))
                .collect();
            if paths.is_empty() {
                wb.quick_fail(crate::quick::archive::TABLE_TYPES);
                return;
            }
            wb.measure_add_files(paths);
        });
    }

    /// Links `paths` into the session and shows them as tables of
    /// measurements read from their files.
    pub fn measure_add_files(&self, paths: Vec<String>) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let added = daemon.call::<Vec<String>>(Call::QuickAddTables {
            project: project.clone(),
            tables: paths,
        });
        let wb = self.clone();
        self.task(async move {
            let added = added.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            let files = match added {
                Ok(files) => files,
                Err(err) => {
                    wb.quick_fail(&format!("Could not add the table: {err:#}"));
                    return;
                }
            };
            wb.update_quick(|q| {
                for file in files {
                    let taken: Vec<String> = q
                        .card
                        .tables
                        .iter()
                        .map(|t| t.name.clone())
                        .chain(q.tables.iter().map(|t| t.name.clone()))
                        .collect();
                    let name = crate::quick::variable_name(&file, None, &taken);
                    q.card.tables.push(typed_table(
                        name.clone(),
                        file,
                        MeasureFacts::new(Vec::new(), true, false),
                    ));
                    q.shown = Some(name.clone());
                    q.viewing = Some(name);
                    q.measure = None;
                }
                q.made = true;
            });
            wb.quick_save_card();
        });
    }

    /// Notes in table `name`'s facts that a result of it is in `steps.R`.
    fn measure_mark_recorded(&self, name: &str) {
        let recorded = self
            .with_quick_untracked(|q| {
                q.card
                    .tables
                    .iter()
                    .find(|t| t.name == name)
                    .and_then(|t| t.measure.as_ref())
                    .is_none_or(|m| m.recorded)
            })
            .unwrap_or(true);
        if recorded {
            return;
        }
        let mut changed = false;
        self.update_quick(|q| {
            if let Some(m) = q
                .card
                .tables
                .iter_mut()
                .find(|t| t.name == name)
                .and_then(|t| t.measure.as_mut())
                && !m.recorded
            {
                m.recorded = true;
                changed = true;
            }
        });
        if changed {
            self.quick_save_card();
        }
    }

    /// What one row is, answered: it runs at once when nothing else waits.
    pub fn measure_one_row(&self, answer: OneRowIs) {
        self.measure_edit(|m| m.one_row_is = Some(Known::told(answer)));
        self.update_quick(|q| {
            if q.open == Some(crate::quick::Item::OneRow) {
                q.open = None;
            }
        });
        self.measure_settled(false);
    }

    /// A Guide's Explore This Table (phase 2, Q1150): a new Explore session
    /// reads the table the Guide wrote (`table`, its full path), its design
    /// filled in from the Guide; the Guide's own result is not touched.
    pub fn explore_from_guide(&self, table: String, facts: MeasureFacts) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let started = daemon.call::<String>(Call::QuickStart {
            tables: vec![table.clone()],
            new_table: false,
        });
        let file = table.rsplit('/').next().unwrap_or(&table).to_string();
        let wb = self.clone();
        self.task(async move {
            match started.await {
                Ok(folder) => {
                    let folder = std::fs::canonicalize(&folder)
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or(folder);
                    crate::quick::welcome::hold_guide(folder.clone(), file, facts);
                    crate::shell::open_project(sandhill_link::LOCAL, &folder);
                }
                Err(err) => wb.quick_fail(&format!("Explore This Table couldn't start: {err:#}")),
            }
        });
    }

    /// Two things varied: what each repeat is, answered (or the guess
    /// confirmed).
    pub fn measure_each_repeat(&self, answer: sandhill_proto::RepeatIs) {
        self.measure_edit(|m| {
            if let Some(t) = m.two_way.as_mut() {
                t.repeat_is = Some(Known::told(answer));
            }
        });
        self.measure_settled(false);
    }

    /// X and Y: what each repeat (or well) is, answered (or the guess
    /// confirmed).
    pub fn measure_xy_repeat(&self, answer: sandhill_proto::XyRepeat) {
        self.measure_edit(|m| {
            if let Some(x) = m.xy.as_mut() {
                x.repeat_is = Some(Known::told(answer));
            }
        });
        self.measure_settled(false);
    }

    /// A standard curve's samples' dilution (Change…'s Diluted).
    pub fn measure_xy_dilution(&self, times: f64) {
        self.measure_edit(|m| {
            if let Some(x) = m.xy.as_mut() {
                x.dilution = (times > 0.0 && times != 1.0).then_some(times);
            }
        });
        self.measure_settled(false);
    }

    /// X and Y picked (New Table… or the layout cards, `p3-xy-table`): an
    /// empty table gets X's column and three repeats to type into; a
    /// table with numbers is read as X and Y, its first column X.
    pub fn measure_xy_layout(&self) {
        let Some((_, ui)) = self.measure_ui() else {
            return;
        };
        if ui.grid.with_untracked(Grid::no_values) {
            ui.grid.update(|g| {
                let mut start = Grid::new(4, 6);
                start.names_head = String::new();
                start.groups = ["Dose", "Exp 1", "Exp 2", "Exp 3"]
                    .map(String::from)
                    .to_vec();
                start.active = super::grid::Pos::new(1, 1);
                *g = start;
            });
        }
        self.measure_edit(|m| {
            m.two_way = None;
            m.several = None;
            m.groups_picked = false;
            m.xy = Some(super::xy::picked());
        });
        self.measure_changed();
    }

    /// Time to an event picked (New Table… or the layout cards): an empty
    /// table gets the weeks, the event and the treatment to type into; a
    /// table with numbers is read as time to an event.
    pub fn measure_survival_layout(&self) {
        let Some((_, ui)) = self.measure_ui() else {
            return;
        };
        if ui.grid.with_untracked(Grid::no_values) {
            ui.grid.update(|g| {
                let mut start = Grid::new(3, 6);
                start.names_head = String::new();
                start.groups = ["Weeks", "Event", "Group"].map(String::from).to_vec();
                start.active = super::grid::Pos::new(1, 1);
                *g = start;
            });
        }
        self.measure_edit(|m| {
            m.two_way = None;
            m.several = None;
            m.xy = None;
            m.counts = None;
            m.groups_picked = false;
            m.survival = Some(super::survival::picked());
        });
        self.measure_changed();
    }

    /// Counts picked (New Table… or the layout cards): an empty table gets
    /// two rows and two columns to type the counts into.
    pub fn measure_counts_layout(&self) {
        let Some((_, ui)) = self.measure_ui() else {
            return;
        };
        if ui.grid.with_untracked(Grid::no_values) {
            ui.grid.update(|g| {
                let mut start = Grid::new(2, 2);
                start.names_head = String::new();
                start.groups = ["Yes", "No"].map(String::from).to_vec();
                start.names = ["Group A", "Group B"].map(String::from).to_vec();
                start.active = super::grid::Pos::new(1, 1);
                *g = start;
            });
        }
        self.measure_edit(|m| {
            m.two_way = None;
            m.several = None;
            m.xy = None;
            m.survival = None;
            m.groups_picked = false;
            m.numbers = Some(Known::told(sandhill_proto::NumbersAre::Counts));
            m.counts = Some(super::counts::picked());
        });
        self.measure_changed();
    }

    /// Time to an event: which value of the event column means it
    /// happened, said (or the guess confirmed; Q1194).
    pub fn measure_event_value(&self, value: String) {
        self.measure_edit(|m| {
            if let Some(s) = m.survival.as_mut() {
                s.event_value = Some(Known::told(value));
            }
        });
        self.measure_settled(false);
    }

    /// Counts: what each count is, said (or the guess confirmed; Q1197).
    pub fn measure_each_count(&self, answer: sandhill_proto::CountIs) {
        self.measure_edit(|m| {
            if let Some(c) = m.counts.as_mut() {
                c.each_is = Some(Known::told(answer));
            }
        });
        self.measure_settled(false);
    }

    /// Counts of cells from a few samples (Q1197): a new table of each
    /// sample's share, for Groups side by side, opened beside this one.
    pub fn measure_make_shares(&self) {
        let Some((name, ui)) = self.measure_ui() else {
            return;
        };
        let Some(facts) = self
            .with_quick_untracked(|q| {
                q.card
                    .tables
                    .iter()
                    .find(|t| t.name == name)
                    .and_then(|t| t.measure.clone())
            })
            .flatten()
        else {
            return;
        };
        let Some((grid, first)) = ui.grid.with_untracked(|g| super::counts::shares(g, &facts))
        else {
            return;
        };
        let mut made = MeasureFacts::new(Vec::new(), true, true);
        spec::follow(&mut made, &Grid::new(0, 0), &grid);
        made.one_row_is = Some(Known::told(OneRowIs::Sample));
        made.values_name = Some(Known::told(format!("{first}, share of the sample's")));
        made.unit = Some("%".into());
        self.quick_new_table_from(grid, made, &format!("{name}-shares"));
    }

    /// Groups side by side again, after X and Y was picked (the card's
    /// Table fact).
    pub fn measure_groups_layout(&self) {
        // Groups side by side, picked (Q1212): from any layout read or
        // picked; a table shaped for X and Y is then read turned, one for
        // time to an event by its group's column.
        self.measure_edit(|m| {
            m.xy = None;
            m.survival = None;
            m.counts = None;
            m.groups_picked = true;
            if m.numbers.is_some() {
                m.numbers = Some(Known::told(sandhill_proto::NumbersAre::Measurements));
            }
        });
        self.measure_changed();
    }

    /// What the numbers are, said for a table that could be counts or
    /// measurements (or the guess confirmed; Q1212).
    pub fn measure_numbers(&self, answer: sandhill_proto::NumbersAre) {
        self.measure_edit(|m| {
            m.numbers = Some(Known::told(answer));
            m.groups_picked = false;
        });
        self.measure_changed();
    }

    /// Survival's Matched by, picked (Q1213): a column, or none; the test
    /// suggested follows it.
    pub fn measure_strata(&self, column: Option<usize>) {
        self.measure_edit(|m| {
            if let Some(s) = m.survival.as_mut() {
                s.strata_column = column;
                s.strata_told = true;
                s.test = match (column, s.test) {
                    (Some(_), sandhill_proto::SurvivalTest::Logrank) => {
                        sandhill_proto::SurvivalTest::Stratified
                    }
                    (None, sandhill_proto::SurvivalTest::Stratified) => {
                        sandhill_proto::SurvivalTest::Logrank
                    }
                    (_, t) => t,
                };
            }
        });
        self.measure_changed();
    }

    /// New Table…'s Two things varied, picked on an empty table
    /// (`p2-two-way-table`): two column levels of three repeats each, the
    /// repeats' names in the first row, two rows to type into.
    pub fn measure_two_way_layout(&self) {
        let Some((_, ui)) = self.measure_ui() else {
            return;
        };
        if !ui.grid.with_untracked(Grid::no_values) {
            return;
        }
        ui.grid.update(|g| {
            let mut start = Grid::new(6, 3);
            start.names_head = "Columns".into();
            start.groups = [
                "Group A", "Group A", "Group A", "Group B", "Group B", "Group B",
            ]
            .map(String::from)
            .to_vec();
            start.names[0] = "Rows".into();
            for (c, rep) in ["Exp 1", "Exp 2", "Exp 3", "Exp 1", "Exp 2", "Exp 3"]
                .into_iter()
                .enumerate()
            {
                start.cells[0][c].text = rep.into();
            }
            start.active = super::grid::Pos::new(2, 0);
            *g = start;
        });
        self.measure_edit(|m| m.two_way = Some(sandhill_proto::TwoWay::default()));
        self.measure_changed();
    }

    /// The grid changed (kept): What we know follows; the file and the
    /// result follow half a second later.
    pub fn measure_changed(&self) {
        let Some((table, ui)) = self.measure_shown() else {
            return;
        };
        let (mut followed, grid) = (ui.synced.get_untracked(), ui.grid.get_untracked());
        let made = self.with_quick_untracked(|q| q.made).unwrap_or(true);
        let facts = table.measure.clone().map(|mut facts| {
            let changed = followed.follow(&mut facts, &grid);
            (facts, changed)
        });
        ui.synced.set(followed);
        if let Some((facts, changed)) = facts
            && (changed || !made)
        {
            let name = table.name.clone();
            self.update_quick(|q| {
                if let Some(t) = q.card.tables.iter_mut().find(|t| t.name == name) {
                    t.measure = Some(facts);
                }
                q.made = true;
            });
            self.quick_save_card();
        }
        self.measure_schedule();
    }

    /// A change: the newest is written and worked out again half a
    /// second after the last one (Q1071).
    pub fn measure_schedule(&self) {
        let Some((name, ui)) = self.measure_ui() else {
            return;
        };
        ui.live.update(|l| {
            l.change();
        });
        let mut n = 0;
        ui.settle.update(|s| {
            *s += 1;
            n = *s;
        });
        let wb = self.clone();
        self.task(async move {
            timer(Duration::from_millis(LIVE_DELAY_MS)).await;
            // The table it was typed in, even if another is shown now.
            if ui.settle.get_untracked() == n {
                // Worked out again quietly (Q1071): only an answer or a
                // press is kept in steps.R.
                wb.measure_run_on(&name, ui, true, None);
            }
        });
    }

    /// After the last change: the file is written; the result is worked
    /// out again when nothing waits and R runs (the first time at once
    /// and kept in steps.R, after that quietly).
    fn measure_settled(&self, live: bool) {
        let Some((_, ui)) = self.measure_ui() else {
            return;
        };
        // Compared before, whether it had an answer or not.
        let live = live
            && (ui.outcome.with_untracked(Option::is_some)
                || ui
                    .error
                    .with_untracked(|e| e.as_ref().is_some_and(|e| e.asked.is_some())));
        if live {
            ui.live.update(|l| {
                l.change();
            });
        }
        self.measure_run(live, None);
    }

    /// Works the shown table's result out again quietly: when it opens,
    /// and when the session's R starts after it did.
    pub fn measure_again(&self) {
        let Some((_, ui)) = self.measure_ui() else {
            return;
        };
        ui.live.update(|l| {
            l.change();
        });
        self.measure_run(true, None);
    }

    /// Writes the table's file as the grid shows it now.
    pub(super) async fn measure_write(&self, file: &str, grid: &Grid) -> anyhow::Result<()> {
        // Only a table typed in Sandhill is written; one read from its
        // file is never written over (it is the person's own).
        let typed = self
            .with_quick_untracked(|q| {
                q.card
                    .tables
                    .iter()
                    .find(|t| t.file == file)
                    .and_then(|t| t.measure.as_ref())
                    .is_none_or(|m| m.typed)
            })
            .unwrap_or(false);
        if !typed {
            return Ok(());
        }
        let daemon = self
            .daemon()
            .ok_or_else(|| anyhow::anyhow!("not connected"))?;
        let project = self
            .project_path()
            .ok_or_else(|| anyhow::anyhow!("no project"))?;
        daemon
            .call::<Value>(Call::WriteFile {
                path: format!("{project}/{file}"),
                text: grid.tsv(),
                expected_mtime_ms: None,
                base64: false,
                create: false,
            })
            .await?;
        Ok(())
    }

    /// Writes the file, then runs Compare Groups when nothing waits:
    /// `live` quietly (not kept in steps.R), `options` to draw the figure
    /// with options not kept yet (Options…).
    pub fn measure_run(&self, live: bool, options: Option<GroupFigureOptions>) {
        if let Some((name, ui)) = self.measure_ui() {
            self.measure_run_on(&name, ui, live, options);
        }
    }

    /// [`Self::measure_run`] for the table `name` and its screen state.
    fn measure_run_on(
        &self,
        name: &str,
        ui: MeasureUi,
        live: bool,
        options: Option<GroupFigureOptions>,
    ) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some(Some(table)) =
            self.with_quick_untracked(|q| q.card.tables.iter().find(|t| t.name == name).cloned())
        else {
            return;
        };
        let Some(mut facts) = table.measure.clone() else {
            return;
        };
        // Options…' Preview, or its Cancel drawing the figure as it was:
        // only the picture changes, never what the card says was drawn.
        let preview = options.is_some();
        if let Some(options) = options {
            facts.options = options;
        }
        // A result that is out of date for what it left out stays until the
        // person has it worked out again: never exchanged by itself.
        let session = self
            .with_quick_untracked(|q| q.loaded_in.clone())
            .flatten()
            .filter(|_| !live || facts.outdated.is_none());
        // A table's first result goes to steps.R even when worked out live.
        let record = live && !facts.recorded;
        let kept = self
            .with_quick_untracked(|q| q.card.kept.is_some())
            .unwrap_or(false);
        let grid = ui.effective_with(&mut facts);
        let spec = spec::compare_spec(&table.file, &facts, &grid, env!("CARGO_PKG_VERSION"));
        // An explicit run is a revision of its own; a quiet one sends the
        // newest unless a run is out (it is sent when that one is back).
        let revision = match (&spec, &session) {
            (Some(_), Some(_)) => {
                let mut sent = None;
                ui.live.update(|l| {
                    if !live {
                        l.change();
                        l.out = false;
                    }
                    sent = l.send();
                });
                sent
            }
            _ => None,
        };
        if !live && revision.is_some() {
            ui.running.set(true);
            ui.error.set(None);
        }
        let wb = self.clone();
        let file = table.file.clone();
        self.task(async move {
            if let Err(err) = wb.measure_write(&file, &grid).await {
                ui.error
                    .set(Some(format!("The table couldn't be saved: {err:#}").into()));
                ui.running.set(false);
                return;
            }
            if kept {
                // A kept session's typed tables follow it there.
                wb.quick_save_card();
            }
            let (Some(spec), Some(session), Some(revision)) = (spec, session, revision) else {
                return;
            };
            let reply = daemon
                .call::<QuickResult>(Call::QuickRun {
                    session,
                    project: project.clone(),
                    request: QuickRequest::CompareGroups {
                        spec: Box::new(spec.clone()),
                        live,
                        record,
                    },
                    guided_step: None,
                })
                .await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            if !live {
                ui.running.set(false);
            }
            // One change of the session for the whole answer: Explore makes
            // the page again once, where it was scrolled (Q1378).
            batch(|| {
                let answered = reply.is_ok();
                match reply.and_then(|r| Outcome::from_reply(spec, (facts, grid), revision, &r)) {
                    Ok(outcome) => {
                        let mut shown = false;
                        ui.live.update(|l| shown = l.back(revision));
                        if shown {
                            if outcome.result.can_test {
                                ui.error.set(None);
                                // A figure page draws this request again (phase 5).
                                let drawn = outcome.spec.clone();
                                let table = table.name.clone();
                                // Read first: a session left as it was draws
                                // nothing again (the page keeps its place).
                                let changed = !preview
                                    && wb
                                        .with_quick_untracked(|q| {
                                            q.card
                                                .tables
                                                .iter()
                                                .find(|t| t.name == table)
                                                .and_then(|t| t.measure.as_ref())
                                                .is_some_and(|m| {
                                                    m.drawn.as_deref() != Some(&drawn)
                                                        || m.outdated.is_some()
                                                        || !m.averaged
                                                            && (m.two_way.is_some()
                                                                || m.several.is_some())
                                                        || !m.adjusted && m.xy.is_some()
                                                })
                                        })
                                        .unwrap_or(false);
                                if changed {
                                    wb.update_quick(|q| {
                                        if let Some(m) = q
                                            .card
                                            .tables
                                            .iter_mut()
                                            .find(|t| t.name == table)
                                            .and_then(|t| t.measure.as_mut())
                                        {
                                            m.drawn = Some(Box::new(drawn));
                                            m.outdated = None;
                                            m.averaged = m.two_way.is_some() || m.several.is_some();
                                            m.adjusted = m.xy.is_some();
                                        }
                                    });
                                }
                                if changed {
                                    wb.quick_save_card();
                                }
                                let figure = outcome.figure.clone();
                                ui.outcome.set(Some(outcome));
                                wb.measure_figure(ui, figure);
                            } else {
                                let result = &outcome.result;
                                let none = !result.r_words.is_empty();
                                ui.error.set(Some(super::Failed {
                                    said: super::words::typographic(&result.why),
                                    r_words: result.r_words.clone(),
                                    asked: none.then(|| Box::new(outcome.spec.clone())),
                                }));
                                // No other result stands where this one has
                                // no answer.
                                if none {
                                    ui.outcome.set(None);
                                    ui.figure.set(None);
                                }
                            }
                        }
                    }
                    Err(err) => {
                        ui.live.update(|l| l.failed());
                        ui.error.set(Some(crate::quick::plain_error(&err).into()));
                    }
                }
                if !live && wb.with_quick_untracked(|q| !q.made).unwrap_or(false) {
                    wb.update_quick(|q| q.made = true);
                }
                // The run went to steps.R: later live ones need not (Q1125).
                if (record || !live) && answered {
                    wb.measure_mark_recorded(&table.name);
                }
            });
            // A change while the run was out is sent now.
            if ui.live.with_untracked(|l| l.revision > l.sent) {
                wb.measure_run_on(&table.name, ui, true, None);
            }
        });
    }

    /// The check aid's made-up result (`quick measure-result`): `reply`
    /// shown as the newest result of the shown table, as a run of R shows
    /// one, for pictures of the result page in an app without R. No
    /// figure is drawn without R, so none is shown.
    pub fn measure_show_reply(&self, reply: &QuickResult) -> Result<(), String> {
        let (name, ui) = self.measure_ui().ok_or("no typed table is shown")?;
        let table = self
            .with_quick_untracked(|q| q.card.tables.iter().find(|t| t.name == name).cloned())
            .flatten()
            .ok_or("the table is gone")?;
        let mut facts = table.measure.clone().ok_or("the table has no facts")?;
        let grid = ui.effective_with(&mut facts);
        let spec = spec::compare_spec(&table.file, &facts, &grid, env!("CARGO_PKG_VERSION"))
            .ok_or("the table can't be compared yet")?;
        let mut revision = 0;
        ui.live.update(|l| {
            revision = l.revision;
            l.sent = l.revision;
            l.shown = l.revision;
            l.out = false;
        });
        let outcome = Outcome::from_reply(spec, (facts, grid), revision, reply)
            .map_err(|e| format!("{e:#}"))?;
        ui.running.set(false);
        ui.error.set(None);
        ui.outcome.set(Some(outcome));
        self.update_quick(|q| q.made = true);
        Ok(())
    }

    /// Opens the shown table's figure in the plot window: as drawn, its
    /// Save drawing the same request again (TIFF and the journal widths
    /// included).
    pub fn measure_open_figure(&self) {
        let Some((name, ui)) = self.measure_ui() else {
            return;
        };
        let Some(url) = ui.figure.get_untracked() else {
            return;
        };
        let Some(Some(table)) =
            self.with_quick_untracked(|q| q.card.tables.iter().find(|t| t.name == name).cloned())
        else {
            return;
        };
        let Some(mut facts) = table.measure.clone() else {
            return;
        };
        let grid = ui.effective_with(&mut facts);
        let Some(spec) = spec::compare_spec(&table.file, &facts, &grid, env!("CARGO_PKG_VERSION"))
        else {
            return;
        };
        let Some(figure) = spec.figure.clone() else {
            return;
        };
        let base64 = url
            .strip_prefix("data:image/png;base64,")
            .unwrap_or(&url)
            .to_string();
        // X and Y's figures say what was done (phase 3).
        let what = match spec.xy.as_ref().map(|x| x.kind) {
            Some(sandhill_proto::XyKind::Curve) => "Fit a curve",
            Some(sandhill_proto::XyKind::Line) => "Fit a line",
            Some(sandhill_proto::XyKind::Standard) => "Read off a standard curve",
            None => "Compare groups",
        };
        let title = if figure.label.is_empty() {
            what.to_string()
        } else {
            format!("{} · {what}", figure.label)
        };
        self.plot_window.open_compare_png(
            self,
            &figure.file,
            base64,
            title,
            QuickRequest::CompareGroups {
                spec: Box::new(spec),
                live: false,
                record: false,
            },
        );
    }

    /// Reads the figure the result drew, for the page.
    fn measure_figure(&self, ui: MeasureUi, file: Option<String>) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some(path) = file.and_then(|f| crate::guide::figures::figure_path(&project, &f)) else {
            return;
        };
        self.task(async move {
            if let Ok(url) = crate::guide::figures::read_picture(&daemon, path).await {
                ui.figure.set(Some(url));
            }
        });
    }

    /// Options…'s Preview: the figure drawn again quietly with these
    /// options, the table, the test and the card left as they are. Nothing
    /// in the dialog draws before it (Q1378), so the keyboard stays where
    /// it is typing.
    pub fn measure_redraw(&self, options: GroupFigureOptions) {
        let Some((name, ui)) = self.measure_ui() else {
            return;
        };
        ui.live.update(|l| {
            l.change();
        });
        self.measure_run_on(&name, ui, true, Some(options));
    }

    /// Use This Test: Change…'s choices kept, and run.
    pub fn measure_use_test(&self, draft: ChooseDraft) {
        if let Some((_, ui)) = self.measure_ui() {
            ui.synced.update(Followed::picks_pairs);
        }
        self.measure_edit(|m| {
            m.compare = draft.compare;
            m.compare_as = draft.compare_as;
            m.test = draft.test;
            let there = |p: &&[String; 2]| spec::has_pair(&m.groups.value, p);
            m.pairs = draft.pairs.iter().filter(there).cloned().collect();
            m.correction = draft.correction.clone();
            if let (Some(inside), Some(t)) = (draft.inside, m.two_way.as_mut()) {
                t.inside = inside;
            }
            // Time to an event and counts (phase 4): the test and its
            // choices (Q1196, Q1199).
            if let (Some(d), Some(sv)) = (draft.survival.as_ref(), m.survival.as_mut()) {
                sv.test = d.test;
                sv.hazard = d.hazard;
                sv.three = d.all.then(|| "all".to_string());
            }
            if let (Some(d), Some(c)) = (draft.counts.as_ref(), m.counts.as_mut()) {
                c.test = d.test;
                c.three = d.all.then(|| "all".to_string());
                c.ordered = d.ordered;
            }
            // X and Y (phase 3): the curve and its choices (Q1174–Q1177).
            if let (Some(d), Some(x)) = (draft.xy.as_ref(), m.xy.as_mut()) {
                if let Some(curve) = d.curve {
                    super::xy::picks_curve(x, curve);
                }
                let number = |s: &str| s.trim().replace(',', ".").parse::<f64>().ok();
                x.fix_bottom = number(&d.bottom);
                x.fix_top = number(&d.top);
                x.combine = (d.combine == "one").then(|| "one".to_string());
                x.compare =
                    (!d.compare.is_empty() && d.compare != "ic50").then(|| d.compare.clone());
                x.correlation = (d.correlation == "spearman").then(|| "spearman".to_string());
                x.dilution = number(&d.dilution).filter(|v| *v > 0.0);
            }
        });
        // A standard curve picked for a line, or the other way round, is
        // another reading of the table.
        self.measure_changed();
        self.measure_run(false, None);
    }

    /// Leave Out…: the value stays in the table, struck through, with its
    /// reason for the methods. It goes by its own row and column, whatever
    /// their names are or become (`kept`).
    pub fn measure_leave_out(&self, pos: Pos, reason: String) {
        self.measure_change_left_out(|m, g| {
            kept::leave_out(m, g, pos, reason);
        });
    }

    /// Put Back: a value left out is used again.
    pub fn measure_put_back(&self, pos: Pos) {
        self.measure_change_left_out(|m, g| kept::put_back(m, g, pos));
    }

    /// The value number `n` of What we know's left out, found nowhere now
    /// or in several places: `instead` is left out for the same reason, or
    /// nothing is and it is counted.
    pub fn measure_settle_left_out(&self, n: usize, instead: Option<Pos>) {
        self.measure_change_left_out(|m, g| {
            if !m.left_out.get(n).is_some_and(kept::waits) {
                return;
            }
            let was = m.left_out[n].clone();
            if instead.is_none_or(|pos| kept::leave_out(m, g, pos, was.reason.clone())) {
                m.left_out.retain(|l| *l != was);
            }
        });
    }

    /// Whether the rows' names are X, in a table that an older Sandhill
    /// wrote (`kept::which_x`).
    pub fn measure_which_x(&self, names_are_x: bool) {
        self.measure_change_left_out(|m, g| kept::answer_x(m, g, names_are_x));
    }

    /// Changes what the shown table leaves out: in its cells and in What
    /// we know, then the result follows.
    fn measure_change_left_out(&self, change: impl FnOnce(&mut MeasureFacts, &mut Grid)) {
        let Some((name, ui)) = self.measure_ui() else {
            return;
        };
        let Some(mut facts) = self.measure_facts(&name) else {
            return;
        };
        let before = facts.clone();
        ui.grid.update(|g| change(&mut facts, g));
        if facts != before {
            self.measure_set_facts(&name, facts);
            self.quick_save_card();
        }
        self.measure_changed();
    }

    /// Save to Project: the script and the engine beside it.
    pub fn measure_save_script(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some((_, ui)) = self.measure_ui() else {
            return;
        };
        let Some(outcome) = ui.outcome.get_untracked() else {
            return;
        };
        let file = view::script_file(&outcome);
        let script = view::script(&outcome);
        let write = |path: String, text: String| {
            daemon.call::<Value>(Call::WriteFile {
                path,
                text,
                expected_mtime_ms: None,
                base64: false,
                create: false,
            })
        };
        let script = write(format!("{project}/{file}"), script);
        let engine = write(
            format!("{project}/scripts/sandhill-stats.R"),
            sandhill_daemon::quick::compare_script::STATS_R.to_string(),
        );
        let wb = self.clone();
        self.task(async move {
            match (script.await, engine.await) {
                (Ok(_), Ok(_)) => {
                    ui.saved
                        .set(Some(format!("Saved {file} and scripts/sandhill-stats.R.")));
                    wb.update_quick(|q| q.made = true);
                    wb.quick_save_card();
                }
                (Err(err), _) | (_, Err(err)) => {
                    ui.saved
                        .set(Some(format!("The script couldn't be saved: {err:#}")));
                }
            }
        });
    }

    /// The card's Values: what was measured, and its unit.
    pub fn measure_set_values(&self, name: String, unit: String) {
        let name = name.trim().to_string();
        let unit = unit.trim().to_string();
        self.measure_edit(|m| {
            m.values_name = (!name.is_empty()).then(|| Known::told(name));
            m.unit = (!unit.is_empty()).then_some(unit);
        });
        self.update_quick(|q| q.open = None);
        self.measure_settled(true);
    }

    /// The card's Compare with.
    pub fn measure_set_control(&self, group: String) {
        self.measure_edit(|m| {
            let control = match &mut m.counts {
                Some(c) => &mut c.control,
                None => &mut m.control,
            };
            *control = Some(Known::told(group));
        });
        if let Some((_, ui)) = self.measure_ui() {
            ui.synced.update(Followed::picks_control);
        }
        self.update_quick(|q| q.open = None);
        self.measure_settled(true);
    }

    /// The card's Compare as.
    pub fn measure_set_compare_as(&self, compare_as: CompareAs) {
        self.measure_edit(|m| m.compare_as = compare_as);
        self.update_quick(|q| q.open = None);
        self.measure_settled(false);
    }
}

/// A file's cells as the grid shows them: spread as a paste of the whole
/// table is (a name over each column, a name before each row when the
/// file has them), each cell through the paste reader, so a cell that
/// isn't a number is marked as a pasted one is.
pub(super) fn grid_of_cells(rows: &[Vec<String>]) -> Grid {
    let text: String = rows
        .iter()
        .map(|r| {
            r.iter()
                .map(|c| c.replace(['\t', '\n', '\r'], " "))
                .collect::<Vec<_>>()
                .join("\t")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let mut grid = Grid::new(0, 0);
    grid.paste(&text);
    grid.pasted = false;
    // R counts the file's own columns, the first of which may hold values.
    grid.names_in_file = grid.names.iter().any(|name| !name.is_empty());
    let before = usize::from(!grid.names_in_file);
    grid.headings_in_file = rows.first().is_some_and(|first| {
        first.iter().enumerate().any(|(i, text)| {
            let text = super::grid::clean(text);
            !text.is_empty() && grid.text(Pos::new(0, i + before)) == text
        })
    });
    grid
}
