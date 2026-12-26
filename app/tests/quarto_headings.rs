//! The headings of a Quarto page are drawn larger than its text, as typed
//! (`docs/design/done/quarto-page-plan.md`, phase 5; Q601 B), and a line of
//! another height is a line like the others: the caret, a selection, Find,
//! the folds, the outline, links to it, ⌘Z and leaving the tab work on it as
//! on any. The
//! document is longer than what is coloured at once
//! (`editor::SYNC_BYTES`), so its colours come a moment after its text, and
//! the sizes must not.

use nsh_core::geometry::{point, px};
use std::fs;
use std::time::Duration;

use crate::{common, support};

use support::left::{GENES, Kind, Screen, start};

const PAGE: &str = "id:quarto-page";
const SECTIONS: usize = 80;

/// The sizes at General's default: `#`, `##`, `###`, and the text.
const SIZES: [f32; 4] = [22.0, 17.0, 15.0, 14.0];
/// Their rows.
const ROWS: [f32; 4] = [32.0, 25.0, 22.0, 20.0];

fn document() -> String {
    let mut text = String::from("---\ntitle: \"Genes\"\n# a comment\n---\n\n# Airway muscle\n\n");
    for n in 0..SECTIONS {
        let gene = GENES[n % GENES.len()];
        text += &format!("## {gene} in sample {n}\n\n### Methods {n}\n\n");
        for i in 1..=6 {
            text += &format!("Note {n}.{i}: counts of {gene} in one more donor of the lab.\n");
        }
        if n == 0 {
            text += &format!("\n{LINKS}\n{OUT}\n");
        }
        text += &format!("\n```{{r counts-{n}}}\n# no heading {n}\nx{n} <- {n}\n```\n\n");
    }
    text
}

const LINKS: &str = "See [the methods](#methods-7) or @counts-7.";
const OUT: &str = "From [GEO](https://www.ncbi.nlm.nih.gov/geo/), with [notes](lab/notes.md).";

fn shown(line: &str) -> String {
    format!("{PAGE} >> text:{}", support::literal(line))
}

trait Lines {
    fn size(&self, line: &str) -> f32;
    /// The top of `line`'s row.
    fn top(&self, line: &str) -> f32;
    /// The text at the caret's line.
    fn here(&mut self) -> String;
    fn go(&mut self, line: &str, column: usize);
    /// ⌘-clicks where the caret is, in `line`.
    fn cmd_click_at_caret(&mut self, line: &str);
    fn caret_height(&self) -> f32;
    /// `line` is drawn at `size`, soon.
    fn drawn(&mut self, line: &str, size: f32);
}

impl Lines for Screen {
    fn size(&self, line: &str) -> f32 {
        // A heading is drawn in pieces, its mark and its words.
        let word = line.split(' ').next_back().unwrap();
        let selector = format!("{} >> text:/{word}$/", shown(line));
        let screen = self.app.screen();
        let style = screen.span_style(&selector);
        let style = style.or_else(|_| screen.span_style(&shown(line)));
        style
            .unwrap_or_else(|err| panic!("{line}: {err}"))
            .font_size
            .0
    }

    fn top(&self, line: &str) -> f32 {
        self.at(&shown(line)).unwrap_or_else(|| panic!("{line}"))[0]
    }

    fn here(&mut self) -> String {
        let doc = self.doc();
        let line = doc.text.lines().nth(doc.line as usize);
        line.unwrap_or_default().to_string()
    }

    fn go(&mut self, line: &str, column: usize) {
        let text = self.doc().text;
        let at = text.lines().position(|l| l == line);
        let at = at.unwrap_or_else(|| panic!("no line {line}"));
        self.say(&format!("caret 0 {at} {column}"));
        self.wait_for(&shown(line));
    }

