//! The pictures written in a Quarto page's text show under their lines
//! (`docs/design/done/quarto-page-plan.md`, phase 5; Q601 B):
//!
//! - each at its own size, at most as wide as the page, its room there
//!   before it is drawn, also when the same file is written twice;
//! - at the width that `{width=…}` after it asks for;
//! - drawn anew when its file is written again, with the lines in view
//!   where they were;
//! - one that can't be shown says why, on one line.
//!
//! It doesn't use the internet: nsh's headless driver loads no picture.
//! Restricted Mode is in `quarto_web_restricted.rs`.

use std::fs;
use std::path::Path;
use std::time::Duration;

use nsh_core::geometry::{px, size};
use resvg::tiny_skia::Pixmap;

use crate::{common, support};

use support::left::{Screen, start};

const PAGE: &str = "id:quarto-page";
/// The room around a picture in its block.
const ROOM: f32 = 8.0;
const WEB: &str = "https://example.invalid/airway.png";

const TEXT: &str = "---
title: \"Airway muscle\"
---

# Dexamethasone

![Every gene, treated against not](figures/volcano.png)
Under the volcano plot.

![](figures/small.png) and ![once more](figures/small.png)
Under the small one.

![Not made yet](figures/gone.png)
Under the missing one.

## The rest

![Of another project](../outside.png)

