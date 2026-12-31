//! In code the caret stands exactly where the Mac draws each letter, beside
//! full-width marks and curly quotes too (2026-12-31: each full-width mark
//! put it a third of a letter further left, and the input method's candidates
//! with it). Scripts, notebook cells and the Console share this editor, so it
//! is tried by itself, laid out by the Mac's own text engine.
//!
//! Each place is checked against the same text laid out in one piece, as the
//! editor draws its rows. Only a Mac with Chinese among its languages had the
//! fault, so the test puts it among its own process's.

use std::{fmt::Display, sync::Mutex, time::Duration};

use nsh_base::editor::{EditorApi, EditorPosition, EditorRange};
use nsh_core::{
    Affinity, AttributedText, FontFamily, FontVariant, ResolvedTextStyle, TextEngine, TextPosition,
    ViewKind,
    element::ComponentRef,
    geometry::{Bounds, point, size},
    platform::{Locale, Os},
    prelude::*,
};
use nsh_engine::EngineConfig;
use nsh_platform_macos::{CODE_LIGATURES_OFF, CoreTextEngine};
use nsh_testing::{Headless, LayoutNode, windowed_root};
use sandhill::look;

use crate::common;

/// Lines of code as they are typed, the first two only English.
const CODE: [&str; 11] = [
    "counts <- c(1, 2, 3) |> mean()  # it's \"plain\" code",
    "counts <- c(1, 2, 3) |> mean()  # it's \"plain\" code, too long for a narrow window, != ->",
    "结果，很好。没有变化，真的没有。字",
    "，行首；行尾：",
    "（（测试））。ID、《书名》！真的？",
    "他说“很好”，然后‘走’了。",
    "x <- “a”  # 注释，有“引号”，it’s fine",
    "# see “Methods” below, it’s the user’s own",
    "print(\"平均值：\", x)  # 输出，保留两位小数（见图2）。",
    "　全角空格，在　中间，和行尾　",
    "# 数据：过滤（低质量的细胞）、标准化；然后聚类！再画图，标注，导出。每一步，都写下来：为什么，怎么做，结果如何？",
];

/// What the editor says: its font, where the caret stands before each letter
/// of each line and at its end, and the boxes of each line's rows.
#[derive(Default)]
struct Places {
    font: (SharedString, f32),
    carets: Vec<Vec<Point<Points>>>,
    rows: Vec<Vec<Bounds<Points>>>,
}

static PLACES: Mutex<Option<Places>> = Mutex::new(None);

/// The UTF-16 offsets before each letter of `text` and at its end.
fn stops(text: &str) -> Vec<u32> {
    let mut at = 0;
    let mut stops = vec![0];
    for c in text.chars() {
        at += c.len_utf16() as u32;
        stops.push(at);
    }
    stops
}

/// Fills in [`PLACES`], once the editor knows where it is.
fn report(api: ComponentRef<nsh_base::Editor>) {
    let editor = api.api::<EditorApi>().unwrap();
    if editor.caret_bounds().is_none() {
        return;
    }
    let mut places = Places {
        font: (look::mono_family(), look::code()),
        ..Default::default()
    };
    for (line, text) in CODE.iter().enumerate() {
        let position = |column| EditorPosition::new(line as u32, column);
        let stops = stops(text);
        let caret = |at: &u32| {
            let place = editor.range_bounds(EditorRange::new(position(*at), position(*at)));
            place[0].page_bounds.origin
        };
        places.carets.push(stops.iter().map(caret).collect());
        let whole = EditorRange::new(position(0), position(*stops.last().unwrap()));
        let rows = editor.range_bounds(whole);
        places
            .rows
            .push(rows.iter().map(|r| r.page_bounds).collect());
    }
    *PLACES.lock().unwrap() = Some(places);
}

#[component]
fn Code() -> impl IntoElement {
    let narrow = signal(false);
    let editor = sandhill::editor::code_editor("r", &CODE.join("\n"), |_| {});
    let api = editor.api;
    let button = |id: &str| view().test_id(id).w(px(20.0)).h(px(20.0));
    view()
        .child(button("report").on_press(move || report(api)))
        .child(button("narrow").on_press(move || narrow.set(true)))
        .child(
            view()
                .h(px(900.0))
                .w(move || px(if narrow.get() { 300.0 } else { 1200.0 }))
                .child(
                    editor
                        .element
                        .line_numbers(false)
                        .soft_wrap(move || narrow.get())
                        .test_id("code")
                        .size_full(),
                ),
        )
}

