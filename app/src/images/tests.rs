//! The image view drawn without a window (`nsh_testing`): an analysis's
//! field with its strip, a file from Files, and the tab without
//! `sandhill-imaging`. No daemon runs: the open replies and tiles are put
//! in place as the daemon would send them.

use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use sandhill_proto::{
    ImageChannelUse, ImageLayer, ImageMarker, ImageOpen, ImageProjection, ImageRange, ImageSource,
    ProjectInfo,
};

use super::geometry::{self, TileAt};
use super::strip::tests::imaging;
use super::tiles::{Tile, TileKey};
use super::words::tests::{channel, field};
use super::{Doc, Opened, State};
use crate::workbench::Workbench;

const LIMIT: Duration = Duration::from_secs(10);
const PROJECT: &str = "/data/tumour-vessels";

fn app<C: Component>(width: f32, height: f32) -> Headless
where
    C::Props: Default,
{
    let mut config = EngineConfig::new(nsh_testing::windowed_root::<C>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(width), px(height));
    Headless::start(config).unwrap()
}

/// A selector for a text holding `text`.
fn text_contains(text: &str) -> String {
    let mut selector = String::from("text:/");
    for ch in text.chars() {
        if r"\.+*?()|[]{}^$/".contains(ch) {
            selector.push('\\');
        }
        selector.push(ch);
    }
    selector.push('/');
    selector
}

fn has(app: &Headless, line: &str) {
    let query = text_contains(line);
    assert!(
        app.screen().matches(&query).unwrap(),
        "{line} in {:?}",
        app.screen().texts()
    );
}

fn lacks(app: &Headless, line: &str) {
    let query = text_contains(line);
    assert!(!app.screen().matches(&query).unwrap(), "{line}");
}

fn range(low: f64, high: f64) -> ImageRange {
    ImageRange { low, high }
}

/// A tile of `w` × `h` values from `value(x, y)`.
fn tile(w: u32, h: u32, value: impl Fn(u32, u32) -> f32) -> Tile {
    let mut values = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            values.push(value(x, y));
        }
    }
    Tile {
        width: w,
        height: h,
        values: values.into(),
    }
}

/// Every channel's coarse tile, and the full-resolution tile around
/// pixel (412, 288) with `values` (one per channel).
fn fill_tiles(wb: &Workbench, opened: &Opened, values: &[f32]) {
    let f = &opened.field;
    for at in geometry::all_tiles(f.width, f.height, opened.tile, opened.coarse()) {
        let (w, h) = at.pixels();
        for c in 0..f.channels.len() as u32 {
            wb.images.tiles.insert(
                TileKey::new(opened, ImageLayer::Finding, c, at),
                tile(w, h, |x, y| ((x * 13 + y * 7 + c * 400) % 4096) as f32),
            );
        }
    }
    let at = TileAt {
        level: 0,
        tx: 1,
        ty: 1,
        x: 256,
        y: 256,
        w: 256,
        h: 256,
    };
    for (c, v) in values.iter().enumerate() {
        wb.images.tiles.insert(
            TileKey::new(opened, ImageLayer::Finding, c as u32, at),
            tile(256, 256, |_, _| *v),
        );
    }
}

/// What the test reads back: the document's state, as the check aid logs
/// it, with the tabs.
fn state_line(wb: &Workbench, doc: &Doc) -> View {
    let (wb, doc) = (wb.clone(), doc.clone());
    view().test_id("state").child(dynamic(move || {
        let _ = (
            doc.on.get(),
            doc.same.get(),
            doc.ranges.get(),
            doc.values.get(),
            doc.rel.get(),
            doc.state.get(),
            wb.tabs.get(),
        );
        text(format!(
            "{} · tabs {}",
            super::view::describe(&wb, &doc),
            wb.tabs.get().join(",")
        ))
    }))
}

