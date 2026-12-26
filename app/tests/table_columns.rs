//! A data frame's table (the Console's, a cell's, a chunk's and an h5ad
//! file's are one) shows each text whole wherever there is room for it, at
//! every size General offers (Juanjose, 2026-12-26: at Interface size 18 a
//! column of 22.8 read "22…", its width worked out from the code size and
//! its text drawn at the interface's). Laid out by the Mac's own text
//! engine, so the letters are as wide as on screen.

use crate::common;

use std::time::Duration;

use nsh_core::{platform::Os, prelude::*};
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, windowed_root};
use sandhill::cells::output_table;
use sandhill::look;
use sandhill::notebook::html_table::Table;
use sandhill::settings::{self, CODE_SIZES, Typography, UI_SIZES};

const NAMES: [&str; 4] = ["#", "bmi", "p_val_adj", "cell_type"];
const ROWS: [[&str; 4]; 3] = [
    ["1", "22.8", "0.30000000000000004", "CD14+ monocytes"],
    ["2", "7", "-1.2345678901234e-105", "β-T 细胞"],
    ["TTAGGCAACAGGCTAA-1", "1234.5", "NA", LONG],
];
/// Longer than a column starts (28 digits).
const LONG: &str = "CD14+ monocytes, stimulated with interferon beta for 6 hours";

/// The sizes to try: every Interface size at every code size, then each
/// Interface size in a code font with a space in its name. The Interface
/// size changes at each step.
fn sizes() -> Vec<(f32, f32, Option<&'static str>)> {
    let all = |range: std::ops::RangeInclusive<f32>| {
        (*range.start() as u8..=*range.end() as u8).map(f32::from)
    };
    let every = all(CODE_SIZES).flat_map(|code| all(UI_SIZES).map(move |ui| (ui, code, None)));
    every
        .chain(all(UI_SIZES).map(|ui| (ui, 14.0, Some("Courier New"))))
        .collect()
}

#[component]
fn Tables() -> impl IntoElement {
    let table = || Table {
        // The kernel's row names have no name of their own.
        columns: [""]
            .iter()
            .chain(&NAMES[1..])
            .map(|s| s.to_string())
            .collect(),
        rows: ROWS.map(|r| r.map(str::to_string).to_vec()).to_vec(),
        caption: None,
    };
    let at = |id: &str, room: f32| view().test_id(id).w(px(room)).child(output_table(table()));
    // Every text again with all the room it wants, in the table's font.
    let mut whole = view().test_id("whole").w(px(2000.0)).items_start();
    let texts = NAMES.map(|name| (name, FontWeight::SEMIBOLD)).into_iter();
    for (value, weight) in texts.chain(ROWS.as_flattened().iter().map(|v| (*v, FontWeight::NORMAL)))
    {
        whole = whole.child(
            text(value)
                .font_family(look::mono_family)
                .text_size(move || px(look::small()))
                .font_weight(weight),
        );
    }
    let next = signal(0_usize);
    view()
        .child(
            view()
                .test_id("next")
                .w(px(40.0))
                .h(px(20.0))
                .on_press(move || {
                    let (ui_size, code_size, font) = sizes()[next.get_untracked()];
                    next.update(|n| *n += 1);
                    settings::save_typography(&Typography {
                        code_font: font.map(str::to_string),
                        code_size,
                        ui_size,
                        italic: false,
                        ligatures: false,
                    });
                }),
        )
        .child(at("roomy", 1600.0))
        .child(at("narrow", 300.0))
        .child(whole)
}

#[test]
fn a_tables_text_is_whole_where_there_is_room_at_every_size() {
    if common::ran_apart() {
        return;
    }
    let home = tempfile::tempdir().unwrap();
    // SAFETY: this is the only test in the process and the app has not started.
    unsafe { std::env::set_var("HOME", home.path()) };
    std::fs::create_dir_all(home.path().join(sandhill_proto::APP_PATH)).unwrap();
    let mut config = EngineConfig::new(windowed_root::<Tables>());
    config.environment.os = Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(2000.0), px(1400.0));
    let mut app =
        Headless::start_with_text_engine(config, nsh_platform_macos::CoreTextEngine::default)
            .unwrap();
    let wait = Duration::from_secs(5);
    app.wait_for_within("id:whole", wait).unwrap();

    let mut cut = Vec::new();
    for (ui, code, font) in sizes() {
        app.press("id:next").unwrap();
        app.wait_until("the table's text at the new size", wait, |s| {
            ["roomy", "narrow", "whole"].iter().all(|at| {
                let style = s.span_style(&format!("id:{at} >> text:22.8")).unwrap();
                style.font_size.0 == ui - 2.0
            })
        })
        .unwrap();
        let screen = app.screen();
        let width = |at: &str, value: &str| {
            let found = screen.layout(&format!("id:{at} >> text:{value}"));
            found.unwrap().unwrap().bounds.size.width.0
        };
        for value in NAMES.iter().chain(ROWS.as_flattened()) {
            let whole = width("whole", value);
            for at in ["roomy", "narrow"] {
                let room = width(at, value);
                // Only the long text is cut, and only where the table is
                // already wider than its place.
                if room < whole && !(at == "narrow" && *value == LONG) {
                    cut.push(format!(
                        "{value} at {ui}, code {code} {font:?}, {at}: {room} of {whole}"
                    ));
                }
            }
        }
        assert!(
            width("narrow", LONG) < width("whole", LONG),
            "one long text doesn't make a narrow table wider: {ui}, {code}"
        );
    }
    assert!(
        cut.is_empty(),
        "{} cut: {:#?}",
        cut.len(),
        &cut[..cut.len().min(12)]
    );
}
