//! The Guide's notes column (Juanjose, 2026-12-07, Q919 and Q920,
//! `docs/design/done/guide-side-columns-plan.md`): 30% of the step from
//! its title down, the step's opening lines wrapping in the middle
//! column, the notes under the results below a 760-point step, and
//! figures two to a row up to 560 points. Drawn without a window at the
//! steps of real window sizes, through the same functions the Guides use
//! (the R, Python and reads pages' `beside_notes`, and the
//! immunofluorescence Guide's `split`).

use nsh_core::prelude::*;
use nsh_testing::Headless;

use super::images::view::{Do, card, explore_this_table};
use super::reads::view::{ok_line, samples_bar, top};
use super::view::{
    GUIDE_NOTES_SHARE, GUIDE_RESULT_SPLIT, NOTES_BESIDE_AI, beside_notes, column, figure_cell,
    notes_beside, plot_grid, prose, row, step_width,
};
use crate::guide::figures;
use crate::layout::{LEFT_WIDTH, RIGHT_PART, column_widths};
use crate::look;
use crate::quick::view::{gp, line, small_button};
use crate::welcome::widgets::Kind;

/// The single-cell Quality check's explanation in an analysis from FASTQ files.
const LONG: &str = "This step checks each cell. Read quality checks how the reads were counted and the cells found.";
/// A missing input's line; its Locate… button came after it, past 480.
const MISSING: &str =
    "data/counts.tsv is missing. Locate it, or put it back where it was, to run this step again.";

/// A drawn case: its name, the step's width, and which Guide's split.
struct Case {
    name: &'static str,
    step: f32,
    images: bool,
}

/// The step's width in a guided project's window `window` wide, the AI
/// shown or hidden (the left column hidden, as the guided layout opens).
fn step_in(window: f32, ai: bool) -> f32 {
    let (_, editor, _) = column_widths(window, false, true, ai, LEFT_WIDTH, RIGHT_PART);
    step_width(editor)
}

fn cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for images in [false, true] {
        let prefix = if images { "if" } else { "guide" };
        for (name, step) in [
            ("1470-ai", step_in(1470.0, true)),
            ("1512-ai", step_in(1512.0, true)),
            ("1650-ai", step_in(1650.0, true)),
            ("1512", step_in(1512.0, false)),
            ("2560-ai", step_in(2560.0, true)),
            ("2560", step_in(2560.0, false)),
            ("759", GUIDE_RESULT_SPLIT - 1.0),
            ("760", GUIDE_RESULT_SPLIT),
        ] {
            cases.push(Case {
                name: Box::leak(format!("{prefix}-{name}").into_boxed_str()),
                step,
                images,
            });
        }
    }
    cases
}

/// A card of the RT-qPCR, Western blot and immunofluorescence Guides, as
/// wide as it asks to be where there is room.
fn asked(id: &str, width: f32) -> View {
    card("With only one reference gene", width)
        .test_id(id)
        .child(line(LONG, gp().muted).test_id(&format!("{id}-text")))
}

/// One finished step: a title, the long line, a missing input with
/// Locate…, two figures, and a warning in the notes; a card in the middle
/// and two in the notes; Explore This Table with the line beside it.
fn step_view(case: &Case) -> View {
    let p = gp();
    let head = column()
        .child(
            text("Quality check")
                .text_size(move || px(look::title()))
                .line_height(look::title_line())
                .font_weight(FontWeight::SEMIBOLD)
                .test_id("title"),
        )
        .child(prose(LONG).test_id("long-line"))
        .child(top(LONG.into(), None))
        .child(ok_line(LONG).test_id("checklist-line"))
        .child(samples_bar(2, 4))
        .child(
            row()
                .child(line(MISSING, p.warn).max_w(px(480.0)))
                .child(small_button("Locate…", Kind::Plain, true, || {}).test_id("locate")),
        );
    let results = view()
        .gap(px(look::GAP_8))
        .min_w(px(0.0))
        .child(plot_grid(
            (1..=2)
                .map(|n| figure_cell().child(figures::frame().test_id(&format!("figure-{n}"))))
                .collect(),
        ))
        .child(asked("card-620", 620.0))
        .child(view().test_id("explore").children(explore_this_table(
            &Do(None),
            &serde_json::json!({"explore_file": "samples.csv"}),
            "results/qpcr",
            "RT-qPCR",
            "Relative expression",
            10,
        )));
    let notes = view()
        .min_w(px(0.0))
        .gap(px(look::GAP_8))
        .child(line("1 warning", p.text).test_id("first-note"))
        .child(asked("card-460", 460.0))
        .child(asked("card-200", 200.0))
        .child(line("What to look at", p.text));
    let wide = notes_beside(case.step);
    let page = if case.images {
        crate::quick::guided::images::view::split(wide, head, results, notes)
    } else {
        beside_notes(wide, head, results, notes)
    };
    view()
        .w(px(case.step))
        .flex_shrink_0()
        .test_id(case.name)
        .child(page)
}

