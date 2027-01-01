//! The Guide: the first editor tab of a guided analysis or an explored
//! table, using the editor's space (`docs/design/guide-in-editor-plan.md`,
//! `guide-editor-plan.md`), ported from the Guide parts of
//! `app/src/view/quick.rs`, `app/src/view/top_bar.rs` and
//! `app/src/shell/guided_layout.rs`.
//!
//! - The tab leads the project capsule's documents, with no ×: View's
//!   Close Guide hides it, Show Guide brings it back.
//! - While picked (or when nothing else is open in the editor) the Guide
//!   takes the document's place: one header, then the guided analysis's
//!   steps (`quick::guided::view`) or the explored table's card
//!   (`quick::view`, Explore a Table's port).
//! - `layout`: the guided layout and each project's remembered panes.
//! - `figures`: saved step figures as thumbnails.
//! - `start_again`: the ☰ menu's Start Again in R… (or Python…) in a
//!   single-cell analysis, and its card.

pub mod checks;
pub mod figures;
pub mod layout;
pub mod start_again;

use nsh_core::prelude::*;

use crate::icons::icon;
use crate::layout::Panel;
use crate::look::{self, palette};
use crate::quick::GuideRecord;
use crate::workbench::Workbench;

/// One window's Guide. Copy: every field is a signal handle.
#[derive(Clone, Copy)]
pub struct Guide {
    /// The Guide tab is picked.
    pub selected: Signal<bool>,
    /// View → Close Guide hid the tab (remembered with the panes).
    pub hidden_by_user: Signal<bool>,
    /// The window is in the guided layout.
    pub guided: Signal<bool>,
    /// The panes as last saved for this project, once opened.
    pub panes_saved: Signal<Option<layout::Panes>>,
    pub figures: figures::Figures,
    /// Where a guided analysis's linked inputs are, and Locate.
    pub links: Signal<crate::quick::guided::links::Links>,
    /// Locate's folder chooser on a server.
    pub chooser: Signal<Option<crate::welcome::folder_dialog::FolderDialog>>,
    /// The single-cell steps' forms.
    pub sc: Signal<crate::quick::single_cell::ScGuide>,
    /// Start Again's card, while it asks.
    pub start_again: Signal<Option<start_again::Asking>>,
    /// A figure's Options… dialog, while it is open: a signal of its own,
    /// apart from the Guide's session, so nothing in the dialog draws the
    /// page under it again (Juanjose, 2026-12-15).
    pub options: Signal<Option<crate::quick::guided::figure_options::Panel>>,
    /// Statistics and graphs' Options… dialog, while it is open: the typed
    /// table's name (Q1378). Its draft is the table's own
    /// (`MeasureUi::options`).
    pub measure_options: Signal<Option<String>>,
    /// Western blot's blot figure Options… dialog, while it is open
    /// (Q1378).
    pub blot_options: Signal<Option<crate::quick::guided::blots::BlotOptions>>,
    /// The image Guide's SuperPlots Options… dialog, while it is open
    /// (Q1378).
    pub image_options: Signal<Option<crate::quick::guided::images::cells::ImageOptions>>,
    /// The FASTQ steps: where the count is, the review, Your reads.
    pub reads: Signal<crate::quick::guided::reads::ReadsGuide>,
    /// The name typed for a sample in Your reads.
    pub reads_text: Signal<String>,
    pub reads_reference_name: Signal<String>,
    /// Count the reads' Cores to use, as typed.
    pub reads_cores: Signal<String>,
    pub reads_cells_loaded: Signal<String>,
    /// The immunofluorescence steps: the review, the jobs, the drafts.
    pub images: Signal<crate::quick::guided::images::ImagesGuide>,
    /// The RT-qPCR steps: the record, the answers being made.
    pub qpcr: Signal<crate::quick::guided::qpcr::QpcrGuide>,
    /// The Western blot steps: the record, the answers being made.
    pub blots: Signal<crate::quick::guided::blots::BlotsGuide>,
    /// Experiment design: the answers being typed and their suggestions.
    pub design: Signal<crate::quick::guided::design::DesignGuide>,
    /// A group's name as typed in Experiment design.
    pub design_text: Signal<String>,
    /// Continue on…'s name for the analysis on the reads' device.
    pub design_name: Signal<String>,
    /// A bench plan's typed answers (phase 5 of western-qpcr-plan.md):
    /// the protein, and the genes of interest and reference genes.
    pub design_protein: Signal<String>,
    pub design_genes: Signal<String>,
    pub design_references: Signal<String>,
    /// A ChIP-seq, CUT&RUN or CUT&Tag plan's antibody as typed (phase 5 of
    /// chip-cut-plan.md).
    pub design_antibody: Signal<String>,
    /// The open step's page, scrolled by the check aid's `guide scroll Y`.
    pub page: ElementRef,
    /// The changes agents suggested to the analysis's steps, as the daemon
    /// keeps them, newest first (`crate::quick::guided::ai`).
    pub suggestions: Signal<Vec<sandhill_proto::GuideSuggestion>>,
    pub(crate) ai_work: Signal<crate::quick::guided::ai_work::Work>,
    /// The captions being written in Add to Report…'s boxes.
    pub(crate) captions: crate::quick::guided::captions::Captions,
    /// The folds opened on the steps' pages while the window is open:
    /// "About this step" (`about:<step>`) and the passed checks
    /// (`passes:<step>`), closed until pressed (Juanjose, 2026-12-14,
    /// Q1336, Q1337).
    pub opened: Signal<std::collections::HashSet<String>>,
    /// How far Your samples' table is scrolled sideways, so a table drawn
    /// again starts where it was (read untracked: scrolling draws nothing).
    pub samples_x: Signal<f32>,
    /// The rows picked in Your samples' table (Q1360 A).
    pub sample_selection: Signal<crate::quick::samples::SampleSelection>,
    /// That table was the last thing pressed in the window: ⌘C copies its
    /// picked rows (a press anywhere else gives ⌘C back).
    pub samples_keys: Signal<bool>,
    /// Fill from Names…' rows, while its panel is open (Q1360 B).
    pub fill: Signal<Option<crate::quick::samples::FillNames>>,
    /// A factor's column being dragged (Q1362), and where Your samples'
    /// factor columns are in the table's header (read untracked).
    pub factor_drag: Signal<Option<crate::quick::samples::ColumnDrag>>,
    pub factor_cells: Signal<Vec<(f32, f32)>>,
}