![Without a lock](http://example.invalid/a.png)

![The whole slide](figures/slide.png)

![A paper](paper.pdf)

![No picture inside](figures/broken.png)

![From the web](https://example.invalid/airway.png)

```{python}
#| label: written
text = \"![In code](figures/code.png)\"
```

Under the chunk.
";

fn shown(line: &str) -> String {
    format!("{PAGE} >> text:{}", support::literal(line))
}

fn block(address: &str) -> String {
    format!("id:picture-{address}")
}

fn draw(path: &Path, width: u32, height: u32) {
    let picture = Pixmap::new(width, height).unwrap();
    fs::write(path, picture.encode_png().unwrap()).unwrap();
}

/// The start of a PNG that says it is `width` by `height`, and no more.
fn says(path: &Path, width: u32, height: u32) {
    let mut file = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    file.extend(width.to_be_bytes());
    file.extend(height.to_be_bytes());
    fs::write(path, file).unwrap();
}

fn files(project: &Path) {
    let figures = project.join("figures");
    fs::create_dir_all(&figures).unwrap();
    draw(&figures.join("volcano.png"), 2100, 1500);
    draw(&figures.join("small.png"), 300, 200);
    draw(&project.with_file_name("outside.png"), 30, 20);
    says(&figures.join("slide.png"), 30_000, 20_000);
    fs::write(figures.join("broken.png"), "no picture").unwrap();
    fs::write(project.join("paper.pdf"), "%PDF-1.4").unwrap();
    fs::write(project.join("other.txt"), "GAPDH\n").unwrap();
    fs::write(project.join("airway.qmd"), TEXT).unwrap();
}

trait Pictures {
    /// The width and height the picture at `address` is drawn at.
    fn drawn(&self, address: &str) -> Option<[f32; 2]>;
    fn draws(&mut self, address: &str, size: [f32; 2]);
    fn top(&self, line: &str) -> f32;
    fn go(&mut self, line: &str);
    /// The words in place of the picture at `address`.
    fn words(&mut self, address: &str, words: &str);
}

impl Pictures for Screen {
    fn drawn(&self, address: &str) -> Option<[f32; 2]> {
        let picture = format!("{} >> id:page-picture >> nth=0", block(address));
        let picture = self.app.screen().layout(&picture).ok()??;
        Some([
            picture.bounds.size.width.0.round(),
            picture.bounds.size.height.0.round(),
        ])
    }

    fn draws(&mut self, address: &str, size: [f32; 2]) {
        for _ in 0..200 {
            if self.drawn(address) == Some(size) {
                return;
            }
            self.app.wait(Duration::from_millis(50)).unwrap();
        }
        let texts = self.app.screen().texts();
        panic!(
            "{address}: {:?}, not {size:?}\n{texts:?}",
            self.drawn(address)
        );
    }

    fn top(&self, line: &str) -> f32 {
        self.at(&shown(line)).unwrap_or_else(|| panic!("{line}"))[0]
    }

    fn go(&mut self, line: &str) {
        let text = self.doc().text;
        let at = text.lines().position(|l| l == line);
        let at = at.unwrap_or_else(|| panic!("no line {line}"));
        self.say(&format!("caret 0 {at} 0"));
        self.wait_for(&shown(line));
    }

    fn words(&mut self, address: &str, words: &str) {
        self.wait_for(&format!(
            "{} >> text:{}",
            block(address),
            support::literal(words)
        ));
    }
}

#[test]
fn pictures_show_under_their_lines() {
    let Some(exe) = support::sandhilld() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = root.join("project");
    fs::create_dir_all(&project).unwrap();
    files(&project);
    let (mut s, mut serve) = start(&dir, &root, &exe, &project);
    let s = &mut s;
    s.app.press("text:airway.qmd").unwrap();
    s.wait_for(PAGE);

    s.app.set_viewport(size(px(1800.0), px(1300.0))).unwrap();

    // As wide as a plot, and the line under it is right under it.
    let volcano = "figures/volcano.png";
    s.draws(volcano, [720.0, 514.0]);
    let line = "![Every gene, treated against not](figures/volcano.png)";
    let gap = s.top("Under the volcano plot.") - s.top(line);
    assert!((gap - 20.0 - 514.0 - ROOM).abs() < 2.0, "{gap}");
    // The same file twice on one line: twice under it.
    s.go("Under the small one.");
    s.draws("figures/small.png", [300.0, 200.0]);
    let both = format!("{} >> id:page-picture", block("figures/small.png"));
    assert_eq!(s.app.screen().count(&both).unwrap(), 2);

    // What can't be shown says why.
    for (address, words) in [
        (
            "figures/gone.png",
            "No such file in this project: figures/gone.png",
        ),
        (
            "../outside.png",
            "Outside this project, so not shown: ../outside.png",
        ),
        (
            "http://example.invalid/a.png",
            "Only https:// pictures are loaded from the web: http://example.invalid/a.png",
        ),
        (
            "figures/slide.png",
            "Too large to show here (30,000 × 20,000 pixels): figures/slide.png",
        ),
        ("paper.pdf", "Not a kind of picture shown here: paper.pdf"),
        (
            "figures/broken.png",
            "Could not be read: figures/broken.png",
        ),
        (WEB, "Loading the picture…"),
    ] {
        let at = TEXT.lines().position(|line| line.contains(address));
        s.say(&format!("caret 0 {} 0", at.unwrap()));
        s.words(address, words);
    }
    s.app.fail_images(WEB).unwrap();
    s.words(WEB, &format!("Could not be loaded: {WEB}"));
    s.go("Under the chunk.");
    assert!(!s.shows(&block("figures/code.png")), "in code");

    // A figure drawn again, above the view: what is read stays in place.
    let read = "Under the missing one.";
    s.go(read);
    let _ = s.app.scroll(PAGE, px(s.top(read) - 200.0));
    s.app.wait(Duration::from_millis(100)).unwrap();
    let was = s.top(read);
    draw(&project.join(volcano), 600, 900);
    s.app.wait(Duration::from_millis(2500)).unwrap();
    assert!(
        (s.top(read) - was).abs() < 1.0,
        "{} from {was}",
        s.top(read)
    );
    // One missing until now comes under its line.
    draw(&project.join("figures/gone.png"), 90, 60);
    s.draws("figures/gone.png", [90.0, 60.0]);
    s.go(line);
    s.draws(volcano, [600.0, 900.0]);

    // Lines typed above it move it with its line, at once.
    let gap = s.top("Under the volcano plot.") - s.top(line);
    s.go("# Dexamethasone");
    s.keys("enter", 2);
    assert_eq!(s.top("Under the volcano plot.") - s.top(line), gap);
    s.app.wait(Duration::from_millis(1000)).unwrap();
    assert_eq!(s.top("Under the volcano plot.") - s.top(line), gap);
    s.keys("mod+z", 2);
    assert_eq!(s.doc().text, TEXT);
    // Folded away with its heading.
    s.keys("cmd+alt+[", 1);
    let gone = s
        .app
        .wait_for_gone(&block(volcano), Duration::from_secs(60));
    gone.unwrap();
    s.keys("cmd+alt+]", 1);
    s.draws(volcano, [600.0, 900.0]);

    // An address changed is another picture, once typing pauses; deleted,
    // its picture goes, and ⌘Z brings it back.
    s.go(line);
    s.keys("mod+right", 1);
    s.keys("shift+mod+left", 1);
    s.app
        .type_text(PAGE, "![Small](figures/small.png)")
        .unwrap();
    s.app
        .wait_for_gone(&block(volcano), Duration::from_secs(60))
        .unwrap();
    s.draws("figures/small.png", [300.0, 200.0]);
    for _ in 0..80 {
        if s.doc().text == TEXT {
            break;
        }
        s.keys("mod+z", 1);
    }
    s.draws(volcano, [600.0, 900.0]);

    // `{width=…}` after it is the width it is drawn at, in points or of the
    // page, also when nothing else of it changes.
    let page = s.app.screen().layout(&block(volcano)).unwrap().unwrap();
    let half = page.bounds.size.width.0 / 2.0;
    for (typed, width) in [
        ("{width=300px}", 300.0),
        ("{#fig-genes width=\"50%\"}", half),
    ] {
        s.go(line);
        s.keys("mod+right", 1);
        s.app.type_text(PAGE, typed).unwrap();
        s.draws(volcano, [width.round(), (width * 1.5).round()]);
        for _ in 0..80 {
            if s.doc().text == TEXT {
                break;
            }
            s.keys("mod+z", 1);
        }
        s.draws(volcano, [600.0, 900.0]);
    }

    // In a narrow window it is as wide as the page.
    draw(&project.join(volcano), 2100, 1500);
    s.draws(volcano, [720.0, 514.0]);
    s.app.set_viewport(size(px(900.0), px(800.0))).unwrap();
    for _ in 0..100 {
        s.app.wait(Duration::from_millis(50)).unwrap();
        if s.drawn(volcano).is_some_and(|[width, _]| width < 700.0) {
            break;
        }
    }
    let [width, height] = s.drawn(volcano).unwrap();
    assert!((200.0..700.0).contains(&width), "{width}");
    assert!(
        (height - width * 5.0 / 7.0).abs() <= 1.0,
        "{width} {height}"
    );
    let gap = s.top("Under the volcano plot.") - s.at(&block(volcano)).unwrap()[0];
    assert!((gap - height - ROOM).abs() < 4.0, "{gap}, {height} high");

    // Nothing of it is in the file.
    assert_eq!(s.doc().text, TEXT);
    assert_eq!(
        fs::read_to_string(project.join("airway.qmd")).unwrap(),
        TEXT
    );
    let _ = serve.kill();
    let _ = serve.wait();
}
