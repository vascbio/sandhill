//! Save as Figure… on the map's tab: its button, and the popup that shows
//! the code before R or Python draws
//! (`docs/design/done/cell-map-plan.md`, 5.6; `docs/design/ui/cell-map/`).

use std::rc::Rc;

use nsh_core::prelude::*;

use super::{Map, saving::Popup};
use crate::{
    look,
    panes::side::{icon_action, note},
    welcome::widgets::{Kind, Size, button},
    workbench::Workbench,
};

/// The popup's width: most lines of the code without a break, at the usual
/// size.
const POPUP: f32 = 660.0;
/// The most room the code takes before it scrolls.
const CODE: f32 = 300.0;

pub(super) fn figure_button(wb: &Workbench, map: &Map) -> impl IntoElement + use<> {
    let (wb, map) = (wb.clone(), map.clone());
    icon_action("cellmap.figure", "Save as Figure…")
        .test_id("cell-map-figure")
        .on_press(move || map.open_figure(&wb))
}

/// The popup over the map's upper right, under the button that opened it.
pub(super) fn figure_popup(wb: &Workbench, map: &Map) -> impl IntoElement + use<> {
    let (wb, map) = (wb.clone(), map.clone());
    let figure = map.0.picking.figure;
    dynamic(move || {
        let popup = figure.get()?;
        Some(
            view()
                .absolute()
                .left(px(look::GAP_8))
                .right(px(look::GAP_8))
                .top(px(look::GAP_8))
                .bottom(px(look::GAP_8))
                .items_end()
                .pointer_events(PointerEvents::BoxNone)
                .child(card(&wb, &map, &popup)),
        )
    })
}

fn card(wb: &Workbench, map: &Map, popup: &Rc<Popup>) -> View {
    let p = look::palette();
    let language = popup.language();
    let (running, error) = (popup.running, popup.error);
    let draft = {
        let (map, popup) = (map.clone(), popup.clone());
        computed(move || map.draft(&popup))
    };
    let closes = map.clone();
    let close = move || closes.close_figure();
    let cancel = close.clone();
    on_key("escape", move |_| close());
    let code = view()
        .p(px(look::GAP_8))
        .rounded(px(look::CODE_RADIUS))
        .bg(look::liquid::inset(p.chunk))
        .child(
            scroll().max_h(px(CODE)).child(
                text(move || draft.get().map(|d| d.code).unwrap_or_default())
                    .font_family(look::mono_family)
                    .text_size(move || px(look::code()))
                    .select_text()
                    .test_id("cell-map-figure-code"),
            ),
        );
    let line = move |words: String| note(words, p.muted);
    let run = (wb.clone(), map.clone());
    look::float_on(view(), look::RADIUS)
        .w(px(POPUP))
        .max_w(relative(1.0))
        .max_h(relative(1.0))
        .test_id("cell-map-figure-popup")
        // A press inside it is not one on the map under it.
        .on_press(|| {})
        .child(
            scroll().child(
                view()
                    .p(px(look::GAP_12))
                    .gap(px(look::GAP_8))
                    .child(
                        text("Save as Figure".to_string())
                            .text_size(move || px(look::label()))
                            .text_color(p.text)
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(line(format!(
                        "{language} draws what the map shows now, on white. The figure opens in \
                         the plot window, which saves it"
                    )))
                    .child(dynamic(move || {
                        draft.get()?.fades.then(|| {
                            line("Cells you did not pick are faded in it, as on the map".into())
                                .test_id("cell-map-figure-fades")
                        })
                    }))
                    .child(code)
                    .child(dynamic(move || {
                        let d = draft.get()?;
                        let file = d.file?;
                        Some(line(format!(
                            "The picked cells go into a new file, {file}, in {}",
                            d.folder
                        )))
                    }))
                    .child(dynamic(move || {
                        let why = error.get().or_else(|| draft.get()?.lacks)?;
                        Some(note(why, p.err).test_id("cell-map-figure-error"))
                    }))
                    .child(
                        view()
                            .flex_row()
                            .justify_end()
                            .gap(px(look::GAP_8))
                            .child(
                                button("Cancel", None, Kind::Plain, Size::Row)
                                    .test_id("cell-map-figure-cancel")
                                    .on_press(cancel),
                            )
                            .child(dynamic(move || {
                                let off = running.get()
                                    || draft.with(|d| d.as_ref().is_none_or(|d| d.lacks.is_some()));
                                let run = run.clone();
                                let draw = button("Draw", None, Kind::Primary, Size::Row)
                                    .test_id("cell-map-figure-draw");
                                if off {
                                    draw.opacity(0.5)
                                } else {
                                    draw.on_press(move || run.1.draw_figure(&run.0))
                                }
                            })),
                    ),
            ),
        )
}