/// The drawings' P01_T field 3 in an analysis: the reply as `open_image`
/// gives it (the markers' names, the shared ranges), its record (the
/// files' own names), and its tiles.
fn analysis_doc(wb: &Workbench) -> Doc {
    wb.project.set(Some(ProjectInfo {
        path: PROJECT.into(),
        real_path: None,
        name: "tumour-vessels".into(),
        opened_ms: 0,
        exists: true,
        state: serde_json::Value::Null,
        trusted: true,
    }));
    let mut record = imaging();
    record.channel_map = vec![
        ImageMarker {
            marker: "DAPI".into(),
            use_as: ImageChannelUse::Nuclei,
            colour: None,
            source_channels: Default::default(),
        },
        ImageMarker {
            marker: "CD31".into(),
            use_as: ImageChannelUse::Marker,
            colour: None,
            source_channels: Default::default(),
        },
        ImageMarker {
            marker: "αSMA".into(),
            use_as: ImageChannelUse::Marker,
            colour: None,
            source_channels: Default::default(),
        },
    ];
    for f in &mut record.fields {
        f.channels = vec![
            channel("DAPI", "#596bff", 12),
            channel("AF488", "#39df69", 12),
            channel("AF647", "#ff5273", 12),
        ];
    }
    let mut shown = record
        .fields
        .iter()
        .find(|f| f.id == "P01_T-3")
        .unwrap()
        .clone();
    shown.channels = vec![
        channel("DAPI", "#596bff", 12),
        channel("CD31", "#39df69", 12),
        channel("αSMA", "#ff5273", 12),
    ];
    shown.ranges = vec![
        range(80.0, 2900.0),
        range(120.0, 3500.0),
        range(70.0, 2000.0),
    ];
    let rel = "data/P01_T_field03.czi";
    wb.tabs.set(vec![rel.to_string()]);
    wb.open_file.set(Some(rel.to_string()));
    let doc = Doc::new(wb, rel, &format!("{PROJECT}/{rel}"));
    doc.project.set(Some(PROJECT.into()));
    doc.set_record(Some(record), &[]);
    let source = ImageSource::Analysis {
        project: PROJECT.into(),
        field: "P01_T-3".into(),
    };
    let opened = Rc::new(
        Opened::from_reply(
            source,
            ImageOpen::Ready {
                fields: vec![shown],
                ranges: vec![
                    range(96.0, 3210.0),
                    range(140.0, 3870.0),
                    range(88.0, 2140.0),
                ],
                projection: ImageProjection::Projection,
                group: Some("Tumour".into()),
                tile_size: 256,
            },
        )
        .unwrap(),
    );
    fill_tiles(wb, &opened, &[1836.0, 4095.0, 412.0]);
    wb.images.remember(opened.clone());
    super::take(&doc, opened);
    wb.images.doc.set(Some(doc.clone()));
    doc
}

#[component]
fn InAnalysis() -> impl IntoElement {
    let wb = Workbench::new("lab-server".into());
    let doc = analysis_doc(&wb);
    view()
        .size_full()
        .child(super::bar::bar(&wb).h(px(30.0)))
        .child(view().flex_1().child(super::image_view(&wb)))
        .child(state_line(&wb, &doc))
}

