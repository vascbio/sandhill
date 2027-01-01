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
//! A notebook's text cells and a rendered Markdown file follow the files of
//! theirs too, of those in view (`docs/decisions/files.md`; Juanjose,
//! 2026-12-31). Before, a figure drawn again stayed the old one there until
//! the project was opened anew.
//!
//! It doesn't use the internet: nsh's headless driver loads no picture.
//! Restricted Mode is in `quarto_web_restricted.rs`.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::time::{Duration, SystemTime};

use nsh_core::geometry::{px, size};
use nsh_core::{Command, JsonValue, MountBatch, MountItem, NodeId, ViewKind};
use resvg::tiny_skia::Pixmap;
use serde_json::json;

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
    notes(project);
}

/// The figure that the notebook and the Markdown file name.
const COUNTS: &str = "figures/counts.png";

/// A notebook with its figure in two text cells, code between them, and
/// another figure far down; and two Markdown files with the same one.
fn notes(project: &Path) {
    let lines = |from: usize, to: usize| -> String {
        let lines = (from..=to).map(|n| format!("Line {n} of the text.\n\n"));
        lines.collect()
    };
    draw(&project.join(COUNTS), 300, 200);
    draw(&project.join("figures/far.png"), 200, 150);
    let first = format!("![First]({COUNTS})\n\nUnder the first.\n\n");
    let again = format!("![Again]({COUNTS}) ![Web]({WEB})\n\n{}", lines(13, 40));
    let text = |id: &str, source: &str| json!({"cell_type": "markdown", "id": id, "metadata": {}, "source": source});
    let code = json!({"cell_type": "code", "id": "code", "metadata": {}, "execution_count": null,
        "outputs": [], "source": "counts <- assay(airway)"});
    let notebook = json!({
        "cells": [text("first", &first), code, text("lines", &lines(1, 12)), text("again", &again),
            text("far", "![Far](figures/far.png)\n\nThe last line.")],
        "nbformat": 4, "nbformat_minor": 5,
        "metadata": {"kernelspec": {"name": "ir", "display_name": "R", "language": "R"}}
    });
    fs::write(project.join("notes.ipynb"), notebook.to_string()).unwrap();
    for (file, last) in [("notes.md", 60), ("short.md", 14)] {
        let markdown = format!("# Airway\n\n{first}{}", lines(1, last));
        fs::write(project.join(file), markdown).unwrap();
    }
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

/// How often the picture `WEB` was asked for.
static ASKS: AtomicUsize = AtomicUsize::new(0);

fn count_asks(batch: &MountBatch) {
    let of_web = |item: &&MountItem| matches!(item, MountItem::Command { command: Command::ImageInfo { uri, .. }, .. } if uri == WEB);
    ASKS.fetch_add(batch.items.iter().filter(of_web).count(), SeqCst);
}

/// The notebook and the Markdown file as their figures are drawn again, and
/// what was wrong then.
struct Notes<'a> {
    s: &'a mut Screen,
    project: &'a Path,
    wrong: Vec<String>,
}

impl Notes<'_> {
    fn file(&self, rel: &str) -> std::path::PathBuf {
        self.project.join(rel)
    }

    fn pause(&mut self, millis: u64) {
        self.s.app.wait(Duration::from_millis(millis)).unwrap();
    }

    /// The first picture in the text `id`: how large it is drawn.
    fn picture(&self, id: &str) -> Option<[f32; 2]> {
        let mut inside = HashSet::new();
        for node in self.s.app.screen().layout_nodes() {
            if node.test_id.as_deref() == Some(id) || inside.contains(&node.parent) {
                inside.insert(node.id);
                if node.kind == ViewKind::Image {
                    let size = node.bounds.size;
                    return Some([size.width.0.round(), size.height.0.round()]);
                }
            }
        }
        None
    }

    fn top(&self, selector: &str) -> f32 {
        let at = self.s.at(selector);
        at.unwrap_or_else(|| panic!("{selector}: {:?}", self.s.app.screen().texts()))[0]
    }

    /// The picture in `text` is `own` large, or gets it soon.
    fn shows(&mut self, text: &str, own: [f32; 2], when: &str) {
        for _ in 0..60 {
            if self.picture(text) == Some(own) {
                return;
            }
            self.pause(100);
        }
        let now = self.picture(text);
        self.wrong
            .push(format!("{when}: {now:?} in {text}, not {own:?}"));
    }

    /// `COUNTS` is drawn again, `own` large, and shows so in `text`; what
    /// `read` names stays where it is.
    fn drawn_again(&mut self, text: &str, read: &str, own: [u32; 2], when: &str) {
        let was = self.top(read);
        draw(&self.file(COUNTS), own[0], own[1]);
        self.shows(text, own.map(|side| side as f32), when);
        self.stays(read, was, when);
    }

    fn stays(&mut self, read: &str, was: f32, when: &str) {
        self.pause(200);
        let now = self.top(read);
        if (now - was).abs() > 1.0 {
            self.wrong
                .push(format!("{when}: {read} went from {was} to {now}"));
        }
    }
}

