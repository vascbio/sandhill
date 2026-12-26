//! The immunofluorescence Guide's phase 1 pages and footers, drawn from
//! plain values (the record, the Guide's state, the device) so each state
//! is tested without a window: Your images (`images`), Channels
//! (`channels`), Your samples (`samples`) and Image quality (`quality`).

mod addon;
pub(crate) mod areas;
mod channels;
pub(crate) mod check;
pub(crate) mod compare;
pub(crate) mod corrections;
pub(crate) mod find;
mod images;
mod lines;
mod positive;
mod quality;
mod qupath;
mod report;
mod samples;
pub(crate) mod squares;

use std::rc::Rc;

use nsh_core::element::desktop::{MenuItem, popup_menu};
use nsh_core::prelude::*;
use sandhill_proto::{
    FieldChoice, GuidedAnalysis, GuidedImaging, GuidedStatus, GuidedStepId, ImageChannel,
    ImageChannelUse, ImageProjection, ImageRole, ImageSampleUnit,
};

pub use areas::{areas_body, areas_footer, areas_rail};
pub use channels::{channels_body, channels_footer};
pub use check::{check_body, check_footer, check_rail};
pub use compare::{compare_body, compare_footer, compare_rail};
pub use find::{find_body, find_footer, find_rail};
pub use images::{images_body, images_footer, rail as images_rail};
pub use positive::{positive_body, positive_footer, positive_rail};
pub use quality::{quality_body, quality_footer};
pub use report::{report_body, report_footer, report_rail};
pub use samples::{samples_body, samples_footer};

use super::{Detail, ImagesGuide};
use crate::icons::icon;
use crate::look;
use crate::quick::guided::fitted::Held;
use crate::quick::guided::reads::view::{
    numeric_column_width, scrolling_table, table_box, table_row,
};
use crate::quick::guided::view::{bold, t};
use crate::quick::view::{gp, line, red_button, small_button, stop_button};
use crate::welcome::widgets::Kind;

/// What one drawing of a step reads.
pub struct Page<'a> {
    pub analysis: &'a GuidedAnalysis,
    pub imaging: &'a GuidedImaging,
    pub g: &'a ImagesGuide,
    /// "This Mac" or the server's name.
    pub device: &'a str,
    pub server: bool,
    pub now_ms: i64,
    /// A finished step's notes sit beside its results (`Shown::notes_beside`).
    pub wide: bool,
    /// The report's HTML, made with the Guide's own report call.
    pub html: HtmlRun,
}

/// Make the HTML (`guided_report` with `render`): the HTML made, the
/// line while Quarto runs, and why it failed.
#[derive(Clone, Debug, Default)]
pub struct HtmlRun {
    pub html: Option<String>,
    pub making: Option<String>,
    pub error: Option<String>,
}

impl Page<'_> {
    pub fn status(&self, id: GuidedStepId) -> GuidedStatus {
        crate::quick::guided::step(self.analysis, id).map_or(GuidedStatus::NotRun, |s| s.status)
    }

    pub fn confirmed(&self) -> bool {
        self.status(GuidedStepId::Images) == GuidedStatus::Done
    }

    /// A save or a job's start is on its way, or the record is read again
    /// after one: the buttons that send wait (`ImagesGuide::waiting`).
    pub fn sending(&self) -> bool {
        self.g.waiting()
    }
}

pub type Act = Rc<dyn Fn()>;
/// A small picture of a field: its id, the width, and a close-up (x, y,
/// width, height in the field's pixels).
pub type Picture = Rc<dyn Fn(String, f32, Option<[u32; 4]>) -> View>;

/// How wide a line of text reads in the pages (the drawings' 640).
pub const WIDE: f32 = 640.0;