#[test]
fn an_analysis_field_shows_its_channels_z_stack_strip_and_values() {
    let mut app = app::<InAnalysis>(1300.0, 860.0);
    app.wait_for_within("id:image-canvas", LIMIT).unwrap();
    // The bar: the place, and the zoom tools.
    has(&app, "P01_T · field 3 of 3");
    has(&app, "· P01_T_field03.czi");
    for id in ["image-fit", "image-actual-size", "image-zoom", "image-hand"] {
        assert!(app.screen().matches(&format!("id:{id}")).unwrap(), "{id}");
    }
    // Channels: the markers' names with the files' own, their uses, the
    // same range for every field from the analysis.
    for line in [
        "Channels",
        "DAPI",
        "CD31",
        "AF488",
        "αSMA",
        "AF647",
        "Nuclei",
        "Marker",
        "of 0 to 4,095",
        "3,210",
        "3,870",
        "2,140",
        "The same range for every field, from all fields’ darkest and brightest 0.1%. Brightness here is for looking only; it never changes the numbers.",
        "Same for every field",
    ] {
        has(&app, line);
    }
    // Z: the projection of an 11 µm stack, the slices summed one-based,
    // and the warning.
    has(&app, "Maximum projection of 12 slices (11 µm)");
    has(&app, "the sum of slices 3 to 10");
    has(&app, "Thicker than 10 µm");
    lacks(&app, "This field");
    // The facts, the scale bar (a sixth of 317 µm), and the strip.
    has(&app, "P01_T · Tumour · 0.31 µm per pixel · 12-bit");
    has(&app, "50 µm");
    has(&app, "All fields");
    has(&app, "Next Flagged");
    for id in ["P01_N-1", "P01_T-3", "P02_T-1"] {
        assert!(
            app.screen()
                .matches(&format!("id:image-thumb-{id}"))
                .unwrap(),
            "{id}"
        );
    }
    // The strip is 92 points high (`strip`), its thumbnails whole in it.
    let strip = app.screen().layout("id:image-strip").unwrap().unwrap();
    assert_eq!(strip.bounds.size.height.0, super::thumbs::STRIP_H);
    let thumb = app
        .screen()
        .layout("id:image-thumb-P01_N-1")
        .unwrap()
        .unwrap();
    assert!(!thumb.clipped, "{thumb:?}");
    assert_eq!(thumb.bounds.size.height.0, super::thumbs::THUMB);
    let bottom = |b: &nsh_core::geometry::Bounds<Points>| b.origin.y.0 + b.size.height.0;
    assert!(
        bottom(&thumb.bounds) <= bottom(&strip.bounds) + 0.5,
        "{thumb:?} {strip:?}"
    );
    // The pointer rests on (412, 288): its values come from the
    // full-resolution tiles in the app, the saturated one included.
    app.press("id:image-canvas").unwrap();
    app.wait_for_within("id:image-readings", LIMIT).unwrap();
}

#[component]
fn PointerAndBrightness() -> impl IntoElement {
    let wb = Workbench::new("lab-server".into());
    let doc = analysis_doc(&wb);
    doc.pointer.set(Some((412, 288)));
    view()
        .size_full()
        .child(view().flex_1().child(super::image_view(&wb)))
        .child(state_line(&wb, &doc))
}

#[test]
fn values_read_from_tiles_and_brightness_changes_stay_in_the_app() {
    let mut app = app::<PointerAndBrightness>(1300.0, 860.0);
    app.wait_for_within("text:x 412 · y 288", LIMIT).unwrap();
    has(&app, "1,836");
    has(&app, "4,095");
    has(&app, "values 1,836, 4,095, 412");
    // A channel switched off.
    app.press("id:image-channel-2").unwrap();
    app.wait_for_within(&text_contains("channel 2 CD31 off"), LIMIT)
        .unwrap();
    // Auto fits this field and is no longer the same for every field.
    app.press("id:image-auto").unwrap();
    app.wait_for_within(&text_contains("same false"), LIMIT)
        .unwrap();
    has(&app, "channel 1 DAPI on 80..2,900 of 4,095");
    has(&app, "This field’s own range");
    // Ticked again: the analysis's shared ranges.
    app.press("id:image-same").unwrap();
    app.wait_for_within(&text_contains("channel 1 DAPI on 96..3,210"), LIMIT)
        .unwrap();
    has(&app, "same true");
}

#[test]
fn the_strip_and_keys_move_the_tab_between_fields() {
    let mut app = app::<InAnalysis>(1300.0, 860.0);
    app.wait_for_within("id:image-thumb-P02_N-2", LIMIT)
        .unwrap();
    // A thumbnail: the tab takes that field's file name.
    app.press("id:image-thumb-P02_N-2").unwrap();
    app.wait_for_within(&text_contains("tabs data/P02_N_field02.czi"), LIMIT)
        .unwrap();
    // The bar names it at once, before its picture comes.
    has(&app, "P02_N · field 2 of 3");
    has(&app, "· P02_N_field02.czi");
    // The view takes the keyboard; → goes on.
    app.press("id:image-canvas").unwrap();
    app.press_key("right").unwrap();
    app.wait_for_within(&text_contains("tabs data/P02_N_field03.czi"), LIMIT)
        .unwrap();
}