fn a_notebook_and_a_markdown_file_follow_theirs(s: &mut Screen, project: &Path) {
    let mut n = Notes {
        s,
        project,
        wrong: Vec::new(),
    };
    let (first, again) = ("text-cell-0", "text-cell-3");
    n.s.app.observe(|_, batch| count_asks(batch));
    n.s.app.set_viewport(size(px(1650.0), px(962.0))).unwrap();
    n.s.say("open notes.ipynb");
    n.s.wait_for("id:text-cell-0 >> text:Under the first.");
    n.shows(first, [300.0, 200.0], "at first");
    // At the very top, under the bar that floats over the cells.
    n.drawn_again(first, "id:text-cell-0", [300, 280], "at its top");

    // Drawn again while someone types in the cell under it: that cell stays
    // where it is, and what is typed goes on there.
    let cell = "id:cell-1";
    n.s.app.type_text(cell, "GSE").unwrap();
    n.drawn_again(first, cell, [300, 340], "typing, larger");
    n.drawn_again(first, cell, [300, 260], "typing, smaller");
    n.s.app.press_char("52778").unwrap();
    n.s.wait_for(&format!("{cell} >> text:/GSE52778/"));

    // Read further down, between the figure's two cells: the line stays.
    n.s.app.scroll("id:cells", px(600.0)).unwrap();
    let read = "id:text-cell-2 >> text:/Line 11 of/";
    let asked = ASKS.load(SeqCst);
    n.drawn_again(again, read, [300, 400], "read below it");
    n.shows(first, [300.0, 400.0], "in its other cell");
    if ASKS.load(SeqCst) != asked {
        n.wrong
            .push("the web was asked for the picture beside it".into());
    }

    // Half of it, as a program writes it in place, and one far below drawn
    // again: neither shows, and the one there stays.
    let whole = Pixmap::new(300, 500).unwrap().encode_png().unwrap();
    let was = n.top(read);
    fs::write(n.file(COUNTS), &whole[..whole.len() / 2]).unwrap();
    draw(&n.file("figures/far.png"), 200, 350);
    n.pause(3000);
    n.shows(again, [300.0, 400.0], "half of it");
    if n.picture("text-cell-4") != Some([200.0, 150.0]) {
        n.wrong.push("one out of view was looked at".into());
    }
    fs::write(n.file(COUNTS), whole).unwrap();
    n.shows(again, [300.0, 500.0], "the rest of it");
    n.stays(read, was, "the rest of it");

    // Its file gets another name: it stays, until there is one again.
    fs::rename(n.file(COUNTS), n.file("figures/renamed.png")).unwrap();
    n.pause(2500);
    n.shows(again, [300.0, 500.0], "renamed");
    n.drawn_again(again, read, [300, 300], "made again");

    // Drawn again behind another tab, it is the new one at once.
    let was = n.top(read);
    n.s.say("open other.txt");
    n.s.wait_for("id:document >> text:GAPDH");
    draw(&n.file(COUNTS), 300, 450);
    n.s.say("open notes.ipynb");
    n.s.wait_for(read);
    n.shows(again, [300.0, 450.0], "back from another tab");
    n.stays(read, was, "back from another tab");

    // The Markdown file, rendered: the picture's end is in view, and what is
    // read is under it.
    n.s.say("open notes.md");
    n.s.wait_for("id:document");
    n.s.say("rendered");
    let (page, under) = ("markdown-page", "id:markdown-page >> text:Under the first.");
    n.s.wait_for(under);
    n.shows(page, [300.0, 450.0], "in the Markdown file");
    n.s.app.scroll("id:markdown-page", px(400.0)).unwrap();
    n.drawn_again(page, under, [300, 540], "rendered, larger");
    n.drawn_again(page, under, [300, 420], "rendered, smaller");

    // Another one at its very end, where it can be scrolled no further.
    draw(&n.file(COUNTS), 300, 700);
    n.s.say("open short.md");
    n.s.wait_for("id:document");
    n.s.say("rendered");
    let last = "id:markdown-page >> text:Line 14 of the text.";
    n.s.wait_for(last);
    n.shows(page, [300.0, 700.0], "in the short file");
    n.s.app.scroll("id:markdown-page", px(5000.0)).unwrap();
    n.drawn_again(page, last, [300, 500], "at its end, smaller");
    n.drawn_again(page, last, [300, 640], "at its end, larger");
    let end = n.top(last);

    // The notebook has the same figure, now of another size, and is where it
    // was left; so is the short file, after the figure is drawn again here.
    n.s.say("open notes.ipynb");
    n.s.wait_for(read);
    n.shows(again, [300.0, 640.0], "drawn again in the other's tab");
    n.stays(read, was, "drawn again in the other's tab");
    n.drawn_again(again, read, [300, 440], "read below it, smaller");
    // The far one shows as it is now once it is looked at.
    n.s.app.scroll("id:cells", px(5000.0)).unwrap();
    n.shows("text-cell-4", [200.0, 350.0], "scrolled to");
    n.s.say("open short.md");
    n.s.wait_for(last);
    n.shows(page, [300.0, 440.0], "back at its end");
    n.stays(last, end, "back at its end");
    assert!(n.wrong.is_empty(), "{:#?}", n.wrong);
}