/// What the pages' buttons do.
#[derive(Clone)]
pub struct Actions {
    pub make: Act,
    pub read: Act,
    pub check: Act,
    pub stop_ask: Rc<dyn Fn(bool)>,
    pub stop: Act,
    pub show_log: Act,
    pub retry_review: Act,
    pub review_command: Act,
    pub review_all: Act,
    pub allow: Rc<dyn Fn(bool)>,
    /// Confirm the Samples (and go on to the step given).
    pub confirm: Rc<dyn Fn(Option<GuidedStepId>)>,
    pub open: Rc<dyn Fn(GuidedStepId)>,
    pub choice: Rc<dyn Fn(FieldChoice)>,
    pub projection: Rc<dyn Fn(ImageProjection)>,
    pub each_field: Rc<dyn Fn(bool)>,
    pub role: Rc<dyn Fn(usize, ImageRole)>,
    /// A sample's fields used, or left out.
    pub use_sample: Rc<dyn Fn(usize, bool)>,
    pub delete_ask: Rc<dyn Fn(bool)>,
    pub delete: Act,
    /// A field in the image view, as a tab after the Guide.
    pub open_field: Rc<dyn Fn(String)>,
    /// A small picture of a field: its id, the width, and a close-up.
    pub picture: Picture,
    pub channel_use: Rc<dyn Fn(usize, ImageChannelUse)>,
    /// Channels' folded not-used rows shown, or folded again.
    pub channels_all: Rc<dyn Fn(bool)>,
    pub channel_colour: Rc<dyn Fn(usize, Option<String>)>,
    pub save_channels: Act,
    pub unit: Rc<dyn Fn(ImageSampleUnit)>,
    pub keep: Rc<dyn Fn(usize, bool)>,
    pub add_factor: Act,
    pub group: Rc<dyn Fn(Option<usize>)>,
    pub pairs: Rc<dyn Fn(Option<usize>)>,
    pub choose_sheet: Act,
    pub open_table: Act,
    pub save_samples: Act,
    pub detail: Rc<dyn Fn(Option<Detail>)>,
    pub leave_out_ask: Rc<dyn Fn(String)>,
    pub leave_out: Rc<dyn Fn(String, String)>,
    pub leave_out_cancel: Act,
    pub restore: Rc<dyn Fn(String)>,
    pub quality: Rc<dyn Fn(bool, bool)>,
    /// Go On Without Brightness: the samples confirmed for counts and
    /// areas alone (question 481).
    pub without_brightness: Act,
    /// Choose the Microscope Files… and Choose Another Folder….
    pub change_folder: Act,
    /// Change the Endings… opened (with the endings now), or closed.
    pub endings_ask: Rc<dyn Fn(Option<String>)>,
    /// Read Again with These Endings (`[]`: the usual endings).
    pub endings: Rc<dyn Fn(Vec<String>)>,
    /// A factor cell's value picked from its dropdown: row, column, value.
    pub factor_value: Rc<dyn Fn(usize, usize, String)>,
    /// New Value… (the cell typed into), or the typing ended.
    pub factor_typing: Rc<dyn Fn(Option<Cell>)>,
    /// Phase 2's buttons, on the workbench (none in drawings without a
    /// window).
    pub cells: Do,
}

/// Phase 2's buttons reach the workbench through this; drawings without
/// a window have none, so their buttons do nothing.
#[derive(Clone, Default)]
pub struct Do(pub Option<crate::workbench::Workbench>);

impl Do {
    /// A button's action.
    pub fn act(&self, f: impl Fn(&crate::workbench::Workbench) + 'static) -> Act {
        let wb = self.0.clone();
        Rc::new(move || {
            if let Some(wb) = &wb {
                f(wb);
            }
        })
    }

    /// A small picture of `field` with its cells' outlines (a black square
    /// in drawings without a window).
    pub fn outlined(
        &self,
        field: String,
        width: f32,
        crop: Option<[u32; 4]>,
        spec: Option<crate::images::outlines::OutlineSpec>,
    ) -> View {
        let Some(wb) = &self.0 else {
            return black(width);
        };
        let Some(project) = wb.project_path() else {
            return black(width);
        };
        crate::images::small::small_view_outlined(
            wb,
            sandhill_proto::ImageSource::Analysis { project, field },
            width,
            crop,
            spec,
        )
    }

    /// A check sheet patch: outlined, its scale bar alone (a black square
    /// in drawings without a window).
    pub fn patch(
        &self,
        field: String,
        width: f32,
        crop: [u32; 4],
        spec: crate::images::outlines::OutlineSpec,
    ) -> View {
        let Some(wb) = &self.0 else {
            return black(width);
        };
        let Some(project) = wb.project_path() else {
            return black(width);
        };
        crate::images::small::patch_view(
            wb,
            sandhill_proto::ImageSource::Analysis { project, field },
            width,
            Some(crop),
            Some(spec),
        )
    }

    /// A field drawn as a picture for the paper: one channel in grey or
    /// the merge (a black square in drawings without a window).
    pub fn paper(&self, field: String, width: f32, paper: crate::images::small::Paper) -> View {
        self.paper_with(field, width, paper, None)
    }

    /// A picture for the paper with a vessel marker's saved outlines
    /// over it, as the report draws them.
    pub fn paper_with(
        &self,
        field: String,
        width: f32,
        paper: crate::images::small::Paper,
        vessels: Option<u32>,
    ) -> View {
        let Some(wb) = &self.0 else {
            return black(width);
        };
        let Some(project) = wb.project_path() else {
            return black(width);
        };
        let areas = vessels.and_then(|c| wb.images_vessel_draw(&field, c));
        crate::images::small::paper_view(
            wb,
            sandhill_proto::ImageSource::Analysis { project, field },
            width,
            paper,
            areas,
        )
    }

    /// Make the HTML (`guided_report` with `render`).
    pub fn make_html(&self) -> Act {
        self.act(|wb| wb.guided_report(true))
    }