impl Default for Guide {
    fn default() -> Self {
        Self::new()
    }
}

impl Guide {
    pub fn new() -> Self {
        Guide {
            selected: signal(false),
            hidden_by_user: signal(false),
            guided: signal(false),
            panes_saved: signal(None),
            figures: figures::Figures::new(),
            links: signal(Default::default()),
            chooser: signal(None),
            sc: signal(Default::default()),
            start_again: signal(None),
            options: signal(None),
            measure_options: signal(None),
            blot_options: signal(None),
            image_options: signal(None),
            reads: signal(Default::default()),
            reads_text: signal(String::new()),
            reads_reference_name: signal(String::new()),
            reads_cores: signal(String::new()),
            reads_cells_loaded: signal(String::new()),
            images: signal(Default::default()),
            qpcr: signal(Default::default()),
            blots: signal(Default::default()),
            design: signal(Default::default()),
            design_text: signal(String::new()),
            design_name: signal(String::new()),
            design_protein: signal(String::new()),
            design_genes: signal(String::new()),
            design_references: signal(String::new()),
            design_antibody: signal(String::new()),
            page: element_ref(),
            suggestions: signal(Vec::new()),
            ai_work: signal(Default::default()),
            captions: Default::default(),
            opened: signal(Default::default()),
            samples_x: signal(0.0),
            sample_selection: signal(Default::default()),
            samples_keys: signal(false),
            fill: signal(None),
            factor_drag: signal(None),
            factor_cells: signal(Vec::new()),
        }
    }
}

