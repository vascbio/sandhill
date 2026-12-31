//! The pictures in agents' answers (`docs/decisions/agents.md`, Pictures in
//! answers): fetched and drawn as those of notebooks and Markdown files are
//! (`md_images`). What differs is here. An agent writes a file's address as
//! it likes: from the project's folder, whole, with `file://`, or with a
//! space in it, which makes no picture in Markdown. And an answer is read
//! while it is written: half of an address must ask for no file, not even
//! for one that has that name. What is no picture file of the project shows
//! by its name and isn't read; the web's pictures are left to nsh, as they
//! were.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use nsh_base::TextViewElement;
use nsh_base::text_view::{
    Document, Image, Inline, MarkdownOptions, MarkdownStream, Parser, TextViewImageBlocks,
};
use nsh_core::prelude::*;
use sandhill_proto::ProjectInfo;

use crate::md_images::{self, MAX_IMAGES, NUMBERED, project_path};
use crate::media;
use crate::workbench::Workbench;

/// `view` showing the answer that `body` gives, read with `options`; `blocks`
/// hears of its paragraphs with a picture.
pub(super) fn show(
    wb: &Workbench,
    view: TextViewElement,
    blocks: TextViewImageBlocks,
    body: impl Fn() -> String + 'static,
    options: impl Fn() -> MarkdownOptions + 'static,
) -> TextViewElement {
    let (project, options) = (wb.project, computed(options));
    let reader = RefCell::new(Reader::default());
    let read = computed(move || {
        project.with(|p| (reader.borrow_mut()).read(body(), options.get(), p.as_ref()))
    });
    let files = computed(move || {
        read.with(|read| match read {
            Read::Text(_) => Vec::new(),
            Read::Pictured(_, files) => files.clone(),
        })
    });
    let (pictures, here) = (wb.agents.pictures.clone(), wb.clone());
    pictures.follow(wb, move || files.get());
    let drawn = computed(move || files.with(|files| pictures.drawn_now(&here, files)));
    let markdown = move || {
        read.with(|read| match read {
            Read::Text(text) => Some(text.clone()),
            Read::Pictured(..) => None,
        })
    };
    // The words are other ones, or only a file's picture came or changed: the
    // web's pictures beside it aren't fetched again for that.
    let (count, last) = (Cell::new(0), Cell::new(0));
    let words = computed(move || {
        read.with(|_| options.get());
        count.set(count.get() + 1);
        count.get()
    });
    let worded = Rc::new(Cell::new(true));
    let blocks = blocks.asks({
        let worded = worded.clone();
        move || worded.get()
    });
    let document = move || {
        worded.set(last.replace(words.get()) != words.get());
        read.with(|read| match read {
            Read::Text(_) => None,
            Read::Pictured(document, _) => {
                let mut document = document.clone();
                drawn.with(|drawn| md_images::put(&mut document, drawn));
                Some(document)
            }
        })
    };
    view.options(move || options.get())
        .image_blocks(Some(blocks))
        .markdown(markdown)
        .document(document)
}

/// An answer as read.
#[derive(Clone, Debug, PartialEq)]
enum Read {
    /// It has no picture: nsh reads it itself.
    Text(SharedString),
    /// The project's files among its pictures, each at its number.
    Pictured(Document, Vec<String>),
}

/// Reads an answer as it grows.
struct Reader {
    options: MarkdownOptions,
    stream: MarkdownStream,
    /// How long it was.
    length: usize,
    /// It is being written, so its end may be half of something.
    growing: bool,
}

impl Default for Reader {
    fn default() -> Reader {
        Reader {
            options: MarkdownOptions::default(),
            stream: MarkdownStream::new(Parser::new()),
            length: 0,
            growing: false,
        }
    }
}

impl Reader {
    fn read(
        &mut self,
        text: String,
        options: MarkdownOptions,
        project: Option<&ProjectInfo>,
    ) -> Read {
        // `streaming` is so of every answer while a turn runs.
        let grew = self.length > 0 && text.len() > self.length;
        self.growing = options.streaming && (self.growing || grew);
        self.length = text.len();
        if !pictured(&text) {
            return Read::Text(text.into());
        }
        if self.options != options {
            self.options = options;
            self.stream = MarkdownStream::new(Parser::new().options(options));
        }
        let text = if self.growing { whole(&text) } else { &text };
        let mut document = self.stream.update(text.to_string());
        let files = resolve(&mut document, project);
        Read::Pictured(document, files)
    }
}

/// Whether `text` may hold a picture.
fn pictured(text: &str) -> bool {
    let tag = |four: &[u8]| four.eq_ignore_ascii_case(b"<img");
    text.contains("![") || text.as_bytes().windows(4).any(tag)
}