#[component]
fn FromFiles() -> impl IntoElement {
    let wb = Workbench::new("lab-server".into());
    let rel = "data/HUVEC_ctrl_01.nd2";
    wb.tabs.set(vec![rel.to_string()]);
    let doc = Doc::new(&wb, rel, &format!("/data/cells-pilot/{rel}"));
    let mut f = field("f1-1", "");
    f.width = 2048;
    f.height = 2048;
    f.slices = 1;
    f.pixel_x_um = Some(0.33);
    f.channels = vec![
        channel("DAPI", "#3d6dff", 16),
        channel("FITC", "#2bff4f", 16),
    ];
    f.planes.truncate(2);
    f.ranges = vec![range(210.0, 9800.0), range(380.0, 14200.0)];
    f.serial_settings
        .insert("objective".into(), "Plan Apo λ 20×/0.75".into());
    let mut second = f.clone();
    for p in &mut second.planes {
        p.series = 1;
    }
    let source = ImageSource::File {
        path: format!("/data/cells-pilot/{rel}"),
        series: 0,
    };
    let opened = Rc::new(
        Opened::from_reply(
            source,
            ImageOpen::Ready {
                fields: vec![f, second],
                ranges: vec![range(210.0, 9800.0), range(380.0, 14200.0)],
                projection: ImageProjection::Projection,
                group: None,
                tile_size: 256,
            },
        )
        .unwrap(),
    );
    fill_tiles(&wb, &opened, &[6412.0, 3950.0]);
    super::take(&doc, opened);
    wb.images.doc.set(Some(doc.clone()));
    view()
        .size_full()
        .child(super::bar::bar(&wb).h(px(30.0)))
        .child(view().flex_1().child(super::image_view(&wb)))
}

#[test]
fn a_file_from_files_says_what_it_is_and_has_no_strip() {
    let mut app = app::<FromFiles>(1300.0, 860.0);
    app.wait_for_within("id:image-canvas", LIMIT).unwrap();
    has(&app, "HUVEC_ctrl_01.nd2");
    has(&app, "Not in an analysis");
    has(
        &app,
        "Each field’s range starts from its darkest and brightest 0.1%.",
    );
    lacks(&app, "Same for every field");
    has(&app, "of 0 to 65,535");
    has(&app, "This field");
    has(&app, "Nikon .nd2 · 1 of 2 positions · 2,048 × 2,048");
    has(&app, "0.33 µm per pixel · 16-bit · no z-stack");
    has(&app, "Plan Apo λ 20×/0.75");
    has(&app, "Read-only: Sandhill never writes to the file.");
    has(&app, "1 of 2 positions");
    assert!(!app.screen().matches("id:image-strip").unwrap());
    assert!(!app.screen().matches("id:image-z").unwrap());
}

#[component]
fn Missing() -> impl IntoElement {
    let wb = Workbench::new("lab-server".into());
    let rel = "data/HUVEC_ctrl_01.nd2";
    wb.tabs.set(vec![rel.to_string()]);
    let doc = Doc::new(&wb, rel, &format!("/data/cells-pilot/{rel}"));
    doc.state.set(State::NeedsImaging);
    wb.images.doc.set(Some(doc.clone()));
    view()
        .size_full()
        .child(super::bar::bar(&wb).h(px(30.0)))
        .child(view().flex_1().child(super::image_view(&wb)))
}

#[test]
fn without_the_readers_the_tab_offers_them_and_their_review() {
    let mut app = app::<Missing>(1100.0, 600.0);
    app.wait_for_within("id:image-message", LIMIT).unwrap();
    has(&app, "HUVEC_ctrl_01.nd2");
    has(&app, "· Nikon microscope file");
    has(&app, "Sandhill can’t show this file yet");
    has(
        &app,
        "Nikon .nd2 files are read with sandhill-imaging, which isn’t on lab-server yet: made once, for every microscope file and the immunofluorescence Guide.",
    );
    has(&app, "Make sandhill-imaging…");
    has(&app, "Open in the Default App");
    // Its review shows in the tab: the Guide's, read for this device
    // (none here, without a daemon).
    app.press("id:image-make").unwrap();
    app.wait_for_within("id:image-review", LIMIT).unwrap();
    has(&app, "Reading what sandhill-imaging needs…");
}