impl Workbench {
    /// The Guide tab shows: a guided project whose Guide isn't closed
    /// (tracked).
    pub fn guide_tab_visible(&self) -> bool {
        self.quick.with(Option::is_some) && !self.guide.hidden_by_user.get()
    }

    pub fn guide_tab_visible_untracked(&self) -> bool {
        untracked(|| self.guide_tab_visible())
    }

    /// The Guide fills the editor if picked, or if nothing else is open
    /// there (tracked).
    pub fn guide_active(&self) -> bool {
        self.guide_tab_visible() && (self.guide.selected.get() || !self.body_open())
    }

    /// The editor shows a document, a table or another tab's body, or would
    /// with the Guide not picked (tracked).
    pub fn body_open(&self) -> bool {
        self.open_file.with(Option::is_some)
            || self.git.diff_shown.get()
            || self.signal.inner().shown.get()
            || self.pipeline_map.shown.get()
            || self.history.file.with(Option::is_some)
            || self.side.data.shown()
    }

    /// The open document's editors are out of sight (tracked): a file's
    /// history, the Guide, a Git diff, the Signal, the pipeline's map, a
    /// table, its own rendered page or another project shows in their place,
    /// or their column is hidden. They stay as they are.
    pub fn document_covered(&self) -> bool {
        self.markdown_rendered.get() || self.page_covered()
    }

    /// So is its rendered page, or a notebook's cells (tracked).
    pub fn page_covered(&self) -> bool {
        self.behind.get()
            || !self.layout.visible(Panel::Editor)
            || self.layout.collapsed(Panel::Editor)
            || self.history.file.with(Option::is_some)
            || self.git.diff_shown.get()
            || self.signal.inner().shown.get()
            || self.pipeline_map.shown.get()
            || self.side.data.shown()
            || self.guide_active()
    }

    /// Picks the Guide tab, showing the editor if it was hidden or
    /// collapsed.
    pub fn select_guide(&self) {
        let l = self.layout;
        batch(|| {
            l.show_middle.set(true);
            l.reveal(Panel::Editor);
            self.guide.selected.set(true);
            self.git.diff_shown.set(false);
            self.signal.inner().shown.set(false);
            self.pipeline_map.shown.set(false);
            self.side.data.document();
        });
        self.guided_now_seen();
    }

    /// Close Guide and Show Guide in the ☰ menu: the tab goes or comes
    /// back; nothing in the folder changes.
    pub fn toggle_guide_from_menu(&self) {
        if !self.has_quick() {
            return;
        }
        let g = self.guide;
        if g.hidden_by_user.get_untracked() {
            g.hidden_by_user.set(false);
            self.select_guide();
        } else {
            batch(|| {
                g.hidden_by_user.set(true);
                g.selected.set(false);
            });
        }
    }