/// `text` without its last line when that is a reference's address being
/// written (`[fig]: figures/a.png`): it may go on. Any other half of an
/// address nsh holds back itself.
fn whole(text: &str) -> &str {
    let start = text.rfind('\n').map_or(0, |at| at + 1);
    let line = text[start..].trim_start_matches([' ', '\t', '>']);
    let reference = line.starts_with('[') && !line.starts_with("[^") && line.contains("]:");
    if reference { &text[..start] } else { text }
}

/// Gives each picture file of `project` in `document` its number, and
/// returns the files; the other pictures, but the web's, lead nowhere: nsh
/// shows their names.
fn resolve(document: &mut Document, project: Option<&ProjectInfo>) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();
    md_images::each_text(document, &mut |text| {
        mend(text);
        for inline in text {
            let Inline::Image(image) = inline else {
                continue;
            };
            if away(&image.src) {
                continue;
            }
            let number = project.and_then(|p| file(&image.src, p)).and_then(|path| {
                let known = files.iter().position(|file| *file == path);
                if known.is_none() && files.len() < MAX_IMAGES {
                    files.push(path);
                    return Some(files.len() - 1);
                }
                known
            });
            if image.alt.trim().is_empty() {
                let name = image.src.rsplit('/').next().unwrap_or_default();
                let name = percent_encoding::percent_decode_str(name).decode_utf8_lossy();
                image.alt = name.into_owned();
            }
            let number = number.map(|n| n.to_string()).unwrap_or_default();
            image.src = format!("{NUMBERED}{number}");
        }
    });
    files
}

/// Whether a picture's `address` is nsh's to load: the web's, or the picture
/// itself.
fn away(address: &str) -> bool {
    let starts = |with: &str| {
        let start = address.trim_start().get(..with.len());
        start.is_some_and(|start| start.eq_ignore_ascii_case(with))
    };
    starts("https://") || starts("http://") || starts("data:")
}

/// The picture file of `project` that `address` leads to, if it leads to
/// one: from its folder, or whole, by either path of the folder.
fn file(address: &str, project: &ProjectInfo) -> Option<String> {
    let address = address.trim();
    let path = match address.get(..5) {
        Some(scheme) if scheme.eq_ignore_ascii_case("file:") => {
            let path = &address[5..];
            let path = path.strip_prefix("//").unwrap_or(path);
            path.strip_prefix("localhost").unwrap_or(path)
        }
        _ => address,
    };
    let inside = |folder: &str| project_path(path, folder, folder).ok();
    let path = inside(&project.path).or_else(|| {
        let real = project.real_path.as_deref()?;
        Some(format!("{}{}", project.path, &inside(real)?[real.len()..]))
    });
    path.filter(|path| media::is_media(path) && !media::is_pdf(path))
}

/// Makes the picture of each `![alt](address)` that Markdown left as text
/// because the address has a space in it.
fn mend(text: &mut Vec<Inline>) {
    let mut mended: Vec<Inline> = Vec::with_capacity(text.len());
    for inline in text.drain(..) {
        match (mended.last_mut(), inline) {
            // It may be there in parts.
            (Some(Inline::Text { text }), Inline::Text { text: more }) => text.push_str(&more),
            (_, inline) => mended.push(inline),
        }
    }
    for inline in mended {
        let Inline::Text { text: left } = inline else {
            text.push(inline);
            continue;
        };
        let mut left = left.as_str();
        while let Some((place, alt, address)) = spaced(left) {
            if place.start > 0 {
                text.push(Inline::text(&left[..place.start]));
            }
            let mut image = Image::new(address);
            image.alt = alt.to_string();
            text.push(Inline::Image(image));
            left = &left[place.end..];
        }
        if !left.is_empty() {
            text.push(Inline::text(left));
        }
    }
}

/// The first `![alt](address)` in `text` whose address is a picture file's
/// with a space in it: where it stands, its alt text and its address.
fn spaced(text: &str) -> Option<(Range<usize>, &str, &str)> {
    text.match_indices("![").find_map(|(start, _)| {
        let middle = start + text[start..].find("](")?;
        let (alt, after) = (&text[start + 2..middle], &text[middle + 2..]);
        let mut open = 1;
        let end = after.find(|c| {
            open += match c {
                '(' => 1,
                ')' => -1,
                _ => 0,
            };
            open == 0
        })?;
        let address = after[..end].trim();
        let is = address.contains(' ') && media::is_media(address) && !away(address);
        let place = start..middle + 2 + end + 1;
        (is && !alt.contains("![")).then_some((place, alt, address))
    })
}

