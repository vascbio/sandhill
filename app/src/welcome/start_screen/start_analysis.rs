//! Start → Start an Analysis (Juanjose, 2026-11-21;
//! `docs/design/guided-analysis-plan.md`, section 3.1): "What do you have?",
//! then, for data from the user's own experiment, the kind, the files, and a
//! name and place. Create makes the folder and opens it in the main window,
//! where the Guide takes over at its first step, the samples.

use sandhill_link::LOCAL;
use sandhill_proto::GuidedKind;

use super::quick_tools::page_title;
use super::*;
use crate::welcome::folder_dialog::{choose_local_path, choose_local_paths};

mod geo;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Stage {
    /// What do you have?
    #[default]
    Question,
    /// The kind of experiment.
    Kind,
    /// The experiment's inputs and an optional sample sheet.
    Files,
    /// The analysis's name and the folder it goes in.
    Place,
    GeoLookup,
    GeoAuthors,
    GeoAuthorPreview,
    GeoSamples,
    GeoPlace,
}

pub(crate) struct AnalysisSetup {
    pub stage: Stage,
    kind: GuidedKind,
    pub counts: Option<String>,
    samples: Vec<String>,
    removing_sample: Option<usize>,
    pub sheet: Option<String>,
    /// Where the analysis goes: near the first input at first.
    pub parent: Option<String>,
    pub name: Entity<InputState>,
    pub creating: bool,
    pub problem: Option<String>,
    geo: geo::GeoSetup,
}

impl AnalysisSetup {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<AppWindow>) -> Self {
        Self {
            stage: Stage::default(),
            kind: GuidedKind::BulkRnaseq,
            counts: None,
            samples: Vec::new(),
            removing_sample: None,
            sheet: None,
            parent: None,
            name: cx.new(|cx| InputState::new(window, cx).placeholder("Treated vs control")),
            creating: false,
            problem: None,
            geo: geo::GeoSetup::new(window, cx),
        }
    }

    fn inputs(&self) -> &[String] {
        match self.kind {
            GuidedKind::BulkRnaseq => self.counts.as_slice(),
            GuidedKind::SingleCell => &self.samples,
        }
    }
}

/// A choice on its own row: a title, a line on what it is, and an arrow.
fn choice(
    id: &'static str,
    title: &'static str,
    detail: &'static str,
    p: &Palette,
) -> Stateful<Div> {
    let hover = p.ink(look::ROW_HOVER);
    h_flex()
        .id(id)
        .gap(px(look::GAP_12))
        .px(px(look::GAP_12))
        .py(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .border_1()
        .border_color(p.line)
        .cursor_pointer()
        .hover(move |d| d.bg(hover))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                .child(
                    div()
                        .text_size(px(look::small()))
                        .text_color(p.muted)
                        .child(detail),
                ),
        )
        .child(icon("chevron.right").text_color(p.muted))
}

/// The file's name and the folder it is in, on one line.
fn file_line(label: &'static str, path: Option<&str>, p: &Palette) -> Div {
    h_flex()
        .gap(px(look::GAP_8))
        .child(div().w(px(110.)).flex_none().child(label))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .text_color(if path.is_some() { p.text } else { p.muted })
                .child(path.map_or("None chosen".to_string(), str::to_string)),
        )
}

/// The run folder rather than `outs`, an inner matrix folder, or the HDF5 file itself.
fn sample_folder(path: &std::path::Path) -> &std::path::Path {
    let folder = if path.is_file() {
        path.parent().unwrap_or(path)
    } else {
        path
    };
    let run = folder
        .ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "outs"));
    if let Some(run) = run {
        return run.parent().unwrap_or(run);
    }
    if folder
        .file_name()
        .is_some_and(|name| name == "filtered_feature_bc_matrix")
    {
        return folder.parent().unwrap_or(folder);
    }
    folder
}