    /// Wires the Guide to the window, once, when the window is made: the
    /// panes are remembered, the Guide stops being picked when another
    /// body comes up in the editor, the session learns whether an AI
    /// helper is ready, and the AI pane follows it on a first guided
    /// opening until it is shown or hidden by hand.
    pub fn watch_guide(&self) {
        self.remember_panes();
        let g = self.guide;
        // Another body coming up unpicks the Guide; one going away (as
        // picking the Guide puts a diff or table away) doesn't.
        let bodies_wb = self.clone();
        let bodies = computed(move || {
            let wb = &bodies_wb;
            (
                wb.open_file.get(),
                wb.git.diff_shown.get(),
                wb.history.file.with(Option::is_some),
                wb.side.data.shown(),
                wb.signal.inner().shown.get(),
            )
        });
        let before = std::rc::Rc::new(std::cell::RefCell::new(bodies.get_untracked()));
        effect(move || {
            let now = bodies.get();
            let was = before.replace(now.clone());
            let came = (now.0.is_some() && now.0 != was.0)
                || (now.1 && !was.1)
                || (now.2 && !was.2)
                || (now.3 && !was.3)
                || (now.4 && !was.4);
            if came {
                g.selected.set(false);
            }
        });
        // An agent's card, against what the Guide held as it came up.
        let asked_wb = self.clone();
        effect(move || crate::quick::guided::ai_work::shows(&asked_wb));
        // An approved card's later steps, one after another.
        let approved_wb = self.clone();
        effect(move || crate::quick::guided::ai_work::go_on(&approved_wb));
        let chosen_wb = self.clone();
        effect(move || crate::quick::guided::ai_work::tells_choices(&chosen_wb));
        let changed_wb = self.clone();
        effect(move || crate::quick::guided::ai_work::not_begun_changed(&changed_wb));
        let captions_wb = self.clone();
        effect(move || crate::quick::guided::captions::say_gone(&captions_wb));
        // Whether an AI helper is ready, for the session.
        let ready_wb = self.clone();
        let ready = computed(move || ready_wb.agents.explore_ready(&ready_wb.host));
        let session_wb = self.clone();
        let has_quick = computed(move || session_wb.quick.with(Option::is_some));
        let set_wb = self.clone();
        effect(move || {
            let ready = ready.get();
            if has_quick.get() && set_wb.with_quick_untracked(|q| q.ai_ready != ready) == Some(true)
            {
                set_wb.update_quick(|q| q.ai_ready = ready);
            }
        });
    }
}

/// The Guide's tab, leading the project capsule's documents: the skill
/// icon and "Guide" for the project in front, the icon alone for the
/// others. It has no ×.
pub fn tab(wb: &Workbench, picked: bool) -> AnyElement {
    let wb = wb.clone();
    dynamic(move || {
        if !wb.guide_tab_visible() {
            return None;
        }
        let p = palette();
        let on = picked && wb.guide_active();
        let lead = icon("skill", look::icon, if on { p.text } else { p.muted }).into_element();
        let t = if picked {
            look::tab_with_icon("Guide", on, Some(lead)).h(move || px(look::title_tab_h()))
        } else {
            view().flex_row().items_center().px(px(5.0)).child(lead)
        };
        let select = wb.clone();
        Some(
            view()
                .flex_row()
                .items_center()
                // Inside another project's capsule, set apart by a divider;
                // the project in front's tabs stand on their own.
                .child((!picked).then(look::capsule_divider))
                .child(
                    t.test_id("guide-tab")
                        .tooltip(look::tip("Guide"))
                        .on_press(move || select.select_guide()),
                ),
        )
    })
    .into_element()
}

/// The ☰ menu's Guide rows, for a project with a Guide: the guided layout
/// (checked while on) and Close Guide or Show Guide; for a single-cell
/// analysis, Start Again in the other language, set apart (drawn as
/// `startAgain`).
pub fn menu_rows(
    wb: &Workbench,
    open: Signal<bool>,
    row: impl Fn(&str, Option<&str>, &str, &str) -> View + Copy + 'static,
) -> AnyElement {
    let wb = wb.clone();
    dynamic(move || {
        if !wb.quick.with(Option::is_some) {
            return None;
        }
        let guided = wb.guide.guided.get();
        let (layout_wb, guide_wb, again_wb) = (wb.clone(), wb.clone(), wb.clone());
        let again = wb.start_again_language().map(|language| {
            view()
                .gap(px(look::GAP_2))
                .child(look::menu_separator())
                .child(
                    row(
                        "mm-start-again",
                        None,
                        &start_again::menu_label(language),
                        "",
                    )
                    .on_press(move || {
                        open.set(false);
                        again_wb.ask_start_again();
                    }),
                )
        });
        Some(
            view()
                .child(
                    row(
                        "mm-guided-layout",
                        guided.then_some("check"),
                        "Guided layout",
                        "",
                    )
                    .on_press(move || {
                        open.set(false);
                        layout_wb.use_guided_layout(!guided);
                    }),
                )
                .child(
                    row(
                        "mm-guide",
                        None,
                        if wb.guide_tab_visible() {
                            "Close Guide"
                        } else {
                            "Show Guide"
                        },
                        "",
                    )
                    .on_press(move || {
                        open.set(false);
                        guide_wb.toggle_guide_from_menu();
                    }),
                )
                .child(again),
        )
    })
    .into_element()
}