/// Where the Mac draws each letter of `row` and ends it, from its start.
fn drawn(engine: &CoreTextEngine, (family, points): &(SharedString, f32), row: &str) -> Vec<f32> {
    let mut text = AttributedText {
        no_wrap: true,
        max_lines: 1,
        locale: Locale::parse("en-US"),
        ..Default::default()
    };
    let style = ResolvedTextStyle {
        font_family: Some(FontFamily::new(family)),
        font_size: px(*points),
        font_weight: 400,
        font_variant: FontVariant(CODE_LIGATURES_OFF),
        ..Default::default()
    };
    text.push(row, style);
    let prepared = engine.prepare(&text);
    let room = engine.measure(&prepared, None);
    let layout = engine.layout(&prepared, size(room.width + px(50.0), room.height));
    let place = |at: &u32| {
        let at = TextPosition::new(*at, Affinity::Upstream);
        engine.caret_rect(&layout, at).unwrap().origin.x.0
    };
    stops(row).iter().map(place).collect()
}

/// Puts Chinese among the languages this process reads, after English.
fn read_chinese_too() {
    use objc2::{class, msg_send, rc::Retained, runtime::AnyObject};
    use objc2_foundation::{NSArray, NSDictionary, NSString, ns_string};
    let languages = NSArray::from_slice(&[ns_string!("en-US"), ns_string!("zh-Hans-US")]);
    let values: Retained<NSDictionary<NSString, NSArray<NSString>>> =
        NSDictionary::from_slices(&[ns_string!("AppleLanguages")], &[&*languages]);
    let domain = ns_string!("NSArgumentDomain");
    // SAFETY: documented methods of NSUserDefaults with the types they take;
    // this domain is the process's own and never saved.
    unsafe {
        let defaults: Retained<AnyObject> = msg_send![class!(NSUserDefaults), standardUserDefaults];
        let _: () = msg_send![&*defaults, removeVolatileDomainForName: domain];
        let _: () = msg_send![&*defaults, setVolatileDomain: &*values, forName: domain];
    }
}

fn places(app: &mut Headless) -> Places {
    loop {
        app.press("id:report").unwrap();
        if let Some(places) = PLACES.lock().unwrap().take() {
            return places;
        }
        app.wait(Duration::from_millis(20)).unwrap();
    }
}

/// Where the caret is on screen (its middle), and the field that hears what
/// is typed: the input method's candidates come up at it.
fn on_screen(app: &Headless) -> (f32, f32) {
    let nodes = app.screen().layout_nodes();
    let left = |found: &dyn Fn(&LayoutNode) -> bool| {
        let node = nodes.iter().find(|n| found(n)).unwrap();
        (node.bounds.origin.x.0, node.bounds.size.width.0)
    };
    let (caret, width) = left(&|n| n.test_id.as_deref() == Some("editor-caret"));
    (caret + width / 2.0, left(&|n| n.kind == ViewKind::Input).0)
}

/// Every place that is off.
#[derive(Default)]
struct Misses(Vec<String>);

impl Misses {
    fn say(&mut self, what: impl Display) {
        self.0.push(what.to_string());
    }

    /// What the editor says against what is drawn.
    fn check(&mut self, what: impl Display, said: f32, drawn: f32) {
        self.within(0.1, what, said, drawn);
    }

    /// The caret on screen stands on whole pixels.
    fn check_on_screen(&mut self, what: impl Display, seen: f32, drawn: f32) {
        self.within(0.5, what, seen, drawn);
    }

    fn within(&mut self, slack: f32, what: impl Display, x: f32, drawn: f32) {
        if (x - drawn).abs() > slack {
            self.say(format_args!("{what}: {:+.1}", x - drawn));
        }
    }
}