/// What a view of the Mac's own was told, by name.
type Told = BTreeMap<Arc<str>, JsonValue>;

impl Notes<'_> {
    /// What shows the file in its tab, by its number (another number is a
    /// view made anew, at its start), and what it was told last.
    fn preview(&self) -> Option<(NodeId, Told)> {
        let screen = self.s.app.screen();
        let told = screen.native_component("id:preview").ok()??;
        let nodes = screen.layout_nodes();
        let mut named = nodes.iter().map(|node| (node.id, node.test_id.as_deref()));
        let (view, _) = named.find(|(_, name)| *name == Some("preview"))?;
        Some((view, told.props))
    }

    /// Where the copy is that the tab shows: one of `bytes`, or soon.
    fn copy_of(&mut self, bytes: &[u8], when: &str) -> String {
        for _ in 0..60 {
            let told = self.preview().and_then(|(_, told)| {
                let copy = told.get("file")?.as_str()?;
                Some(copy.to_string())
            });
            if let Some(copy) = told
                && fs::read(&copy).is_ok_and(|held| held == bytes)
            {
                return copy;
            }
            self.pause(100);
        }
        self.wrong.push(format!("{when}: another copy, or none"));
        String::new()
    }
}

/// A picture, a PDF and an SVG opened from Files, each in a tab of its own, as
/// they are written again. nsh's driver draws none of them: this sees that the
/// view is told of a new copy and isn't made anew, and so keeps what was
/// looked at (`media/native.rs`). The Mac does read each copy first, as it
/// does in a window: one that it can't show is never given to the view, and
/// the tab says why.
fn a_tab_follows_its_file(s: &mut Screen, project: &Path) {
    let mut n = Notes {
        s,
        project,
        wrong: Vec::new(),
    };
    let png = |width, height| Pixmap::new(width, height).unwrap().encode_png().unwrap();
    let (first, second, third) = (png(300, 200), png(300, 280), png(500, 400));
    fs::write(n.file(COUNTS), &first).unwrap();
    n.s.say(&format!("open {COUNTS}"));
    let mut copies = vec![n.copy_of(&first, "a picture")];
    let view = n.preview().map(|(view, _)| view);
    n.s.say("zoom 2");
    fs::write(n.file(COUNTS), &second).unwrap();
    copies.push(n.copy_of(&second, "drawn again"));
    // Out of sight it isn't asked for; back in sight it is, at once.
    n.s.say("column editor");
    fs::write(n.file(COUNTS), &third).unwrap();
    n.pause(2500);
    if !copies.last().is_some_and(|copy| Path::new(copy).exists()) {
        n.wrong.push("one out of sight was looked at".into());
    }
    n.s.say("column editor");
    copies.push(n.copy_of(&third, "back in sight"));
    let (now, told) = n.preview().expect("the picture's tab");
    if Some(now) != view || told.get("zoom") != Some(&json!(2.0)) {
        n.wrong.push(format!("{view:?} became {now}, {told:?}"));
    }

    // A PDF, half of it, and the rest.
    let pdf = |pages: usize| {
        let kids: String = (0..pages).map(|n| format!("{} 0 R ", n + 3)).collect();
        let mut pdf = format!(
            "%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n\
             2 0 obj<</Type/Pages/Kids[{kids}]/Count {pages}>>endobj\n"
        );
        for n in 0..pages {
            let page = "<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 100]>>";
            pdf += &format!("{} 0 obj{page}endobj\n", n + 3);
        }
        (pdf + "trailer<</Root 1 0 R>>\n%%EOF\n").into_bytes()
    };
    let first_png = first;
    let (first, second) = (pdf(3), pdf(5));
    fs::write(n.file("paper.pdf"), &first).unwrap();
    n.s.say("open paper.pdf");
    copies.push(n.copy_of(&first, "a PDF"));
    fs::write(n.file("paper.pdf"), &second[..second.len() / 2]).unwrap();
    n.pause(2500);
    n.copy_of(&first, "half of a PDF");
    fs::write(n.file("paper.pdf"), &second).unwrap();
    copies.push(n.copy_of(&second, "the rest of the PDF"));

    // One that is spoiled then changes nothing.
    fs::write(n.file("paper.pdf"), "%PDF-1.4\nno page\n%%EOF\n").unwrap();
    n.pause(2500);
    n.copy_of(&second, "a PDF spoiled");

    // One that can't be shown says why, with nothing to zoom, and shows once
    // it can.
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="30" height="20"/>"#;
    let drawn = sandhill::media::rasterize_svg_bytes(svg).unwrap();
    let locked = include_bytes!("../../tests/fixtures/locked.pdf");
    let (damaged, password) = ("it can't be read", "it needs a password");
    let mended = pdf(2);
    for (rel, bad, why, good, copy) in [
        ("figures/model.svg", &b"<svg"[..], damaged, &svg[..], &drawn),
        ("later.png", b"no picture", damaged, &first_png, &first_png),
        ("figures/locked.pdf", locked, password, &mended, &mended),
    ] {
        fs::write(n.file(rel), bad).unwrap();
        // Not written just now, as by a program that isn't done.
        let file = fs::File::options().append(true).open(n.file(rel)).unwrap();
        let before = SystemTime::now() - Duration::from_secs(60);
        file.set_modified(before).unwrap();
        n.s.say(&format!("open {rel}"));
        let says = format!("text:/^This file could not be previewed: {why}/");
        n.s.wait_for(&says);
        for id in ["id:preview", "id:media-fit", "id:media-hand"] {
            if n.s.app.screen().count(id).unwrap() != 0 {
                n.wrong
                    .push(format!("{rel}: {id} beside why it can't be shown"));
            }
        }
        fs::write(n.file(rel), good).unwrap();
        copies.push(n.copy_of(copy, rel));
        n.s.wait_for("id:media-fit");
        if n.s.app.screen().count(&says).unwrap() != 0 {
            n.wrong
                .push(format!("{rel}: still says why it couldn't be shown"));
        }
    }

    // One that may be being written as it is opened isn't said to be damaged.
    let (rel, whole) = ("figures/slow.pdf", pdf(4));
    let mut half = whole[..whole.len() / 2].to_vec();
    fs::write(n.file(rel), &half).unwrap();
    n.s.say(&format!("open {rel}"));
    n.s.wait_for("text:Loading preview…");
    for _ in 0..5 {
        half.extend(b"%\n");
        fs::write(n.file(rel), &half).unwrap();
        n.pause(500);
    }
    if n.s.app.screen().count("text:Loading preview…").unwrap() != 1 {
        let all = n.s.app.screen().texts();
        n.wrong.push(format!("{rel}, half written: {all:?}"));
    }
    fs::write(n.file(rel), &whole).unwrap();
    copies.push(n.copy_of(&whole, rel));
    // One that isn't there says so.
    n.s.say("open figures/never.png");
    n.s.wait_for("text:/^This file could not be previewed: it was not found/");

    // Closed, none of the copies is left.
    for rel in [
        COUNTS,
        "paper.pdf",
        "figures/model.svg",
        "later.png",
        "figures/locked.pdf",
        rel,
        "figures/never.png",
    ] {
        n.s.say(&format!("close-tab {rel}"));
    }
    for _ in 0..60 {
        copies.retain(|copy| Path::new(copy).is_file());
        if copies.is_empty() {
            break;
        }
        n.pause(100);
    }
    if !copies.is_empty() {
        n.wrong.push(format!("left after closing: {copies:?}"));
    }
    assert!(n.wrong.is_empty(), "{:#?}", n.wrong);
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
    a_notebook_and_a_markdown_file_follow_theirs(s, &project);
    a_tab_follows_its_file(s, &project);
    let _ = serve.kill();
    let _ = serve.wait();
}