/// The Guide in the editor's place while it is active: one header, then
/// independently scrolling columns.
pub fn view_in_editor(wb: &Workbench) -> View {
    let active_wb = wb.clone();
    let active = computed(move || active_wb.guide_active());
    let l = wb.layout;
    let header_wb = wb.clone();
    let body_wb = wb.clone();
    // Only which of the three the Guide shows draws its body again: the
    // analysis's page is made once, its scroll view and the effect that
    // brings another step to its top with it. Read in full, every change
    // to the session made them again, and the new effect took the open
    // step for another and brought the page to its top, as after a
    // figure's Options… (Juanjose, 2026-12-15: "滚动到下面的图设置完参数
    // 确认后会自动跳到页面最上面").
    let shows_wb = wb.clone();
    let shows = computed(move || shows(&shows_wb));
    look::pane()
        .flex_1()
        .min_h(move || px(look::strip()))
        .test_id("guide")
        .style_when(
            move || !active.get() || !l.visible(Panel::Editor),
            |s| s.hidden(),
        )
        .child(dynamic(move || active.get().then(|| header(&header_wb))))
        .child(view().flex_1().min_h(px(0.0)).child(dynamic(move || {
            active.get().then(|| body(&body_wb, shows.get()))
        })))
}

/// Which the Guide shows.
#[derive(Clone, Debug, PartialEq)]
enum Shows {
    Analysis,
    Reading(Option<String>),
    Explored,
}

fn shows(wb: &Workbench) -> Option<Shows> {
    wb.with_quick(|q| match (&q.analysis, q.record) {
        (Some(_), _) => Shows::Analysis,
        (None, GuideRecord::Analysis) => {
            Shows::Reading(q.card_read.then(|| q.error.clone()).flatten())
        }
        (None, GuideRecord::Table) => Shows::Explored,
    })
}

/// What the Guide says: a guided analysis's steps, "Reading the
/// analysis…" until its record is read, or the explored table's card.
fn body(wb: &Workbench, shows: Option<Shows>) -> AnyElement {
    let p = palette();
    match shows {
        Some(Shows::Analysis) => crate::quick::guided::view::guided(wb),
        Some(Shows::Reading(error)) => {
            let failed = error.is_some();
            view()
                .px(px(look::PANE_PAD_X))
                .py(px(look::PANE_PAD_Y))
                .child(
                    text(error.unwrap_or_else(|| "Reading the analysis…".into()))
                        .text_size(move || px(look::small()))
                        .text_color(if failed { p.err } else { p.muted }),
                )
                .into_element()
        }
        Some(Shows::Explored) => explored(wb),
        None => view().into_element(),
    }
}

/// The explored table's Guide, as Explore a Table draws it.
fn explored(wb: &Workbench) -> AnyElement {
    crate::quick::view::explored_guide(wb)
}