impl AppWindow {
    /// Start → Start an Analysis.
    pub(super) fn analysis_page(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = welcome_palette(cx);
        let geo = matches!(
            self.start.analysis.stage,
            Stage::GeoLookup
                | Stage::GeoAuthors
                | Stage::GeoAuthorPreview
                | Stage::GeoSamples
                | Stage::GeoPlace
        );
        let not_ready = (!geo || self.start.analysis.geo.is_local()) && self.quick_not_ready(cx);
        if self.start.analysis.stage == Stage::GeoSamples {
            self.start.analysis.geo.measure_table(window);
        }
        let setup = &self.start.analysis;
        let mut page = v_flex()
            .w_full()
            .gap(px(look::GAP_12))
            .child(page_title(
                "Start an Analysis",
                "Sandhill guides you through it step by step: each step says what it is for, what it found and what to look at, and you keep a report of it all.",
                &p,
            ))
            .when(not_ready, |d| {
                d.child(
                    h_flex()
                        .px(px(look::PANE_PAD_X))
                        .gap(px(look::GAP_8))
                        .child(div().flex_1().text_color(p.warn).child(look::mac_or(
                            "This Mac needs a few things before an analysis can run.",
                            "This computer needs a few things before an analysis can run.",
                        )))
                        .child(
                            Button::new("analysis-get-ready")
                                .small()
                                .label("Open R and Python")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.show_page(Page::Ready, cx)
                                })),
                        ),
                )
            });
        page = match setup.stage {
            Stage::Question => page
                .child(div().font_weight(FontWeight::SEMIBOLD).child("What do you have?"))
                .child(
                    choice(
                        "analysis-own-data",
                        "Data from my own experiment",
                        "Files from sequencing you did: Sandhill takes you through the analysis.",
                        &p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.start.analysis.stage = Stage::Kind;
                        cx.notify();
                    })),
                )
                .child(
                    choice(
                        "analysis-a-table",
                        "A table someone gave me",
                        "Results, counts or enrichment terms: look at it and make the usual plots.",
                        &p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.show_page(Page::Explore, cx))),
                )
                .child(
                    choice(
                        "analysis-a-folder",
                        "A project folder",
                        "Open it as a project, with everything Sandhill has.",
                        &p,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.show_start(StartMode::Picking(LOCAL.into()), window, cx)
                    })),
                )
                .child(
                    choice(
                        "analysis-geo",
                        "A study in GEO",
                        "Enter its GSE number and Sandhill downloads its counts and sets up the analysis.",
                        &p,
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.analysis_start_geo(window, cx))),
                ),
            Stage::Kind => page
                .child(div().font_weight(FontWeight::SEMIBOLD).child("What did you sequence?"))
                .child(
                    choice(
                        "analysis-bulk",
                        "Bulk RNA-seq",
                        "Gene expression across samples, starting from a count table (one column of counts per sample).",
                        &p,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.analysis_kind(GuidedKind::BulkRnaseq, window, cx)
                    })),
                )
                .child(
                    choice(
                        "analysis-single-cell",
                        "Single-cell RNA-seq",
                        "Cells and their genes, starting from Cell Ranger output (one folder per sample).",
                        &p,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.analysis_kind(GuidedKind::SingleCell, window, cx)
                    })),
                )
                .child(h_flex().child(self.analysis_back(Stage::Question, cx))),
            Stage::Files => page
                .child(div().font_weight(FontWeight::SEMIBOLD).child("Your files"))
                .when(setup.kind == GuidedKind::BulkRnaseq, |page| {
                    page.child(div().text_color(p.muted).child(
                        "The count table your core facility gave you, as CSV, TSV, text or Excel, gzipped or not. A sample sheet says which group each sample is in; without one, you make the groups in the next step.",
                    ))
                    .child(file_line("Count table", setup.counts.as_deref(), &p))
                })
                .when(setup.kind == GuidedKind::SingleCell, |page| {
                    page.child(div().text_color(p.muted).child(
                        "Choose each sample's outs folder, its filtered_feature_bc_matrix folder or the .h5 file. ⌘-click picks several at once. Sandhill links to the filtered matrix, not the rest of the Cell Ranger output.",
                    ))
                    .children(setup.samples.iter().enumerate().map(|(ix, path)| {
                        let row = h_flex()
                            .flex_wrap()
                            .gap(px(look::GAP_8))
                            .child(div().flex_1().min_w_0().child(path.clone()));
                        if setup.removing_sample == Some(ix) {
                            row.child("Remove this sample?")
                                .child(Button::new(("analysis-cancel-remove", ix)).small().label("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.start.analysis.removing_sample = None;
                                        cx.notify();
                                    })))
                                .child(Button::new(("analysis-confirm-remove", ix)).small().danger().label("Remove")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        let setup = &mut this.start.analysis;
                                        setup.samples.remove(ix);
                                        setup.removing_sample = None;
                                        if ix == 0 {
                                            setup.parent = None;
                                            setup.name.update(cx, |input, cx| input.set_value("", window, cx));
                                        }
                                        cx.notify();
                                    })))
                        } else {
                            row.child(Button::new(("analysis-remove-sample", ix)).small().label("Remove")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.start.analysis.removing_sample = Some(ix);
                                    cx.notify();
                                })))
                        }
                    }))
                    .child(div().text_color(p.muted).child(
                        "A sample sheet can say which condition each sample is in.",
                    ))
                })
                .child(file_line("Sample sheet", setup.sheet.as_deref(), &p))
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap(px(look::GAP_8))
                        .child(self.analysis_back(Stage::Kind, cx))
                        .child(
                            Button::new("analysis-choose-input")
                                .small()
                                .label(if setup.kind == GuidedKind::SingleCell {
                                    "Add Samples…"
                                } else {
                                    "Choose the Count Table…"
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if this.start.analysis.kind == GuidedKind::SingleCell {
                                        this.analysis_add_samples(cx);
                                    } else {
                                        this.analysis_choose(false, cx);
                                    }
                                })),
                        )
                        .child(
                            Button::new("analysis-choose-sheet")
                                .small()
                                .label(if setup.sheet.is_some() {
                                    "Remove the Sample Sheet"
                                } else {
                                    "Choose a Sample Sheet…"
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if this.start.analysis.sheet.take().is_none() {
                                        this.analysis_choose(true, cx);
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("analysis-files-continue")
                                .small()
                                .primary()
                                .label("Continue")
                                .disabled(setup.inputs().is_empty())
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.analysis_to_place(window, cx)
                                })),
                        ),
                ),
            Stage::Place => page
                .child(div().font_weight(FontWeight::SEMIBOLD).child("Name and place"))
                .child(div().text_color(p.muted).child(
                    "Sandhill makes a folder for the analysis, with links to your files in data/ (your files stay where they are and aren't copied), the results in results/ and the report.",
                ))
                .child(
                    h_flex()
                        .gap(px(look::GAP_8))
                        .child(div().w(px(110.)).flex_none().child("Name"))
                        .child(div().flex_1().child(Input::new(&setup.name).small())),
                )
                .child(
                    h_flex()
                        .gap(px(look::GAP_8))
                        .child(file_line("Goes in", setup.parent.as_deref(), &p).flex_1())
                        .child(
                            Button::new("analysis-change-parent")
                                .small()
                                .label("Change…")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.analysis_choose_parent(cx)
                                })),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(look::GAP_8))
                        .child(self.analysis_back(Stage::Files, cx))
                        .child(
                            Button::new("analysis-create")
                                .small()
                                .primary()
                                .label(if setup.creating { "Creating…" } else { "Create" })
                                .disabled(setup.creating || setup.parent.is_none())
                                .on_click(cx.listener(|this, _, _, cx| this.analysis_create(cx))),
                        ),
                ),
            Stage::GeoLookup => page.child(self.geo_lookup_page(&p, cx)),
            Stage::GeoAuthors => page.child(self.geo_authors_page(&p, cx)),
            Stage::GeoAuthorPreview => page.child(self.geo_author_preview_page(&p, cx)),
            Stage::GeoSamples => page.child(self.geo_samples_page(&p, cx)),
            Stage::GeoPlace => page.child(self.geo_place_page(&p, cx)),
        };
        page.children(
            self.start
                .analysis
                .problem
                .clone()
                .map(|problem| div().text_color(p.err).child(problem)),
        )
        .into_any_element()
    }

    fn analysis_kind(&mut self, kind: GuidedKind, window: &mut Window, cx: &mut Context<Self>) {
        let setup = &mut self.start.analysis;
        if setup.kind != kind || setup.inputs().is_empty() {
            setup.parent = None;
            setup
                .name
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        setup.kind = kind;
        setup.stage = Stage::Files;
        cx.notify();
    }

    fn analysis_back(&self, to: Stage, cx: &mut Context<Self>) -> Button {
        Button::new("analysis-back")
            .small()
            .label("Back")
            .on_click(cx.listener(move |this, _, _, cx| {
                this.start.analysis.stage = to;
                this.start.analysis.problem = None;
                this.start.analysis.removing_sample = None;
                cx.notify();
            }))
    }

    /// Chooses the count table or the sample sheet; tables only.
    fn analysis_choose(&mut self, sheet: bool, cx: &mut Context<Self>) {
        let picked = choose_local_path("Choose", true, false, cx);
        cx.spawn(async move |this, cx| {
            let Some(path) = picked.await else {
                return;
            };
            this.update(cx, |this, cx| {
                let setup = &mut this.start.analysis;
                if !crate::quick::is_table(&path) {
                    setup.problem =
                        Some("Choose a table: CSV, TSV, text or Excel, gzipped or not.".into());
                } else if sheet {
                    setup.sheet = Some(path);
                    setup.problem = None;
                } else {
                    setup.counts = Some(path);
                    setup.problem = None;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn analysis_add_samples(&mut self, cx: &mut Context<Self>) {
        let picked = choose_local_paths("Add Samples", true, true, cx);
        cx.spawn(async move |this, cx| {
            let picked = picked.await;
            if picked.is_empty() {
                return;
            }
            this.update(cx, |this, cx| {
                let setup = &mut this.start.analysis;
                let mut already = 0;
                let mut wrong = Vec::new();
                for path in picked {
                    let input = std::path::Path::new(&path);
                    if setup.samples.contains(&path) {
                        already += 1;
                    } else if input.is_dir()
                        || input
                            .extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("h5"))
                    {
                        setup.samples.push(path);
                    } else {
                        wrong.push(crate::panes::files::base_name(&path).to_string());
                    }
                }
                setup.problem = match (wrong.as_slice(), already) {
                    ([], 0) => None,
                    ([], 1) => Some("That sample is already on the list.".into()),
                    ([], n) => Some(format!("{n} of those samples are already on the list.")),
                    ([one], _) => Some(format!(
                        "{one} isn't a Cell Ranger folder or an .h5 file, so it wasn't added."
                    )),
                    (many, _) => Some(format!(
                        "{} aren't Cell Ranger folders or .h5 files, so they weren't added.",
                        many.join(", ")
                    )),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// From the files to their name and place, based on the first input.
    fn analysis_to_place(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let setup = &mut self.start.analysis;
        let Some(first) = setup.inputs().first() else {
            return;
        };
        let path = std::path::Path::new(first);
        let (parent, stem) = match setup.kind {
            GuidedKind::BulkRnaseq => {
                let name = crate::panes::files::base_name(first);
                (
                    path.parent(),
                    sandhill_proto::quick_table_stem(name)
                        .unwrap_or(name)
                        .into(),
                )
            }
            GuidedKind::SingleCell => {
                let folder = sample_folder(path);
                let stem = folder
                    .file_name()
                    .map_or_else(|| "sample".into(), |name| name.to_string_lossy());
                (folder.parent(), stem)
            }
        };
        let name = setup
            .name
            .read(cx)
            .value()
            .trim()
            .is_empty()
            .then(|| format!("{stem} analysis"));
        if setup.parent.is_none() {
            setup.parent = parent.map(|p| p.to_string_lossy().into_owned());
        }
        if let Some(name) = name {
            setup
                .name
                .update(cx, |input, cx| input.set_value(name, window, cx));
        }
        setup.stage = Stage::Place;
        setup.problem = None;
        cx.notify();
    }

    fn analysis_choose_parent(&mut self, cx: &mut Context<Self>) {
        let picked = choose_local_path("Put It Here", false, true, cx);
        cx.spawn(async move |this, cx| {
            let Some(path) = picked.await else {
                return;
            };
            this.update(cx, |this, cx| {
                this.start.analysis.parent = Some(path);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Makes the folder and opens it in the main window.
    fn analysis_create(&mut self, cx: &mut Context<Self>) {
        let Some(daemon) = self.machine_daemon(LOCAL) else {
            self.start.analysis.problem = Some(
                look::mac_or(
                    "Sandhill isn't connected to this Mac yet. Try again in a moment.",
                    "Sandhill isn't connected to this computer yet. Try again in a moment.",
                )
                .into(),
            );
            cx.notify();
            return;
        };
        let setup = &mut self.start.analysis;
        let Some(parent) = setup.parent.clone().filter(|_| !setup.inputs().is_empty()) else {
            return;
        };
        let name = setup.name.read(cx).value().trim().to_string();
        if name.is_empty() {
            setup.problem = Some("Give the analysis a name: it is the folder's too.".into());
            cx.notify();
            return;
        }
        setup.creating = true;
        setup.problem = None;
        let created = daemon.call::<String>(Call::GuidedCreate {
            kind: setup.kind,
            parent,
            name,
            inputs: setup.inputs().to_vec(),
            sheet: setup.sheet.clone(),
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let created = created.await;
            this.update(cx, |this, cx| {
                let setup = &mut this.start.analysis;
                setup.creating = false;
                match created {
                    Ok(folder) => {
                        setup.stage = Stage::Question;
                        setup.counts = None;
                        setup.samples.clear();
                        setup.removing_sample = None;
                        setup.sheet = None;
                        setup.parent = None;
                        cx.defer(move |cx| crate::shell::app_window::open_quick(folder, None, cx));
                    }
                    Err(err) => setup.problem = Some(format!("{err:#}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