/// A channel the analysis marks Not used (a transmitted-light T-PMT)
/// starts switched off, found by the marker's name the daemon gave it or,
/// when every marker matched, by its place; from Files every channel is
/// on.
#[test]
fn channels_not_used_start_switched_off() {
    let mut f = field("f1", "P01_T");
    f.channels.push(channel("T-PMT", "#ffffff", 12));
    f.planes.push(f.planes[0].clone());
    let opened = Opened::from_reply(
        ImageSource::Analysis {
            project: PROJECT.into(),
            field: "f1".into(),
        },
        ImageOpen::Ready {
            fields: vec![f],
            ranges: Vec::new(),
            projection: ImageProjection::Projection,
            group: None,
            tile_size: 256,
        },
    )
    .unwrap();
    let marker = |name: &str, use_as| ImageMarker {
        marker: name.into(),
        use_as,
        colour: None,
        source_channels: Default::default(),
    };
    let mut record = imaging();
    record.channel_map = vec![
        marker("DAPI", ImageChannelUse::Nuclei),
        marker("CD31", ImageChannelUse::Marker),
        marker("αSMA", ImageChannelUse::Marker),
        marker("T-PMT", ImageChannelUse::NotUsed),
    ];
    assert_eq!(
        opened.starts_on(Some(&record)),
        vec![true, true, true, false]
    );
    assert_eq!(
        opened.uses(Some(&record))[3],
        Some(ImageChannelUse::NotUsed)
    );
    // Markers without names: by place, as every marker matched.
    for m in &mut record.channel_map {
        m.marker.clear();
    }
    assert_eq!(
        opened.starts_on(Some(&record)),
        vec![true, true, true, false]
    );
    assert_eq!(opened.starts_on(None), vec![true; 4]);
    assert_eq!(
        super::words::channel_use(Some(ImageChannelUse::NotUsed)),
        "Not used"
    );
}

/// Channels changing what a channel is for moves its tick; a tick set by
/// hand stays while its use does not change.
#[test]
fn ticks_follow_channels_not_used() {
    use ImageChannelUse::{Marker, NotUsed};
    let before = [Some(Marker), Some(Marker), Some(NotUsed)];
    let after = [Some(Marker), Some(NotUsed), Some(Marker)];
    assert_eq!(
        super::follow_uses(vec![false, true, false], &before, &after),
        Some(vec![false, false, true])
    );
    assert_eq!(
        super::follow_uses(vec![false, true, false], &before, &before),
        None
    );
    // From Files (no analysis yet) to Channels saved.
    assert_eq!(
        super::follow_uses(
            vec![true; 3],
            &[None; 3],
            &[Some(Marker), None, Some(NotUsed)]
        ),
        Some(vec![true, true, false])
    );
}

/// A tile from before the Guide changed the projection, the sharpest
/// slice, the slices summed or the channels' order is never shown again.
#[test]
fn tile_keys_follow_what_changes_the_pixels() {
    let f = field("f1", "P01_T");
    let v = Opened::version_of(&f, ImageProjection::Projection);
    assert_eq!(
        v,
        Opened::version_of(&f.clone(), ImageProjection::Projection)
    );
    assert_ne!(v, Opened::version_of(&f, ImageProjection::Sharpest));
    let mut g = f.clone();
    g.sharpest = 2;
    assert_ne!(v, Opened::version_of(&g, ImageProjection::Projection));
    let mut g = f.clone();
    g.sum_count = 4;
    assert_ne!(v, Opened::version_of(&g, ImageProjection::Projection));
    let mut g = f.clone();
    g.planes.swap(0, 1);
    assert_ne!(v, Opened::version_of(&g, ImageProjection::Projection));
    // Brightness ranges and names change no tile.
    let mut g = f;
    g.ranges.clear();
    g.channels[0].name = Some("Hoechst".into());
    assert_eq!(v, Opened::version_of(&g, ImageProjection::Projection));
}