    /// The vessel outlines chosen for the report's pictures.
    pub fn report_vessels(&self, choice: Option<u32>) -> Act {
        self.act(move |wb| wb.images_update(|g| g.areas.report_vessels = Some(choice)))
    }

    /// The sample names are hidden while a positive line is set (never in
    /// drawings without a window).
    pub fn names_hidden(&self) -> bool {
        let Some(wb) = &self.0 else {
            return false;
        };
        wb.project_path()
            .is_some_and(|p| wb.images_hidden_names(&p).is_some())
    }

    /// A step's saved figure, as the other Guides show it (its label
    /// alone in drawings without a window).
    /// Asks for `step`'s saved figures not read yet, so its thumbnails
    /// fill in.
    pub fn sync_figures(&self, step: &sandhill_proto::GuidedStep) {
        if let Some(wb) = &self.0 {
            wb.sync_guide_figures(step);
        }
    }

    pub fn figure(&self, step: GuidedStepId, figure: &sandhill_proto::GuidedFigure) -> View {
        match &self.0 {
            Some(wb) => crate::quick::guided::view::thumbnail(wb, step, figure),
            None => view().child(t(figure.label.clone())),
        }
    }

    /// A small picture of `field` with a marker's area edge at `line`, in
    /// the marker's colour (question 538; a black square in drawings
    /// without a window).
    pub fn area_picture(
        &self,
        field: String,
        width: f32,
        crop: Option<[u32; 4]>,
        channel: u32,
        line: Option<f64>,
    ) -> View {
        let Some(wb) = &self.0 else {
            return black(width);
        };
        let Some(project) = wb.project_path() else {
            return black(width);
        };
        let draw =
            wb.images_area_draw(&field, &crate::images::areas::AreaSpec::edge(channel, line));
        crate::images::small::small_view_areas(
            wb,
            sandhill_proto::ImageSource::Analysis { project, field },
            width,
            crop,
            draw,
        )
    }

    /// A small picture of `field` with the tissue pass's edge dashed, once
    /// the pass has run (a black square in drawings without a window).
    pub fn tissue_picture(&self, field: String, width: f32) -> View {
        let Some(wb) = &self.0 else {
            return black(width);
        };
        let Some(project) = wb.project_path() else {
            return black(width);
        };
        let draw = wb.images_tissue_draw(&field);
        crate::images::small::small_view_areas(
            wb,
            sandhill_proto::ImageSource::Analysis { project, field },
            width,
            None,
            draw,
        )
    }

    /// `field`'s `channel` alone, in grey (a black square in drawings
    /// without a window).
    pub fn channel_picture(&self, field: String, width: f32, channel: u32) -> View {
        let Some(wb) = &self.0 else {
            return black(width);
        };
        let Some(project) = wb.project_path() else {
            return black(width);
        };
        crate::images::small::channel_view(
            wb,
            sandhill_proto::ImageSource::Analysis { project, field },
            width,
            None,
            channel,
        )
    }

    /// The bleed card's Corrected picture: `field`'s `channel` with
    /// `from`'s bleed-through taken out, in grey (a black square in
    /// drawings without a window).
    pub fn corrected_picture(
        &self,
        field: String,
        width: f32,
        from: u32,
        channel: u32,
        revision: u64,
    ) -> View {
        let Some(wb) = &self.0 else {
            return black(width);
        };
        let Some(project) = wb.project_path() else {
            return black(width);
        };
        let preview = crate::images::tiles::BleedPreview {
            project: project.clone(),
            revision,
            field: field.clone(),
            source_channel: from,
        };
        crate::images::small::corrected_view(
            wb,
            sandhill_proto::ImageSource::Analysis { project, field },
            width,
            channel,
            &preview,
        )
    }

    /// `field`'s `channel` alone, in grey, cropped to `crop` (x, y, width,
    /// height): Count by Hand's square.
    pub fn channel_crop(&self, field: String, width: f32, crop: [u32; 4], channel: u32) -> View {
        let Some(wb) = &self.0 else {
            return black(width);
        };
        let Some(project) = wb.project_path() else {
            return black(width);
        };
        crate::images::small::channel_view(
            wb,
            sandhill_proto::ImageSource::Analysis { project, field },
            width,
            Some(crop),
            channel,
        )
    }

    /// Opens an analysis field in the image view.
    pub fn open_field(&self, field: String) -> Act {
        self.act(move |wb| wb.images_open_field(field.clone()))
    }

    /// Opens a counting square's field, zoomed to the square.
    pub fn open_square(&self, square: &super::area_facts::SavedSquare) -> Act {
        let square = square.clone();
        self.act(move |wb| wb.images_open_square(&square))
    }

    /// Opens a project file in a tab.
    pub fn open_file(&self, file: String) -> Act {
        self.act(move |wb| wb.open_file(file.clone()))
    }