#[cfg(test)]
mod tests {
    use nsh_base::text_view::{Document, Inline, MarkdownOptions, Parser};
    use proptest::prelude::*;
    use sandhill_proto::ProjectInfo;

    use super::{Read, Reader, resolve};
    use crate::md_images::each_text;

    /// `/work/p`, which is a link to `/disk/my p`.
    fn project() -> ProjectInfo {
        ProjectInfo {
            path: "/work/p".into(),
            real_path: Some("/disk/my p".into()),
            name: "p".into(),
            opened_ms: 0,
            exists: true,
            state: serde_json::Value::Null,
            trusted: true,
        }
    }

    /// The pictures in `document`: the address and the name of each.
    fn pictures(document: &mut Document) -> Vec<(String, String)> {
        let mut found = Vec::new();
        each_text(document, &mut |text| {
            for inline in text {
                if let Inline::Image(image) = inline {
                    found.push((image.src.clone(), image.alt.clone()));
                }
            }
        });
        found
    }

    #[test]
    fn each_way_to_write_a_file_of_the_project_leads_to_it() {
        for (written, file) in [
            ("![A](figures/a.png)", "figures/a.png"),
            ("![A](./figures/a.png \"T\")", "figures/a.png"),
            ("![A](figures/sub/../a.png)", "figures/a.png"),
            ("![A](figures/my%20plot.png)", "figures/my plot.png"),
            ("![A](<figures/my plot.png>)", "figures/my plot.png"),
            ("![A](figures/my plot.png)", "figures/my plot.png"),
            (
                "**![A](figures/my plot (2).png)**",
                "figures/my plot (2).png",
            ),
            ("![A](figures/a(1).png)", "figures/a(1).png"),
            ("![A](figures/图 一.png)", "figures/图 一.png"),
            ("![A](/work/p/figures/a.SVG)", "figures/a.SVG"),
            ("![A](/disk/my p/figures/a.png)", "figures/a.png"),
            ("![A](file:///disk/my%20p/figures/a.png)", "figures/a.png"),
            ("![A](file://localhost/work/p/a.jpg)", "a.jpg"),
            ("![A](FILE:/work/p/a.jpg)", "a.jpg"),
            ("![A][a]\n\n[a]: figures/a.png", "figures/a.png"),
            ("[![A](a.png)](a.png)", "a.png"),
            ("- one\n  - ![A](a.png)", "a.png"),
            ("| a |\n|---|\n| ![A](a.png) |", "a.png"),
            ("<img src=\"a.png\" alt=\"A\" width=\"30\">", "a.png"),
            ("Note[^1]\n\n[^1]: ![A](a.png)", "a.png"),
        ] {
            let mut document = Parser::new().markdown(written);
            let files = resolve(&mut document, Some(&project()));
            assert_eq!(files, [format!("/work/p/{file}")], "{written}");
            let found = pictures(&mut document);
            assert_eq!(found, [("cid:0".into(), "A".into())], "{written}");
        }
    }

    #[test]
    fn what_is_no_picture_file_of_the_project_is_its_name() {
        for (address, name) in [
            ("/etc/a.png", "a.png"),
            ("/work/p2/a.png", "a.png"),
            ("/disk/my%20plot.png", "my plot.png"),
            ("file:///etc/a.png", "a.png"),
            ("../a.png", "a.png"),
            ("figures/../../a.png", "a.png"),
            ("%2e%2e/a.png", "a.png"),
            ("figures/%2E%2E/%2E./a.png", "a.png"),
            ("..%2Fa.png", "../a.png"),
            ("~/a.png", "a.png"),
            ("//host/a.png", "a.png"),
            ("sandbox:/mnt/data/a.png", "a.png"),
            ("attachment:a.png", "attachment:a.png"),
            ("cid:0", "cid:0"),
            ("data/counts.csv", "counts.csv"),
            ("report.pdf", "report.pdf"),
            ("figures", "figures"),
        ] {
            for project in [Some(project()), None] {
                let mut document = Parser::new().markdown(&format!("![]({address})"));
                assert!(resolve(&mut document, project.as_ref()).is_empty());
                let found = pictures(&mut document);
                assert_eq!(found, [("cid:".into(), name.into())], "{address}");
            }
        }
    }