#[component]
fn Steps() -> impl IntoElement {
    let mut all = view().items_start().gap(px(look::GAP_12));
    for case in cases() {
        all = all.child(step_view(&case));
    }
    all
}

struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    fn right(&self) -> f32 {
        self.x + self.w
    }
    fn bottom(&self) -> f32 {
        self.y + self.h
    }
}

fn place(app: &Headless, case: &str, id: &str) -> (Rect, bool) {
    let selector = if id.is_empty() {
        format!("id:{case}")
    } else {
        format!("id:{case} >> id:{id}")
    };
    let l = app
        .screen()
        .layout(&selector)
        .unwrap()
        .unwrap_or_else(|| panic!("{selector} isn't drawn"));
    let b = l.bounds;
    (
        Rect {
            x: b.origin.x.0,
            y: b.origin.y.0,
            w: b.size.width.0,
            h: b.size.height.0,
        },
        l.clipped,
    )
}

/// Reference genes' two cards were cut off at the right in a window 1650
/// wide with the AI open (Juanjose, 2026-12-22): every card is as wide as it
/// asks to be, or as its column, and its text wraps inside it.
#[test]
fn a_card_is_never_wider_than_its_column() {
    let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Steps>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(2400.0), px(12000.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for_within(
        "id:if-760 >> id:first-note",
        std::time::Duration::from_secs(10),
    )
    .unwrap();
    for case in cases() {
        let name = case.name;
        let (notes, middle) = if notes_beside(case.step) {
            (case.step * 0.3, case.step * 0.7 - look::GAP_12)
        } else {
            (case.step, case.step)
        };
        for (id, asked, column) in [
            ("card-620", 620.0_f32, middle),
            ("card-460", 460.0, notes),
            ("card-200", 200.0, notes),
        ] {
            let (card, clipped) = place(&app, name, id);
            near(card.w, asked.min(column), &format!("{name}: {id} width"));
            assert!(!clipped, "{name}: {id} is cut");
            let (text, clipped) = place(&app, name, &format!("{id}-text"));
            assert!(!clipped, "{name}: {id}'s text is cut");
            assert!(
                text.right() <= card.right() && text.bottom() <= card.bottom(),
                "{name}: {id}'s text leaves it"
            );
        }
    }
}

/// The line beside Explore This Table was cut off at the right in a window
/// 1650 wide with the AI open (Juanjose, 2026-12-22): it wraps inside its
/// column at every width, and its button stays whole.
#[test]
fn the_line_beside_explore_this_table_stays_in_its_column() {
    let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Steps>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(2400.0), px(12000.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for_within(
        "id:if-760 >> id:first-note",
        std::time::Duration::from_secs(10),
    )
    .unwrap();
    for case in cases() {
        let name = case.name;
        let middle = if notes_beside(case.step) {
            case.step * 0.7 - look::GAP_12
        } else {
            case.step
        };
        let (step, _) = place(&app, name, "");
        let (button, cut) = place(&app, name, "guide-explore-table");
        assert!(!cut && button.w > 100.0, "{name}: the button is cut");
        let selector = format!("id:{name} >> id:explore >> text:/^Opens these 10 samples /");
        let line = app.screen().layout(&selector).unwrap().unwrap();
        let right = line.bounds.origin.x.0 + line.bounds.size.width.0;
        assert!(!line.clipped, "{name}: the line is cut");
        assert!(
            right <= step.x + middle + 0.5,
            "{name}: the line ends {} past its column",
            right - step.x - middle
        );
        assert!(line.bounds.origin.x.0 >= button.right(), "{name}");
    }
}

fn near(got: f32, want: f32, what: &str) {
    assert!(
        (got - want).abs() <= 1.0,
        "{what}: {got}, want about {want}"
    );
}

#[test]
fn the_steps_of_the_three_windows() {
    // A guided project opens with the left column hidden; the AI is the
    // right column, two fifths of what the left one would leave (Q1728).
    // On a laptop the notes go under the results beside it.
    assert_eq!(step_in(1512.0, true), 755.0);
    assert_eq!(step_in(1512.0, false), 1256.0);
    assert_eq!(step_in(2560.0, true), 1384.0);
    assert_eq!(step_in(1470.0, true), 730.0);
    assert!(notes_beside(step_in(NOTES_BESIDE_AI, true)));
    assert!(!notes_beside(step_in(NOTES_BESIDE_AI - 12.0, true)));
    assert!(notes_beside(GUIDE_RESULT_SPLIT));
    assert!(!notes_beside(GUIDE_RESULT_SPLIT - 1.0));
    assert_eq!(GUIDE_NOTES_SHARE, 0.3);
    assert_eq!(figures::FIGURE_MAX_WIDTH, 560.0);
}

#[test]
fn notes_take_30_percent_from_the_title_and_nothing_crosses_into_them() {
    let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Steps>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(2400.0), px(12000.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for_within(
        "id:if-760 >> id:first-note",
        std::time::Duration::from_secs(10),
    )
    .unwrap();
    // Each picture's width, from the plan's table (Q920 A): two to a row,
    // each 49% of the middle column less its cell's padding, at most 560
    // in a row of at most 1126 (so at most about 544).
    let figure_width = |name: &str| match name {
        "1470-ai" => 349.7,
        "1512-ai" => 362.0,
        "1650-ai" => 273.6,
        "1512" => 416.9,
        "2560-ai" => 460.8,
        "2560" => 543.7,
        "759" => 363.9,
        "760" => 246.8,
        other => panic!("{other}"),
    };
    for case in cases() {
        let name = case.name;
        let short = name.split_once('-').unwrap().1;
        let (step, _) = place(&app, name, "");
        let (title, _) = place(&app, name, "title");
        let (notes, _) = place(&app, name, "first-note");
        let (long, long_clipped) = place(&app, name, "long-line");
        let (locate, locate_clipped) = place(&app, name, "locate");
        let (figure, _) = place(&app, name, "figure-1");
        near(
            figure.w,
            figure_width(short),
            &format!("{name}: figure width"),
        );
        assert!(figure.w <= figures::FIGURE_MAX_WIDTH, "{name}");
        assert!(!long_clipped && !locate_clipped, "{name}: wrapped, not cut");
        let middle_width = if notes_beside(case.step) {
            case.step * 0.7 - look::GAP_12
        } else {
            case.step
        };
        for id in [
            "long-line",
            "reads-top",
            "checklist-line",
            "reads-samples-bar",
        ] {
            let (line, clipped) = place(&app, name, id);
            assert!(!clipped, "{name}: {id} fits");
            near(line.x, title.x, &format!("{name}: {id} starts at the left"));
            near(
                line.w,
                middle_width.min(look::reading_measure()),
                &format!("{name}: {id} uses the reading width"),
            );
        }
        if case.step >= GUIDE_RESULT_SPLIT {
            // The right column: 30% of the step, at its right edge, from
            // the title down.
            let (column, _) = place(&app, name, "guide-step-notes");
            let (middle, _) = place(&app, name, "guide-step-middle");
            near(column.w, case.step * 0.3, &format!("{name}: notes width"));
            near(
                column.right(),
                step.right(),
                &format!("{name}: notes at the right"),
            );
            near(
                middle.w,
                case.step * 0.7 - look::GAP_12,
                &format!("{name}: middle width"),
            );
            near(
                notes.y,
                title.y,
                &format!("{name}: notes start beside the title"),
            );
            // The opening lines and Locate… stay in the middle column.
            assert!(
                long.right() <= middle.right() + 0.5,
                "{name}: the long line"
            );
            assert!(locate.right() <= middle.right() + 0.5, "{name}: Locate…");
            assert!(long.right() < column.x, "{name}");
            assert!(locate.right() < column.x, "{name}");
        } else {
            // Under the results, as wide as the step.
            assert!(
                notes.y >= figure.bottom(),
                "{name}: notes under the figures"
            );
            near(notes.x, step.x, &format!("{name}: notes at the left"));
            assert!(long.right() <= step.right() + 0.5, "{name}");
            assert!(locate.right() <= step.right() + 0.5, "{name}");
        }
    }
}