    /// Shows a project file in Finder.
    pub fn reveal(&self, file: String) -> Act {
        self.act(move |wb| {
            if let Some(project) = wb.project_path() {
                crate::panes::files::reveal(wb, format!("{project}/{file}"));
            }
        })
    }

    /// An action given a value.
    pub fn with<T: 'static>(
        &self,
        f: impl Fn(&crate::workbench::Workbench, T) + 'static,
    ) -> Rc<dyn Fn(T)> {
        let wb = self.0.clone();
        Rc::new(move |v| {
            if let Some(wb) = &wb {
                f(wb, v);
            }
        })
    }
}

/// A factor cell in Your samples: sample row, factor column.
pub type Cell = (usize, usize);

impl Actions {
    /// Buttons that do nothing, for drawings without a window.
    #[cfg(test)]
    pub fn none() -> Self {
        let a: Act = Rc::new(|| {});
        Actions {
            make: a.clone(),
            read: a.clone(),
            check: a.clone(),
            stop_ask: Rc::new(|_| {}),
            stop: a.clone(),
            show_log: a.clone(),
            retry_review: a.clone(),
            review_command: a.clone(),
            review_all: a.clone(),
            allow: Rc::new(|_| {}),
            confirm: Rc::new(|_| {}),
            open: Rc::new(|_| {}),
            choice: Rc::new(|_| {}),
            projection: Rc::new(|_| {}),
            each_field: Rc::new(|_| {}),
            role: Rc::new(|_, _| {}),
            use_sample: Rc::new(|_, _| {}),
            delete_ask: Rc::new(|_| {}),
            delete: a.clone(),
            open_field: Rc::new(|_| {}),
            picture: Rc::new(|_, w, _| black(w)),
            channel_use: Rc::new(|_, _| {}),
            channels_all: Rc::new(|_| {}),
            channel_colour: Rc::new(|_, _| {}),
            save_channels: a.clone(),
            unit: Rc::new(|_| {}),
            keep: Rc::new(|_, _| {}),
            add_factor: a.clone(),
            group: Rc::new(|_| {}),
            pairs: Rc::new(|_| {}),
            choose_sheet: a.clone(),
            open_table: a.clone(),
            save_samples: a.clone(),
            detail: Rc::new(|_| {}),
            leave_out_ask: Rc::new(|_| {}),
            leave_out: Rc::new(|_, _| {}),
            leave_out_cancel: a.clone(),
            restore: Rc::new(|_| {}),
            quality: Rc::new(|_, _| {}),
            without_brightness: a.clone(),
            change_folder: a.clone(),
            endings_ask: Rc::new(|_| {}),
            endings: Rc::new(|_| {}),
            factor_value: Rc::new(|_, _, _| {}),
            factor_typing: Rc::new(|_| {}),
            cells: Do(None),
        }
    }
}

/// A black square, where a picture goes before it loads.
pub fn black(width: f32) -> View {
    view()
        .w(px(width))
        .h(px(width))
        .flex_none()
        .rounded(px(look::CONTROL_RADIUS))
        .bg(look::both(0x000000, 0x000000))
}

// ---- Shared pieces -----------------------------------------------------------

/// The marks before a line: done, a warning, a failure, running, a note,
/// later, or out of date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Ok,
    Warn,
    No,
    Busy,
    Note,
    Later,
    Again,
}

pub fn mark(kind: Mark) -> View {
    let p = gp();
    match kind {
        Mark::Ok => view().child(icon("step.done", look::icon_small, p.ok)),
        Mark::Warn => view().child(icon("warning", look::icon_small, p.warn)),
        Mark::No => view().child(icon("step.failed", look::icon_small, p.err)),
        Mark::Busy => view()
            .size(move || px(look::icon_small()))
            .items_center()
            .justify_center()
            .child(look::motion::spinner(look::icon_small)),
        Mark::Note => ring(false, p.muted),
        Mark::Later => ring(false, p.faint),
        Mark::Again => view().child(icon("refresh", look::icon_small, p.muted)),
    }
}

/// A ring, filled with a dot when picked (radio choices and the rail).
pub fn ring(on: bool, edge: AdaptiveColor) -> View {
    let r = view()
        .size(move || px(look::icon_small()))
        .flex_none()
        .rounded_full()
        .border_1()
        .border_color(move || if on { look::accent_mark() } else { edge })
        .items_center()
        .justify_center();
    if on {
        r.child(view().size(px(6.0)).rounded_full().bg(look::accent_mark))
    } else {
        r
    }
}