    fn cmd_click_at_caret(&mut self, line: &str) {
        let caret = format!("{PAGE} >> id:editor-caret");
        let caret = self.app.screen().layout(&caret).unwrap();
        let at = caret.expect("a caret").bounds.center();
        let line = shown(line);
        let text = self.app.screen().layout(&line).unwrap();
        let from = text.expect("the line").bounds.origin;
        self.app.hold_keys("cmd", true).unwrap();
        let at = point(at.x - from.x, at.y - from.y);
        self.app.press_at(&line, at).unwrap();
        self.app.hold_keys("cmd", false).unwrap();
    }

    fn caret_height(&self) -> f32 {
        let caret = self
            .app
            .screen()
            .layout(&format!("{PAGE} >> id:editor-caret"));
        let caret = caret.unwrap();
        caret.expect("a caret").bounds.size.height.0
    }

    fn drawn(&mut self, line: &str, size: f32) {
        self.wait_for(&shown(line));
        for _ in 0..100 {
            if self.size(line) == size {
                return;
            }
            self.app.wait(Duration::from_millis(50)).unwrap();
        }
        panic!("{line} at {}, not {size}", self.size(line));
    }
}

#[test]
fn headings_are_larger_and_lines_like_the_others() {
    let Some(exe) = support::sandhilld() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = root.join("project");
    fs::create_dir_all(&project).unwrap();
    let text = document();
    assert!(text.len() > 33_000, "{} bytes", text.len());
    fs::write(project.join("genes.qmd"), &text).unwrap();
    fs::write(project.join("other.txt"), "GAPDH\n").unwrap();
    fs::create_dir(project.join("lab")).unwrap();
    fs::write(project.join("lab/notes.md"), "Airway donors\n").unwrap();
    let (mut s, mut serve) = start(&dir, &root, &exe, &project);
    let s = &mut s;
    s.app.press("text:genes.qmd").unwrap();
    s.wait_for(PAGE);

    // The sizes, and each row as tall as its text.
    s.wait_for(&shown("# Airway muscle"));
    let lines = [
        "# Airway muscle",
        "## TP53 in sample 0",
        "### Methods 0",
        "Note 0.1: counts of TP53 in one more donor of the lab.",
    ];
    assert_eq!(lines.map(|line| s.size(line)), SIZES);
    assert_eq!(s.size("# a comment"), 14.0, "the YAML header's");
    assert_eq!(s.size("# no heading 0"), 14.0, "a chunk's");
    let tops = lines.map(|line| s.top(line));
    let gaps = [tops[1] - tops[0], tops[2] - tops[1], tops[3] - tops[2]];
    let expected = [ROWS[0] + 20.0, ROWS[1] + 20.0, ROWS[2] + 20.0];
    // Each line's text is in the middle of its row.
    for (gap, expected) in gaps.iter().zip(expected) {
        assert!((gap - expected).abs() <= 6.0, "{gaps:?}, not {expected}");
    }

    // The caret is as tall as the text it is in (rows are whole points, so
    // to a point), and a press lands in it.
    s.app.press(&shown(lines[1])).unwrap();
    assert_eq!(s.here(), lines[1]);
    assert!(
        (s.caret_height() - 17.0).abs() <= 1.0,
        "{}",
        s.caret_height()
    );
    s.app.press(&shown(lines[0])).unwrap();
    assert_eq!(s.here(), lines[0]);
    assert!(
        (s.caret_height() - 22.0).abs() <= 1.0,
        "{}",
        s.caret_height()
    );
    s.app.press(&shown(lines[3])).unwrap();
    assert!(
        (s.caret_height() - 14.0).abs() <= 1.0,
        "{}",
        s.caret_height()
    );
    // A press on a link puts the caret in it; one with ⌘ held goes to the
    // heading it names.
    s.app.press(&shown(LINKS)).unwrap();
    s.app.wait(Duration::from_millis(500)).unwrap();
    assert_eq!(s.here(), LINKS, "after a press without ⌘");
    s.app.hold_keys("mod", true).unwrap();
    s.app.hover(&shown(LINKS)).unwrap();
    // On the space in "the methods", which is no word to the editor.
    let wide = s.app.screen().layout(&shown(LINKS)).unwrap().unwrap();
    let letter = wide.bounds.size.width.0 / LINKS.len() as f32;
    let space = LINKS.find(" methods").unwrap() as f32 + 0.5;
    let at = point(px(space * letter), px(10.0));
    s.app.press_at(&shown(LINKS), at).unwrap();
    s.app.hold_keys("mod", false).unwrap();
    s.wait_for(&shown("### Methods 7"));
    assert_eq!(s.here(), "### Methods 7", "after ⌘-click");
    // Down goes over every line once, and up back.
    s.go(lines[0], 0);
    let first = s.doc().line;
    s.keys("down", 5);
    assert_eq!(s.doc().line, first + 5);
    s.keys("up", 5);
    assert_eq!(s.doc().line, first);

    // A selection over it holds the text as typed.
    s.go(lines[1], 3);
    s.keys("shift+down", 2);
    let doc = s.doc();
    assert_eq!(doc.text.lines().nth(doc.line as usize), Some(lines[2]));
    s.app.type_text(PAGE, "x").unwrap();
    s.wait_for(&shown("## x Methods 0"));
    s.drawn("## x Methods 0", 17.0);
    s.keys("mod+z", 1);
    s.drawn(lines[2], 15.0);
    assert_eq!(s.doc().text, text, "one ⌘Z");

    // Letters typed at its end are as large at once, before the colours.
    s.go(lines[1], 100);
    s.app.type_text(PAGE, " again").unwrap();
    assert_eq!(s.size("## TP53 in sample 0 again"), 17.0);
    // Return there starts a line of text; the lines below keep their sizes.
    s.keys("enter", 1);
    s.app.type_text(PAGE, "Typed").unwrap();
    s.drawn("Typed", 14.0);
    s.drawn("## TP53 in sample 0 again", 17.0);
    assert_eq!(s.size(lines[2]), 15.0);
    // A line becomes a heading, and is one no more.
    s.keys("mod+left", 1);
    s.app.type_text(PAGE, "# ").unwrap();
    s.drawn("# Typed", 22.0);
    s.keys("backspace", 2);
    s.drawn("Typed", 14.0);
    s.keys("mod+z", 8);
    for _ in 0..20 {
        if s.doc().text == text {
            break;
        }
        s.keys("mod+z", 1);
    }
    assert_eq!(s.doc().text, text);
    s.drawn(lines[1], 17.0);

    // Lines typed above the headings move them, and no size is left behind.
    s.go("# Airway muscle", 0);
    s.keys("enter", 3);
    for (line, size) in lines.iter().zip(SIZES) {
        assert_eq!(s.size(line), size, "{line}, at once");
    }
    s.app.wait(Duration::from_millis(1000)).unwrap();
    for (line, size) in lines.iter().zip(SIZES) {
        assert_eq!(s.size(line), size, "{line}");
    }
    s.keys("mod+z", 3);
    assert_eq!(s.doc().text, text);

    // General's sizes, at once: the headings go with the reading size, and
    // are larger than the code around them at any.
    for (ui, code, sizes) in [
        (18.0, 14.0, [26.0, 21.0, 19.0, 14.0]),
        (14.0, 20.0, [28.0, 23.0, 21.0, 20.0]),
        (14.0, 14.0, SIZES),
    ] {
        s.say(&format!("welcome sizes {ui} {code}"));
        for (line, size) in lines.iter().zip(sizes) {
            s.drawn(line, size);
        }
    }

    // Find goes to a heading.
    s.say("find MYC in sample 72");
    s.say("find-next");
    s.wait_for(&shown("## MYC in sample 72"));
    s.drawn("## MYC in sample 72", 17.0);
    s.say("find-close");

    // Folded, it stays, with the next one as high right under it.
    s.go("## GAPDH in sample 7", 0);
    s.keys("cmd+alt+[", 1);
    let gone = s
        .app
        .wait_for_gone(&shown("### Methods 7"), Duration::from_secs(60));
    gone.unwrap();
    // A folded line ends in the fold's mark.
    let folded = format!("{PAGE} >> text:/^## GAPDH in sample 7/ >> nth=0");
    let gap = s.top("## ACTB in sample 8") - s.at(&folded).unwrap()[0];
    assert!((gap - ROWS[1]).abs() < 1.0, "{gap}");

    // F12 on a link into it opens it and goes there.
    s.go(LINKS, LINKS.find("counts").unwrap());
    s.keys("f12", 1);
    s.wait_for(&shown("### Methods 7"));
    assert_eq!(s.here(), "```{r counts-7}", "after F12");

    // On one out of it, with ⌘-click too: a website in the Mac's browser,
    // which the driver only notes, and a file of the project in its tab.
    let mut opened = 0;
    for (word, tab) in [("GEO", None), ("notes", Some("id:file-tab-lab/notes.md"))] {
        let column = OUT.find(word).unwrap() + 1;
        for how in ["F12", "a ⌘-click"] {
            s.go(OUT, column);
            match how {
                "F12" => s.keys("f12", 1),
                _ => s.cmd_click_at_caret(OUT),
            }
            let Some(tab) = tab else {
                opened += 1;
                let what = format!("{word} by {how}");
                for _ in 0..100 {
                    if s.app.screen().opened_urls().len() == opened {
                        break;
                    }
                    s.app.wait(Duration::from_millis(50)).unwrap();
                }
                let urls = vec!["https://www.ncbi.nlm.nih.gov/geo/"; opened];
                assert_eq!(s.app.screen().opened_urls(), urls, "{what}");
                continue;
            };
            s.wait_for(tab);
            s.wait_for("id:document >> text:/Airway donors/");
            s.app.press("id:file-tab-genes.qmd").unwrap();
            s.wait_for(PAGE);
        }
    }
    assert_eq!(s.doc().text, text, "nothing was typed");
    // With ⌘ held, the whole of the link under the pointer is underlined.
    // The middle of the line is in the first one's address.
    let first = OUT.find(',').unwrap() - OUT.find('[').unwrap();
    let wide = s.app.screen().layout(&shown(OUT)).unwrap().unwrap();
    let wide = wide.bounds.size.width.0 * first as f32 / OUT.len() as f32;
    let underlined = |s: &Screen| {
        let nodes = s.app.screen().layout_nodes();
        let mut sizes = nodes.iter().map(|node| node.bounds.size);
        sizes.any(|size| size.height.0 <= 2.0 && (size.width.0 - wide).abs() < 2.0)
    };
    s.app.hover(&shown(OUT)).unwrap();
    assert!(!underlined(s), "without ⌘");
    s.app.hold_keys("mod", true).unwrap();
    s.app.hover(&shown(OUT)).unwrap();
    for _ in 0..100 {
        if underlined(s) {
            break;
        }
        s.app.wait(Duration::from_millis(50)).unwrap();
    }
    assert!(underlined(s), "with ⌘");
    s.app.hold_keys("mod", false).unwrap();

    // The outline.
    s.say("outline");
    s.say("outline-pick ACTB in sample 58");
    s.wait_for(&shown("## ACTB in sample 58"));
    assert_eq!(s.here(), "## ACTB in sample 58");

    // Far down, unsaved: another tab and back, all is where it was.
    s.keys("right", 5);
    s.app.type_text(PAGE, "beta ").unwrap();
    s.app.wait(Duration::from_millis(1000)).unwrap();
    let kind = Kind {
        file: "genes.qmd",
        editor: PAGE,
        page: PAGE,
        folds: false,
    };
    let left = s.stands(PAGE, "### Methods 58");
    assert!(left.at.is_some() && left.doc.scroll != 0.0);
    s.app.press("text:other.txt").unwrap();
    s.wait_for("id:document >> text:/GAPDH/");
    s.app.press("id:file-tab-genes.qmd").unwrap();
    s.wait_for(&shown("### Methods 58"));
    assert_eq!(s.at(&shown("### Methods 58")), left.at, "at once");
    let mut lost = Vec::new();
    s.compare(&kind, &left, "after another tab", &mut lost);
    assert!(lost.is_empty(), "{lost:?}");

    let _ = serve.kill();
    let _ = serve.wait();
}