    #[test]
    fn the_webs_pictures_and_all_other_text_stay_as_they_are() {
        for text in [
            "![](https://x.org/a.png) ![A](<HTTP://x.org/a.png> \"T\") ![A](data:image/png;base64,iVBO)",
            "![A](https://x.org/my plot.png) ![A](my notes.txt) ![A](a b.png",
            "`![A](a b.png)` and\n\n```\n![A](a b.png)\n![A](a.png)\n```\n\n    ![A](a b.png)",
            "# A\n\n- [x] b [c](d e.png) (f g.png) ![\n\n| a |\n|--:|\n| 1 |",
        ] {
            let read = Parser::new().markdown(text);
            let mut document = read.clone();
            assert!(
                resolve(&mut document, Some(&project())).is_empty(),
                "{text}"
            );
            assert_eq!(document.plain_text(), read.plain_text(), "{text}");
            assert_eq!(pictures(&mut document), pictures(&mut read.clone()));
        }
    }

    /// The same file is fetched once, and at most 50 are.
    #[test]
    fn a_file_has_one_number_and_an_answer_fifty_files() {
        let mut text = String::from("![A](a.png) ![B](./a.png)\n\n");
        text.extend((1..60).map(|n| format!("![{n}]({n}.png)\n\n")));
        let mut document = Parser::new().markdown(&text);
        assert_eq!(resolve(&mut document, Some(&project())).len(), 50);
        let found = pictures(&mut document);
        assert_eq!((&*found[0].0, &*found[1].0), ("cid:0", "cid:0"));
        assert_eq!((&*found[50].0, &*found[51].0), ("cid:49", "cid:"));
    }

    fn read(reader: &mut Reader, text: &str, streaming: bool) -> Vec<String> {
        let options = MarkdownOptions {
            streaming,
            ..Default::default()
        };
        match reader.read(text.into(), options, Some(&project())) {
            Read::Text(_) => Vec::new(),
            Read::Pictured(_, files) => files,
        }
    }

    /// An answer that ends with a reference keeps its picture through the
    /// turns after it.
    #[test]
    fn a_reference_is_waited_for_only_while_it_is_written() {
        let text = "See ![A][a].\n\n[a]: a.png";
        let file = ["/work/p/a.png.png"];
        let mut growing = Reader::default();
        assert!(read(&mut growing, "See ![A][", true).is_empty());
        assert!(read(&mut growing, text, true).is_empty());
        let whole = format!("{text}.png");
        assert!(read(&mut growing, &whole, true).is_empty());
        assert_eq!(read(&mut growing, &format!("{whole}\n"), true), file);
        let mut finished = Reader::default();
        for streaming in [false, true, true, false] {
            assert_eq!(read(&mut finished, &whole, streaming), file);
        }
    }

    /// One way of writing picture `n`, whose name begins as another file's.
    fn picture(way: usize, n: usize) -> String {
        let file = format!("figures/{n}.png.png");
        match way {
            0 => format!("![A]({file})"),
            1 => format!("![A](<{file}>)"),
            2 => format!("![A](./{file} \"T\")"),
            3 => format!("![A](figures/{n} b.png.png)"),
            4 => format!("![A](<figures/{n} b.png.png>)"),
            5 => format!("![A](figures/{n}(1).png.png)"),
            6 => format!("<img src=\"{file}\" width=\"51\">"),
            7 => format!("<img alt=A src='{file}'>"),
            8 => format!("[![A]({file})]({file})"),
            9 => format!("\n\n![A][{n}]\n\n[{n}]: {file}\n\n"),
            _ => format!("![A](/work/p/{file})"),
        }
    }

    proptest! {
        /// However an answer comes in, no file is asked for that isn't
        /// written in it whole.
        #[test]
        fn half_an_address_asks_for_nothing(
            parts in prop::collection::vec(
                (0..11_usize, prop::sample::select(vec![
                    "", " ", "words ", "\n", "\n\n", "\n- ", "\n> ", "**", "*", "`", "$", "```\n",
                    "\n\n| a | b |\n|--|--|\n| ", " | ", "\n# ", "[", "](", "<b>", "\\",
                ])),
                1..6,
            ),
            step in 1..9_usize,
        ) {
            let mut text = String::new();
            for (n, (way, before)) in parts.iter().enumerate() {
                text += before;
                text += &picture(*way, n);
            }
            let whole: Vec<String> = (0..parts.len())
                .flat_map(|n| [".png", " b.png", "(1).png"].map(|end| (n, end)))
                .map(|(n, end)| format!("/work/p/figures/{n}{end}.png"))
                .collect();
            let mut reader = Reader::default();
            for end in (1..=text.len()).step_by(step) {
                for file in read(&mut reader, &text[..end], true) {
                    prop_assert!(whole.contains(&file), "{file} from {:?}", &text[..end]);
                }
            }
        }
    }
}