/// The Guide's header: what the analysis is, then its input files as
/// chips, then the editor pane's buttons.
fn header(wb: &Workbench) -> View {
    let p = palette();
    let (facts, files) = wb
        .with_quick(|q| {
            if let Some(analysis) = &q.analysis
                && let Some(chips) = crate::quick::guided::blots::header_chips(analysis)
            {
                (crate::quick::guided::view::header_facts(q, analysis), chips)
            } else if let Some(analysis) = &q.analysis
                && let Some(chips) = crate::quick::guided::images::header_chips(analysis)
            {
                (crate::quick::guided::view::header_facts(q, analysis), chips)
            } else if let Some(analysis) = &q.analysis
                && let Some(chips) = crate::quick::guided::reads::header_chips(analysis)
            {
                (crate::quick::guided::view::header_facts(q, analysis), chips)
            } else if let Some(analysis) = &q.analysis {
                let mut facts = crate::quick::guided::view::header_facts(q, analysis);
                // A ChIP-seq plan says where it is kept, as drawn: its
                // peaks are found on a server.
                if analysis.kind == sandhill_proto::GuidedKind::ChipCut
                    && analysis.waits_for_reads()
                {
                    facts.push_str(&format!(" · on {}", crate::welcome::host_label(&wb.host)));
                }
                (
                    facts,
                    analysis
                        .inputs
                        .iter()
                        .map(|input| {
                            let name = crate::welcome::base_name(&input.file).to_string();
                            (
                                "table",
                                match &input.sample {
                                    Some(sample) => format!("{sample} · {name}"),
                                    None => name,
                                },
                            )
                        })
                        .collect::<Vec<_>>(),
                )
            } else if q.record == GuideRecord::Analysis {
                ("Guide".to_string(), Vec::new())
            } else if let Some(facts) = measure_header(q, &wb.host) {
                (opened_from_a_file(q, facts), Vec::new())
            } else {
                let (facts, files) = explored_header(q);
                (
                    opened_from_a_file(q, facts),
                    files.into_iter().map(|f| ("table", f)).collect(),
                )
            }
        })
        .unwrap_or_default();
    let mut chips = view().flex_row().items_center().gap(px(look::GAP_4));
    for (mark, file) in files {
        chips = chips.child(
            view()
                .flex_row()
                .items_center()
                .flex_none()
                .gap(px(look::GAP_4))
                .h(move || px(look::tab_h()))
                .px(px(look::GAP_6))
                .rounded(px(look::CONTROL_RADIUS))
                .bg(p.ink(look::ROW_HOVER))
                .child(icon(mark, look::icon_small, p.muted))
                .child(
                    text(file)
                        .text_size(move || px(look::small()))
                        .number_of_lines(1),
                ),
        );
    }
    // Its header row takes the editor's bar's place (Juanjose's design for
    // the window, 2026-11-28).
    crate::window::editor_bar_row()
        .test_id("guide-header")
        .on_press(crate::window::fills_on_double_click(
            wb.layout,
            crate::layout::Panel::Editor,
        ))
        .child(
            text(facts)
                .text_size(move || px(look::small()))
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .flex_shrink(0.0)
                .max_w(percentage(0.6)),
        )
        .child(view().flex_1())
        .child(
            scroll()
                .horizontal()
                .min_w(px(0.0))
                .flex_shrink(1.0)
                .child(chips),
        )
}