/// A line with its mark; warnings and failures tinted when `tint`.
pub fn mark_line(kind: Mark, s: impl Into<String>, tint: bool) -> View {
    let p = gp();
    let colour = match kind {
        Mark::Warn => Some(p.warn),
        Mark::No => Some(p.err),
        _ => None,
    };
    let body = t(s.into()).select_text().flex_1().min_w(px(0.0));
    let body = if kind == Mark::Later {
        body.text_color(p.muted)
    } else {
        body
    };
    let r = view()
        .flex_row()
        .items_start()
        .gap(px(look::GAP_4))
        .max_w(px(WIDE))
        .child(view().mt(px(look::GAP_2)).flex_none().child(mark(kind)))
        .child(body);
    match colour {
        Some(c) if tint => {
            r.rounded(px(look::CONTROL_RADIUS))
                .p(px(look::GAP_6))
                .bg(AdaptiveColor::new(
                    c.light.alpha(look::ROW_HOVER / 100.0),
                    c.dark.alpha(look::ROW_HOVER / 100.0),
                ))
        }
        _ => r,
    }
}

/// A dropdown's face: its value and a chevron; a menu of `items` on press.
pub fn dropdown(value: &str, width: f32, id: &str, items: Vec<(String, bool, Act)>) -> View {
    dropdown_with(value, width, id, items.into_iter().map(Some).collect())
}

/// A dropdown whose menu has separators (`None`).
pub fn dropdown_with(
    value: &str,
    width: f32,
    id: &str,
    items: Vec<Option<(String, bool, Act)>>,
) -> View {
    dropdown_drawn(value, value, width, id, items, false)
}

/// A dropdown too narrow for its arrow (the Holds menus under narrow
/// lanes, phase 5's real run): `word` centred, less padding, no arrow;
/// `full` is what VoiceOver and the tooltip say.
pub fn dropdown_compact(
    word: &str,
    full: &str,
    width: f32,
    id: &str,
    items: Vec<Option<(String, bool, Act)>>,
) -> View {
    dropdown_drawn(word, full, width, id, items, true).tooltip(look::tip(full))
}

/// [`dropdown`] in a table: as wide as its longest choice, `least` at least.
pub fn dropped(value: &str, least: f32, id: &str, items: Vec<(String, bool, Act)>) -> Held {
    dropped_with(value, least, id, items.into_iter().map(Some).collect())
}

/// [`dropped`] with separators in its menu.
pub fn dropped_with(
    value: &str,
    least: f32,
    id: &str,
    items: Vec<Option<(String, bool, Act)>>,
) -> Held {
    let choices = items.iter().flatten().map(|(label, ..)| label.as_str());
    let width = face_width(choices.chain([value])).max(least);
    Held::new(dropdown_with(value, width, id, items), width)
}

/// How wide a dropdown's face is with the widest of `words` whole.
pub fn face_width<'a>(words: impl IntoIterator<Item = &'a str>) -> f32 {
    look::columns::words().widest(words).ceil()
        + look::columns::edged(look::GAP_6)
        + look::GAP_4
        + look::icon_tick()
}

fn dropdown_drawn(
    value: &str,
    full: &str,
    width: f32,
    id: &str,
    items: Vec<Option<(String, bool, Act)>>,
    compact: bool,
) -> View {
    let p = gp();
    let drawn = view()
        .flex_row()
        .items_center()
        .justify_between()
        .flex_none()
        .w(px(width))
        .h(move || px(look::control_row()))
        .px(px(if compact { look::GAP_2 } else { look::GAP_6 }))
        .gap(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .bg(p.bg)
        .role(AccessibilityRole::Button)
        .label(full.to_string())
        .test_id(id)
        .on_press(move || {
            let menu = items
                .iter()
                .map(|item| match item {
                    Some((label, on, act)) => {
                        let act = act.clone();
                        MenuItem::new(label.clone())
                            .checked(*on)
                            .on_select(move || act())
                    }
                    None => MenuItem::separator(),
                })
                .collect();
            drop(popup_menu(menu));
        });
    let word = t(value.to_string())
        .number_of_lines(1)
        .text_overflow(nsh_core::EllipsizeMode::Tail)
        .flex_1()
        .min_w(px(0.0));
    if compact {
        drawn.child(word.text_center())
    } else {
        drawn
            .child(word)
            .child(icon("chevron.down", look::icon_tick, p.muted))
    }
}

/// A switch, named for VoiceOver by `label`: the one switch
/// (`welcome::widgets::switch`; it drew its own, 26 × 15 with a knob that
/// stayed white on the dark accent, until Juanjose, 2026-12-08, Q965).
pub fn toggle(on: bool, label: &str, id: &str, change: impl Fn(bool) + 'static) -> View {
    crate::welcome::widgets::switch(on, true, label, change).test_id(id)
}

/// "What this step makes": groups of (name, what it is for).
pub fn makes(groups: &[(&str, &[(&str, &str)])]) -> View {
    let p = gp();
    let mut v = view()
        .gap(px(look::GAP_8))
        .mt(px(look::GAP_6))
        .max_w(px(WIDE))
        .test_id("images-makes")
        .child(
            text("What this step makes")
                .text_size(move || px(look::label()))
                .font_weight(FontWeight::SEMIBOLD),
        );
    for (group, items) in groups {
        v = v.child(crate::quick::guided::view::bold(group.to_string()));
        for (name, detail) in *items {
            v = v.child(
                view()
                    .flex_row()
                    .gap(px(look::GAP_6))
                    .child(view().w(px(look::icon_small())).flex_none())
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(0.0))
                            .child(crate::quick::guided::view::bold(name.to_string()))
                            .child(line(detail.to_string(), p.muted)),
                    ),
            );
        }
    }
    v
}