#[test]
fn the_caret_stands_where_each_letter_is_drawn() {
    if common::ran_apart() {
        return;
    }
    let home = tempfile::tempdir().unwrap();
    // SAFETY: this is the only test in the process and the app has not started.
    unsafe { std::env::set_var("HOME", home.path()) };
    std::fs::create_dir_all(home.path().join(sandhill_proto::APP_PATH)).unwrap();
    read_chinese_too();
    let engine = CoreTextEngine::default();
    let english = Locale::parse("en-US").unwrap();
    let mut config = EngineConfig::new(windowed_root::<Code>());
    config.environment.os = Os::MacOs;
    config.environment.locale = english;
    config.viewport = size(px(1300.0), px(1000.0));
    let mut app = Headless::start_with_text_engine(config, CoreTextEngine::default).unwrap();
    app.wait_for("id:code").unwrap();
    let mut misses = Misses::default();

    // Each line in one row.
    let wide = places(&mut app);
    let lines = CODE.map(|text| drawn(&engine, &wide.font, text));
    let left = wide.carets[0][0].x.0;
    let mut check_each = |places: &Places, when: &str| {
        for (line, xs) in lines.iter().enumerate() {
            for (i, x) in xs.iter().enumerate() {
                let before: String = CODE[line].chars().take(i).collect();
                let caret = places.carets[line][i].x.0 - left;
                misses.check(format_args!("{when}after {before:?}"), caret, *x);
            }
        }
    };
    check_each(&wide, "");

    // The Mac's language can change while Sandhill runs: in Chinese the marks
    // are closer together, and back in English all is as it was.
    app.set_environment("Chinese", |e| {
        e.locale = Locale::parse("zh-Hans-US").unwrap()
    })
    .unwrap();
    let end = |places: &Places| places.carets[4].last().unwrap().x.0;
    let closer = end(&wide) - end(&places(&mut app));
    app.set_environment("English", |e| e.locale = english)
        .unwrap();
    check_each(&places(&mut app), "back in English, ");
    if closer < 10.0 {
        misses.say(format_args!("in Chinese only {closer} points closer"));
    }

    // A press on either half of a letter puts the caret at that side of it.
    // Two lines take turns: presses close to each other would be a double one.
    let press = |app: &mut Headless, line: usize, x: f32| {
        let row = format!("text:{}", CODE[line]);
        app.press_at(&row, point(px(x), px(8.0))).unwrap();
    };
    for i in 0..CODE[2].chars().count().max(CODE[5].chars().count()) {
        for (part, side) in [(0.25, 0), (0.75, 1)] {
            for line in [2, 5] {
                let Some(letter) = lines[line].get(i..i + 2) else {
                    continue;
                };
                press(&mut app, line, letter[0] + part * (letter[1] - letter[0]));
                let (caret, field) = on_screen(&app);
                let what = format!("a press at {part} of letter {i} of {:?}", CODE[line]);
                misses.check_on_screen(&what, caret - left, letter[side]);
                misses.check_on_screen(format!("{what}, typed"), field - left, letter[side]);
            }
        }
    }

    // Down from English code goes to the letter drawn below, and Up back.
    for i in [5, 11, 14, 23] {
        let from = lines[1][i];
        press(&mut app, 1, from);
        app.press_key("down").unwrap();
        let far = |x: &&f32| (**x - from).abs();
        let below = lines[2].iter().min_by(|a, b| far(a).total_cmp(&far(b)));
        let what = format!("Down from letter {i} of the English line");
        misses.check_on_screen(&what, on_screen(&app).0 - left, *below.unwrap());
        app.press_key("up").unwrap();
        misses.check_on_screen(format!("{what}, and Up"), on_screen(&app).0 - left, from);
    }

    // What is selected is lit from its first letter to its last.
    for (line, to) in [(1, 20), (2, 11), (5, 7), (8, 24)] {
        let end = lines[line][to];
        press(&mut app, line, end);
        app.press_key("shift+cmd+left").unwrap();
        let lit = |n: &LayoutNode| {
            n.bounds.origin.y == wide.rows[line][0].origin.y
                && (n.bounds.origin.x.0 - left).abs() < 0.5
                && (n.bounds.size.width.0 - end).abs() <= 0.5
        };
        if !app.screen().layout_nodes().iter().any(lit) {
            let line = CODE[line];
            misses.say(format_args!("the first {to} letters of {line:?}, selected"));
        }
        app.press_key("right").unwrap();
    }

    // Wrapped, each row still says where its letters are, and none is drawn
    // past the editor's edge.
    app.press("id:narrow").unwrap();
    let narrow = loop {
        let now = places(&mut app);
        if now.rows[1].len() > 1 {
            break now;
        }
    };
    let editor = app.screen().layout("id:code").unwrap().unwrap().bounds;
    let room = editor.right().0 - left;
    for (line, carets) in narrow.carets.iter().enumerate() {
        let letters: Vec<char> = CODE[line].chars().collect();
        let mut from = 0;
        while from < letters.len() {
            let same_row = |i: &usize| carets[*i].y == carets[from].y;
            let to = from + (from..letters.len()).take_while(same_row).count();
            let row: String = letters[from..to].iter().collect();
            let xs = drawn(&engine, &narrow.font, &row);
            for (caret, x) in carets[from..to].iter().zip(&xs) {
                misses.check(format_args!("in the row {row:?}"), caret.x.0 - left, *x);
            }
            let end = drawn(&engine, &narrow.font, row.trim_end());
            if end.last().is_some_and(|end| *end > room) {
                misses.say(format_args!("the row {row:?} is cut at the editor's edge"));
            }
            from = to;
        }
    }
    let Misses(misses) = misses;
    let some = &misses[..misses.len().min(20)];
    assert!(
        misses.is_empty(),
        "{} places are off: {some:#?}",
        misses.len()
    );
}