/// A typed table's header (the drawings' "Explore a Table · measurements
/// by group · 3 groups, 5 rows · on This Mac"), and that of several
/// measures read from a file as well (`p1b-measures-table`).
fn measure_header(q: &crate::quick::Quick, host: &str) -> Option<String> {
    // A figure page shown (phase 5): "figure page · 4 panels, 183 mm".
    if let Some((name, _)) = &q.page {
        let page = q.card.pages.iter().find(|p| &p.name == name)?;
        let device = if host == sandhill_link::LOCAL {
            "This Mac".to_string()
        } else {
            host.to_string()
        };
        return Some(format!(
            "Explore a Table · figure page · {}, {:.0} mm · on {device}",
            crate::quick::measure::words::plural(page.panels.len(), "panel", "panels"),
            page.width_mm
        ));
    }
    let table = crate::quick::view::shown_table(q)?;
    let m = table.measure.as_ref().filter(|m| {
        m.typed
            || m.several.is_some()
            || m.two_way.is_some()
            || m.xy.is_some()
            || m.survival.is_some()
            || m.counts.is_some()
    })?;
    let device = if host == sandhill_link::LOCAL {
        "This Mac".to_string()
    } else {
        host.to_string()
    };
    let rows = q
        .measure
        .as_ref()
        .filter(|(name, _)| *name == table.name)
        // A table picked as groups another way counts its rows as read
        // (phase 5): a turned table's repeats, the people by group.
        .map_or(0, |(_, ui)| {
            ui.grid.with_untracked(|g| {
                crate::quick::measure::spec::groups_grid(m, g)
                    .used_rows()
                    .len()
            })
        });
    let groups = m.groups.value.len();
    if groups == 0 {
        return Some(format!("Explore a Table · a new table · on {device}"));
    }
    let experiments = m
        .one_row_is
        .as_ref()
        .and_then(sandhill_proto::Known::usable)
        .is_some_and(|k| *k == sandhill_proto::OneRowIs::Experiment);
    // Time to an event and counts (phase 4): "42 people, 2 groups, 30
    // relapses"; "2 by 2, 30 organoid lines".
    if m.survival.is_some() || m.counts.is_some() {
        let said = q
            .measure
            .as_ref()
            .filter(|(name, _)| *name == table.name)
            .map(|(_, ui)| {
                ui.grid.with_untracked(|g| {
                    if m.survival.is_some() {
                        crate::quick::measure::survival::header(g, m)
                    } else {
                        crate::quick::measure::counts::header(g, m)
                    }
                })
            })
            .unwrap_or_default();
        let kind = if m.survival.is_some() {
            "time to an event"
        } else {
            "counts"
        };
        return Some(if said.is_empty() {
            format!("Explore a Table · {kind} · on {device}")
        } else {
            format!("Explore a Table · {kind} · {said} · on {device}")
        });
    }
    // X and Y: "8 doses, 2 cell lines, 3 experiments", "24 people",
    // "8 standards, 8 samples", "7 times, 3 experiments".
    if let Some(x) = &m.xy {
        use crate::quick::measure::words::{lower_plural, plural};
        use crate::quick::measure::xy;
        use sandhill_proto::{XIs, XyKind, XyRepeat};
        let said = q
            .measure
            .as_ref()
            .filter(|(name, _)| *name == table.name)
            .and_then(|(_, ui)| {
                ui.grid.with_untracked(|g| {
                    let c = xy::counts(g, m)?;
                    let (row, rows) = xy::row_words(g);
                    Some(match x.kind {
                        XyKind::Line => plural(c.rows, &row, &rows),
                        XyKind::Standard => format!(
                            "{}, {}",
                            plural(c.xs, "standard", "standards"),
                            plural(c.unknowns, "sample", "samples")
                        ),
                        XyKind::Curve => {
                            let (one, many) = match x.x_is.as_ref().map(|k| k.value) {
                                Some(XIs::Dose) => ("dose", "doses"),
                                Some(XIs::Time) => ("time", "times"),
                                _ => ("value of X", "values of X"),
                            };
                            let mut out = vec![plural(c.xs, one, many)];
                            if c.series.len() > 1 {
                                let (s1, sn) = if x.series_name.is_empty() {
                                    ("series".to_string(), "series".to_string())
                                } else {
                                    (x.series_name.to_lowercase(), lower_plural(&x.series_name))
                                };
                                out.push(plural(c.series.len(), &s1, &sn));
                            }
                            out.push(match xy::repeat_is(m) {
                                Some(XyRepeat::Experiment | XyRepeat::Separate) => {
                                    plural(c.reps, "experiment", "experiments")
                                }
                                Some(XyRepeat::Wells) => plural(c.reps, "well", "wells"),
                                None => plural(c.reps, "repeat", "repeats"),
                            });
                            out.join(", ")
                        }
                    })
                })
            });
        return Some(match said {
            Some(said) => format!("Explore a Table · X and Y · {said} · on {device}"),
            None => format!("Explore a Table · X and Y · on {device}"),
        });
    }
    // Two things varied: "2 cell lines, 3 treatments, 3 experiments".
    if let Some(t) = &m.two_way {
        let experiment = crate::quick::measure::two_way::repeat_is(m)
            == Some(sandhill_proto::RepeatIs::Experiment);
        let w = crate::quick::measure::words::plural;
        let (rows, reps_said) = q
            .measure
            .as_ref()
            .filter(|(name, _)| *name == table.name)
            .map_or((0, String::new()), |(_, ui)| {
                use crate::quick::measure::two_way;
                ui.grid.with_untracked(|g| {
                    let reps = if experiment {
                        let n = two_way::counted(g).experiments.len();
                        w(n, "experiment", "experiments")
                    } else {
                        two_way::repeats_words(g, two_way::repeat_is(m))
                    };
                    (two_way::rows(g).len(), reps)
                })
            });
        let lp = crate::quick::measure::words::lower_plural;
        return Some(format!(
            "Explore a Table · two things varied · {}, {}, {reps_said} · on {device}",
            w(rows, &t.row_name.to_lowercase(), &lp(&t.row_name)),
            w(
                m.groups.value.len(),
                &t.column_name.to_lowercase(),
                &lp(&t.column_name)
            ),
        ));
    }
    // Several measures: "3 measures, 3 groups, 4 experiments" (`p1b`).
    if let Some(s) = &m.several {
        let measures =
            crate::quick::measure::words::plural(s.measures.len(), "measure", "measures");
        let blocks = q
            .measure
            .as_ref()
            .filter(|(name, _)| *name == table.name)
            .map_or(0, |(_, ui)| {
                ui.grid
                    .with_untracked(|g| crate::quick::measure::several::blocks(g, s).len())
            });
        // The experiment's column counts its experiments while one row is
        // still Sandhill's guess, as drawn.
        let experiments = m
            .one_row_is
            .as_ref()
            .is_some_and(|k| k.value == sandhill_proto::OneRowIs::Experiment);
        // Opened from a Guide (`p2-explore-from-guide`): "from LNCaP R1881
        // qPCR", its rows the Guide's samples.
        let from = m.from_guide.as_ref();
        let rows = if experiments && blocks > 0 {
            crate::quick::measure::words::plural(blocks, "experiment", "experiments")
        } else if from.is_some() {
            crate::quick::measure::words::plural(rows, "sample", "samples")
        } else {
            crate::quick::measure::words::plural(rows, "row", "rows")
        };
        let what = from.map_or("measurements by group".to_string(), |g| {
            format!("from {}", g.project)
        });
        return Some(format!(
            "Explore a Table · {what} · {measures}, {groups} groups, {rows} · on {device}"
        ));
    }
    let rows = crate::quick::measure::words::plural(
        rows,
        if experiments { "experiment" } else { "row" },
        if experiments { "experiments" } else { "rows" },
    );
    Some(format!(
        "Explore a Table · measurements by group · {groups} groups, {rows} · on {device}"
    ))
}

/// A copy opened from one file says so before its device (the drawing
/// `of-opened`, Q1222): "… · opened from a file · on This Mac".
fn opened_from_a_file(q: &crate::quick::Quick, facts: String) -> String {
    if q.card.opened_from.is_none() || !q.card.scratch {
        return facts;
    }
    match facts.rsplit_once(" · on ") {
        Some((before, device)) => format!("{before} · opened from a file · on {device}"),
        None => format!("{facts} · opened from a file"),
    }
}

/// An explored table's header: "Explore a table · 2 files" and the files
/// the tables came from, results left out.
fn explored_header(q: &crate::quick::Quick) -> (String, Vec<String>) {
    let mut seen = std::collections::HashSet::new();
    let files: Vec<String> = q
        .card
        .tables
        .iter()
        .map(|table| table.file.as_str())
        .filter(|file| !file.starts_with("results/") && seen.insert(*file))
        .map(|file| crate::welcome::base_name(file).to_string())
        .collect();
    let n = files.len();
    (
        if n == 0 {
            "Explore a table".into()
        } else {
            format!(
                "Explore a table · {n} {}",
                if n == 1 { "file" } else { "files" }
            )
        },
        files,
    )
}