/// The step's title and opening lines (`head`) and its results beside
/// their notes, as in the other Guides (`beside_notes`): the notes take
/// 30% of the step from the title down, and go under the results in a
/// step narrower than 760 points (Juanjose, 2026-12-07, replacing a fixed
/// 300-point column that wrapped under results narrower than 420).
pub fn split(wide: bool, head: View, results: View, notes: View) -> View {
    crate::quick::guided::view::beside_notes(wide, head, results, notes)
}

/// A [`swatch`]'s side.
pub const SWATCH: f32 = 12.0;

/// A colour square for a channel.
pub fn swatch(colour: AdaptiveColor) -> View {
    view()
        .size(px(SWATCH))
        .flex_none()
        .rounded(px(3.0))
        .bg(colour)
        .border_1()
        .border_color(look::both_a(0x000000, 0.12, 0xffffff, 0.18))
}

/// A data colour from "#3d6dff" (never the accent).
pub fn data_colour(hex: &str) -> Option<AdaptiveColor> {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).ok()?;
    Some(look::both(v, v))
}

/// A channel's colour: its own, else from its light, else by its place.
pub fn channel_colour(channel: Option<&ImageChannel>, chosen: Option<&str>, ix: usize) -> String {
    if let Some(c) = chosen.or(channel.and_then(|c| c.colour.as_deref())) {
        return c.to_string();
    }
    let nm = channel.and_then(|c| c.emission_nm.or(c.excitation_nm));
    match nm {
        Some(nm) if nm < 470.0 => "#3d6dff".into(),
        Some(nm) if nm < 500.0 => "#22d3ee".into(),
        Some(nm) if nm < 560.0 => "#2bff4f".into(),
        Some(nm) if nm < 600.0 => "#ffb000".into(),
        Some(nm) if nm < 660.0 => "#ff3b30".into(),
        Some(_) => "#ff2bd6".into(),
        None => ["#3d6dff", "#2bff4f", "#ff3b30", "#ff2bd6", "#22d3ee"][ix % 5].into(),
    }
}

/// The colours offered for a channel, by name.
pub const COLOURS: [(&str, &str); 7] = [
    ("Blue", "#3d6dff"),
    ("Cyan", "#22d3ee"),
    ("Green", "#2bff4f"),
    ("Yellow", "#ffd60a"),
    ("Red", "#ff3b30"),
    ("Magenta", "#ff2bd6"),
    ("Grey", "#d4d4d4"),
];

/// A small card: its heading, then what is given. It is `width` wide, or as
/// wide as its column where that is narrower (Juanjose, 2026-12-22): the
/// notes' column cut the wider ones off.
pub fn card(heading: &str, width: f32) -> View {
    let p = gp();
    view()
        .items_start()
        .w(px(width))
        .max_w(percentage(1.0))
        .flex_none()
        .gap(px(look::GAP_4))
        .p(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .child(t(heading.to_string()).font_weight(FontWeight::SEMIBOLD))
}

/// A tile: a big number over its label.
pub fn tile(value: String, label: &str, colour: Option<AdaptiveColor>) -> View {
    let p = gp();
    let number = text(value)
        .text_size(move || px(look::title()))
        .line_height(look::title_line())
        .font_weight(FontWeight::SEMIBOLD);
    view()
        .min_w(px(88.0))
        .px(px(look::GAP_8))
        .py(px(look::GAP_4))
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .bg(p.chrome)
        .child(match colour {
            Some(c) => number.text_color(c),
            None => number,
        })
        .child(t(label.to_string()))
}

/// A table header cell or body cell of `width` (flexible when `None`).
pub fn cell(width: Option<f32>, child: impl IntoElement) -> View {
    let c = view()
        .justify_center()
        .overflow_hidden()
        .pr(px(look::GAP_6))
        .child(child);
    match width {
        Some(w) => c.w(px(w)).flex_none(),
        None => c.flex_1().min_w(px(120.0)),
    }
}

/// A cell's text, cut short with an ellipsis.
pub fn cell_text(s: impl Into<String>) -> Text {
    t(s.into())
        .number_of_lines(1)
        .text_overflow(nsh_core::EllipsizeMode::Tail)
}

/// A bench Guide's comparisons, "R1881 against Vehicle" with its numbers:
/// what was measured, the comparison, then the numbers, right-aligned. Each
/// column is given with the width it was drawn with. Its heading and its
/// words are always whole (Juanjose, 2026-12-23): a column gives up its spare
/// room first, so the p-values stay in sight, and only a table whose words
/// don't fit scrolls sideways. `id` names the table, and with `-headings` or
/// a number its rows.
pub(in crate::quick::guided) fn comparisons_table(
    id: &str,
    widest: f32,
    columns: &[(String, f32)],
    rows: &[Vec<String>],
) -> View {
    let least: Vec<f32> = columns
        .iter()
        .enumerate()
        .map(|(i, (heading, _))| {
            numeric_column_width(heading, rows.iter().map(|r| r[i].as_str())) + look::GAP_8
        })
        .collect();
    let cells = |row: View, words: Vec<Text>| {
        words.into_iter().enumerate().fold(row, |row, (i, word)| {
            let word = if i > 1 { word.text_right() } else { word };
            let cell = match i {
                1 => cell(None, word),
                _ => cell(Some(columns[i].1.max(least[i])), word).flex_shrink(1.0),
            };
            row.child(cell.min_w(px(least[i])))
        })
    };
    let headings = columns.iter().map(|(heading, _)| bold(heading)).collect();
    let mut table = table_box()
        .w_full()
        .max_w(px(widest))
        .test_id(id)
        .child(cells(table_row(true, false), headings).test_id(&format!("{id}-headings")));
    for (i, row) in rows.iter().enumerate() {
        table = table.child(
            cells(
                table_row(false, i % 2 == 1),
                row.iter().map(cell_text).collect(),
            )
            .test_id(&format!("{id}-{i}")),
        );
    }
    scrolling_table(table, least.iter().sum())
}

/// The footer while a job runs: its line, Show Log and Stop (asked in
/// the row).
pub fn running_footer(page: &Page, a: &Actions, message: String, what: &str) -> Option<View> {
    let running = page.g.running.as_ref()?;
    if running.stop_asked {
        let (cancel, stop) = (a.stop_ask.clone(), a.stop.clone());
        look::on_escape({
            let cancel = cancel.clone();
            move || cancel(false)
        });
        return Some(bar(
            Mark::Warn,
            format!("Stop {what}?"),
            vec![
                small_button("Cancel", Kind::Plain, true, move || cancel(false))
                    .test_id("images-stop-cancel"),
                red_button("Stop", true, move || stop()).test_id("images-stop-confirm"),
            ],
        ));
    }
    let elapsed = crate::units::duration(page.now_ms - running.started_ms);
    let (log, ask) = (a.show_log.clone(), a.stop_ask.clone());
    Some(bar(
        Mark::Busy,
        format!("{message} · {elapsed} so far"),
        vec![
            small_button("Show Log", Kind::Plain, true, move || log()).test_id("images-show-log"),
            stop_button("Stop", true, move || ask(true)).test_id("images-stop"),
        ],
    ))
}

/// A muted line inside a page.
pub fn muted(s: impl Into<String>) -> Text {
    line(s.into(), gp().muted).max_w(px(WIDE))
}

/// The step's footer: a mark, one line, the buttons (the Guide's
/// `footer_bar`, with every mark the pages use).
pub fn bar(kind: Mark, message: String, buttons: Vec<View>) -> View {
    bar_with(Some(kind), message, buttons)
}

fn bar_with(kind: Option<Mark>, message: String, buttons: Vec<View>) -> View {
    let p = gp();
    let mut b = view()
        .flex_row()
        .items_center()
        .flex_none()
        .min_h(move || px(look::row()))
        .gap(px(look::GAP_8))
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .bg(p.chrome)
        .border_t(px(look::HAIRLINE))
        .border_t_color(p.line)
        .test_id("guided-footer")
        .children(kind.map(mark))
        .child(
            t(message)
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .flex_1()
                .min_w(px(0.0))
                .test_id("guided-footer-message"),
        );
    for button in buttons {
        b = b.child(button);
    }
    b
}

/// A footer with no mark (the review's: nothing has happened yet).
pub fn plain_bar(message: String, buttons: Vec<View>) -> View {
    bar_with(None, message, buttons)
}

/// A cell step skipped on purpose (a vessels-only analysis), as the rail
/// draws it: why, and where to change it. Nothing here finds or measures
/// cells.
fn skipped_step(page: &Page, id: GuidedStepId) -> bool {
    super::skipped(page.analysis, id).is_some()
}

fn skipped_body(id: GuidedStepId) -> View {
    crate::quick::guided::view::column()
        .gap(px(look::GAP_8))
        .test_id("cells-skipped")
        .child(crate::quick::guided::reads::view::title(id.label()))
        .child(crate::quick::guided::view::prose(super::words::SKIPPED_WHY))
        .child(crate::quick::guided::view::prose(super::words::SKIPPED_HOW))
}

/// Open Channels for its Measure menu, or go on to Positive areas, the
/// next step not skipped.
fn skipped_footer(a: &Actions) -> View {
    let (channels, next) = (a.open.clone(), a.open.clone());
    plain_bar(
        super::words::SKIPPED_FOOTER.into(),
        vec![
            small_button("Open Channels", Kind::Plain, true, move || {
                channels(GuidedStepId::Channels)
            })
            .test_id("cells-skipped-channels"),
            small_button("Continue", Kind::Primary, true, move || {
                next(GuidedStepId::PositiveAreas)
            })
            .test_id("guided-continue"),
        ],
    )
}

/// Explore This Table for RT-qPCR's and Western blot's Compare groups
/// (`p2-qpcr-compare`, Q1150): the samples the step wrote, one column a
/// target, open in a new Explore session with the design filled in from
/// the Guide; the step's result stays.
pub fn explore_this_table(
    d: &Do,
    facts: &serde_json::Value,
    folder: &str,
    guide: &'static str,
    values: &'static str,
    samples: usize,
) -> Option<View> {
    let file = facts["explore_file"].as_str()?.to_string();
    let reference = facts["reference"].as_str().map(str::to_string);
    let blocks = facts["blocks_used"].as_bool().unwrap_or(false);
    // Chosen pairs ran as Tukey's: Explore asks the same (the fixed point
    // needs the blots and stays in the Guide).
    let rows = facts["rows"].as_array().cloned().unwrap_or_default();
    let tukey = rows
        .iter()
        .any(|r| r["test"].as_str().is_some_and(|t| t.ends_with("Tukey")));
    let mut pairs: Vec<[String; 2]> = Vec::new();
    if tukey {
        for r in &rows {
            if let (Some(a), Some(b)) = (r["reference"].as_str(), r["group"].as_str()) {
                let pair = [a.to_string(), b.to_string()];
                if !pairs.contains(&pair) {
                    pairs.push(pair);
                }
            }
        }
    }
    // The colours the Guide's figures used, the project's over them.
    let colours: std::collections::BTreeMap<String, String> = facts["explore_colours"]
        .as_object()
        .map(|o| {
            o.iter()
                .filter_map(|(g, c)| Some((g.clone(), c.as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default();
    let folder = folder.to_string();
    let explore = d.act(move |wb| {
        let Some(project) = wb.project_path() else {
            return;
        };
        let name = project.rsplit('/').next().unwrap_or(&project).to_string();
        let mut f = sandhill_proto::MeasureFacts::new(Vec::new(), true, false);
        f.one_row_is = Some(sandhill_proto::Known::told(if blocks {
            sandhill_proto::OneRowIs::Experiment
        } else {
            sandhill_proto::OneRowIs::Sample
        }));
        f.control = reference.clone().map(sandhill_proto::Known::told);
        f.values_name = Some(sandhill_proto::Known::told(format!(
            "{values}, fold of {}",
            reference.as_deref().unwrap_or("the reference group")
        )));
        f.compare_as = sandhill_proto::CompareAs::Ratios;
        if tukey {
            f.compare = sandhill_proto::CompareWith::Pairs;
            f.pairs = pairs.clone();
            f.correction = Some("tukey".into());
        }
        f.options.colours = colours.clone();
        if let Some(own) = wb.guided_analysis().and_then(|a| a.figure_colours) {
            for (g, c) in own.groups {
                f.options.colours.insert(g, c);
            }
        }
        f.from_guide = Some(sandhill_proto::FromGuide {
            guide: guide.into(),
            project: name,
            folder: project.clone(),
            groups_from: "Your samples".into(),
            measures_from: if guide == "RT-qPCR" {
                "Targets"
            } else {
                "Bands"
            }
            .into(),
        });
        wb.explore_from_guide(format!("{project}/{folder}/{file}"), f);
    });
    Some(
        button_row(
            small_button("Explore This Table", Kind::Plain, true, move || explore())
                .test_id("guide-explore-table"),
            format!(
                "Opens these {samples} samples in Explore a Table, one column for each target, with the groups and the test filled in. This step’s result stays as it is."
            ),
        )
        .max_w(px(1100.0)),
    )
}

/// A button and what it does, beside it (Explore This Table, Show in
/// Finder, a blot's files): the line wraps in what the button leaves of the
/// column.
pub(in crate::quick::guided) fn button_row(button: View, does: impl Into<String>) -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .child(button.flex_shrink_0())
        .child(muted(does).flex_shrink(1.0).min_w(px(0.0)))
}
