//! The pictures written in a Quarto page's text (`![Volcano](volcano.png)`),
//! each shown under the line it is written on
//! (`docs/design/done/quarto-page-plan.md`, phase 5; Q601 B): a block like a
//! chunk's result, at its own size, at most as wide as a plot and as the
//! page, or at the width that `{width=50%}` after it asks for.
//!
//! The daemon says each file's size in pixels before the file itself is
//! fetched (`stat_files`), so a picture has its place before it is drawn and
//! the page doesn't move. It is fetched once its block is made, near the
//! view. The files are looked at again once a second, as the document is
//! (`on_disk`): a figure a chunk has just written again is drawn anew.
//!
//! What can't be shown says why, on one line: a file that isn't there, one
//! outside the project, one too large, one that is no picture, a web address
//! that isn't `https://` or doesn't answer. In Restricted Mode nothing is
//! fetched from the web; the project's own pictures show, as in Files.

pub(super) mod find;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use anyhow::Result;
use nsh_base::EditorBlock;
use nsh_core::element::ImageSrc;
use nsh_core::image::Natural;
use nsh_core::prelude::*;
use sandhill_proto::{Call, FileStat};

pub use find::{Picture, Width, find};

use super::{Page, steady};
use crate::daemon::{Daemon, runtime};
use crate::look::{self, palette};
use crate::md_images::{self, Refused};
use crate::media::{self, cache::MediaFile};
use crate::units::file_size;
use crate::workbench::{Link, Workbench};

const EVERY: Duration = Duration::from_secs(1);

/// The largest file, and the most pixels, shown in a page: opening one must
/// not bring a slide scan over a slow link.
const MOST_BYTES: u64 = 50 * 1024 * 1024;
const MOST_PIXELS: u64 = 100_000_000;

/// The tallest a picture is drawn; a taller one is drawn narrower.
const MOST_HEIGHT: f32 = 2.0 * look::PLOT_MAX_WIDTH;

/// The room above a picture and below it.
const PAD: f32 = 4.0;

/// Where a picture's address leads.
#[derive(Clone, Debug, PartialEq)]
enum Place {
    /// A file of the project, by its path.
    File(String),
    Web(String),
    /// Written in the address itself (`data:`).
    Data(String),
    /// Nowhere it is shown from: why.
    Refused(String),
}

/// Where `address` leads from a document in `folder` of `project`.
fn place(address: &str, folder: &str, project: &str) -> Place {
    let starts = |with: &str| {
        let start = address.get(..with.len());
        start.is_some_and(|start| start.eq_ignore_ascii_case(with))
    };
    if starts("https://") {
        return Place::Web(address.to_string());
    }
    if starts("data:") {
        return Place::Data(address.to_string());
    }
    if starts("//") || (address.contains("://") && !starts("file:")) {
        return Place::Refused(format!(
            "Only https:// pictures are loaded from the web: {address}"
        ));
    }
    let outside = match md_images::project_path(address, folder, project) {
        Ok(path) => return Place::File(path),
        Err(Refused::Address) => address.starts_with('~') || starts("file:"),
        Err(Refused::Path) => false,
        Err(Refused::Outside) => true,
    };
    Place::Refused(match outside {
        true => format!("Outside this project, so not shown: {address}"),
        false => format!("Not a file's address: {address}"),
    })
}

/// A file as the daemon last saw it: when it changed, and its bytes.
type Stamp = (i64, u64);

/// What is known of a picture, by its file's path or its web address.
#[derive(Clone, Default, PartialEq)]
struct Known {
    stamp: Option<Stamp>,
    /// The size the daemon said, in pixels.
    said: Option<Size<Points>>,
    /// The size it is drawn at, before it is made to fit.
    size: Option<Size<Points>>,
    /// The copy that is drawn: the one before while a new one comes.
    copy: Option<Copied>,
    /// Why it isn't shown.
    wrong: Option<String>,
    /// The file as it was when it could not be read over a copy that could:
    /// half written, perhaps.
    doubted: Option<Stamp>,
}

/// A copy of a file: the file itself goes with the last of its clones.
#[derive(Clone)]
struct Copied(Rc<MediaFile>);

impl PartialEq for Copied {
    fn eq(&self, other: &Copied) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

fn stamp(stat: &FileStat) -> Option<Stamp> {
    stat.mtime_ms.map(|at| (at, stat.size))
}

impl Known {
    /// Whether the file is still as it was when this was learnt of it.
    fn is_as(&self, stat: &FileStat) -> bool {
        let settled = self.stamp.is_some() || self.wrong.is_some();
        settled && self.stamp == stamp(stat)
    }
}

/// What a picture's block shows.
#[derive(Clone, Debug, PartialEq)]
enum Shown {
    /// It isn't known yet; a web address is asked.
    Loading {
        web: Option<String>,
    },
    /// It has its place, and its file comes.
    Room {
        path: String,
        size: Size<Points>,
    },
    Picture {
        source: String,
        size: Size<Points>,
    },
    /// Why there is none.
    Words(String),
}

/// The size of the picture `stat` tells of; none when only the file itself
/// tells it. `name` is said in why it can't be shown.
fn judged(stat: &FileStat, name: &str) -> Result<Option<Size<Points>>, String> {
    let large = |how: String| Err(format!("Too large to show here ({how}): {name}"));
    if stat.mtime_ms.is_none() {
        return Err(format!("No such file in this project: {name}"));
    }
    let shown = media::is_media(&stat.path) && !media::is_pdf(&stat.path);
    if !shown || stat.directory_revision.is_some() {
        return Err(format!("Not a kind of picture shown here: {name}"));
    }
    if stat.size > MOST_BYTES {
        return large(file_size(stat.size));
    }
    let Some([width, height]) = stat.pixels else {
        return Ok(None);
    };
    if u64::from(width) * u64::from(height) > MOST_PIXELS {
        let said = |n: u32| crate::panes::signal::place::grouped(n.into());
        return large(format!("{} × {} pixels", said(width), said(height)));
    }
    Ok(Some(size(px(width as f32), px(height as f32))))
}

/// How large a picture of `natural` size is drawn in a page with `room`
/// points across: `asked` wide, when its text asks.
fn drawn(natural: Size<Points>, asked: Option<Width>, room: f32) -> Size<Points> {
    let (width, height) = (natural.width.0.max(1.0), natural.height.0.max(1.0));
    let wide = match asked {
        None => width.min(look::PLOT_MAX_WIDTH),
        Some(Width::Points(asked)) => asked,
        Some(Width::Part(part)) => room * part,
    };
    let scale = (wide.min(room).max(1.0) / width).min(MOST_HEIGHT / height);
    size(px(width * scale), px(height * scale))
}

/// A block's id: its picture's address, and which of those with it it is.
fn block_id(address: &str, nth: usize) -> SharedString {
    format!("picture/{nth}/{address}").into()
}

fn parse_id(id: &str) -> Option<(usize, &str)> {
    let (nth, address) = id.strip_prefix("picture/")?.split_once('/')?;
    Some((nth.parse().ok()?, address))
}

/// The pictures in a page's text, kept with the page.
#[derive(Clone)]
pub struct Pictures {
    /// As last read with the chunks.
    list: Signal<Rc<Vec<Picture>>>,
    known: Signal<HashMap<String, Known>>,
    /// How wide a block is, once one was drawn.
    width: Signal<f32>,
    /// The files being fetched.
    coming: Rc<RefCell<HashSet<String>>>,
}

impl Pictures {
    pub(super) fn new() -> Pictures {
        Pictures {
            list: signal(Rc::default()),
            known: signal(HashMap::new()),
            width: signal(look::PLOT_MAX_WIDTH),
            coming: Rc::default(),
        }
    }

    /// The page opens on `found`. A web address that didn't answer is asked
    /// again. The copies are let go of; their sizes stay, for the page left
    /// for this one and come back to.
    pub(super) fn open(&self, found: &Rc<Vec<Picture>>) {
        self.known.update(|known| {
            known.retain(|key, known| known.wrong.is_none() || key.starts_with('/'));
            for known in known.values_mut() {
                known.copy = None;
            }
        });
        self.list.set(found.clone());
    }

    /// The pictures were read again.
    pub(super) fn read(&self, found: &Rc<Vec<Picture>>) {
        if self.list.with_untracked(|list| list != found) {
            self.list.set(found.clone());
        }
    }

    /// A block of the page is `width` wide.
    pub(super) fn wide(&self, wb: &Workbench, width: f32) {
        if (self.width.get_untracked() - width).abs() > 0.5 {
            steady(wb, || self.width.set(width));
        }
    }

    fn place(wb: &Workbench, address: &str) -> Place {
        let folder = (wb.notebook).with_untracked(|nb| nb.as_ref().map(|nb| nb.folder().into()));
        let folder: String = folder.unwrap_or_default();
        place(address, &folder, &wb.project_path().unwrap_or_default())
    }

    /// What is shown for `address`, tracked.
    fn shown(&self, wb: &Workbench, address: &str) -> Shown {
        let (key, web) = match Self::place(wb, address) {
            Place::Refused(why) => return Shown::Words(why),
            Place::Web(url) if wb.restricted_signal().get() => {
                let _ = url;
                let what = "load pictures from the web";
                return Shown::Words(crate::window::restricted_text(what));
            }
            Place::Web(url) => (url.clone(), Some(url)),
            Place::Data(data) => return written(&data),
            Place::File(path) => (path, None),
        };
        self.known.with(|known| {
            let Some(known) = known.get(&key) else {
                return Shown::Loading { web };
            };
            if let Some(why) = &known.wrong {
                return Shown::Words(why.clone());
            }
            match (known.size, &known.copy, web) {
                (Some(size), Some(copy), _) => Shown::Picture {
                    source: copy.0.path().display().to_string(),
                    size,
                },
                (Some(size), None, Some(source)) => Shown::Picture { source, size },
                (Some(size), None, None) => Shown::Room { path: key, size },
                (None, _, web) => Shown::Loading { web },
            }
        })
    }

    /// The `nth` picture of `address` down the page, from 1, as last read.
    fn picture<T>(&self, address: &str, nth: usize, said: impl Fn(&Picture) -> T) -> Option<T> {
        self.list.with(|list| {
            let mut these = list.iter().filter(|p| p.address == address);
            these.nth(nth.saturating_sub(1)).map(said)
        })
    }

    /// Each picture's block, under the line it is written on now.
    pub(super) fn blocks(&self, wb: &Workbench, page: &Page) -> Vec<EditorBlock> {
        let mut list = self.list.get();
        if !list.is_empty() && page.inner.read.get() != page.inner.typed.get() {
            // Typed since it was read: a new address is asked once typing
            // pauses, and shows then.
            let read: HashSet<&str> = list.iter().map(|p| p.address.as_str()).collect();
            let now = untracked(|| page.now(wb));
            let now = now.pictures().iter();
            let now = now.filter(|p| read.contains(p.address.as_str()));
            list = Rc::new(now.cloned().collect());
        }
        let width = self.width.get();
        let mut nth: HashMap<&str, usize> = HashMap::new();
        let block = |picture: &Picture, nth: usize| {
            let height = match self.shown(wb, &picture.address) {
                Shown::Room { size, .. } | Shown::Picture { size, .. } => {
                    let asked = self.picture(&picture.address, nth, |p| p.width);
                    drawn(size, asked.flatten(), width).height.0 + 2.0 * PAD
                }
                Shown::Loading { .. } | Shown::Words(_) => look::control_row() + 2.0 * PAD,
            };
            EditorBlock::below(block_id(&picture.address, nth), picture.line, px(height))
        };
        let blocks = list.iter().map(|picture| {
            let nth = nth.entry(&picture.address).or_default();
            *nth += 1;
            block(picture, *nth)
        });
        blocks.collect()
    }

    /// What the block `id` holds; none when it isn't a picture's.
    pub(super) fn block(&self, wb: &Workbench, id: &str) -> Option<AnyElement> {
        let (nth, address) = parse_id(id)?;
        let caption = untracked(|| self.picture(address, nth, |p| p.caption.clone()));
        let caption = caption.filter(|c| !c.trim().is_empty());
        let label = SharedString::from(caption.unwrap_or_else(|| address.to_string()));
        let shown = {
            let (this, wb, address) = (self.clone(), wb.clone(), address.to_string());
            computed(move || this.shown(&wb, &address))
        };
        let asked = {
            let (this, address) = (self.clone(), address.to_string());
            computed(move || this.picture(&address, nth, |p| p.width).flatten())
        };
        let (this, wide) = (self.clone(), self.width);
        let (page_wb, wide_wb) = (wb.clone(), wb.clone());
        let content = dynamic(move || match shown.get() {
            Shown::Loading { web } => view()
                .child(line("Loading the picture…", palette().faint))
                .children(web.map(|url| this.probe(&page_wb, url)))
                .into_element(),
            Shown::Room { path, .. } => {
                untracked(|| this.fetch(&page_wb, path));
                view().into_element()
            }
            Shown::Picture { source, size } => {
                let at = move || drawn(size, asked.get(), wide.get());
                // White under it in Dark too: a figure's empty parts are
                // paper. The line shows where a white one ends in Light; it
                // lies over the picture, which keeps its size.
                let corners = px(look::CODE_RADIUS);
                let edge = view().absolute().inset_0().rounded(corners);
                view()
                    .relative()
                    .w(move || Length::from(at().width))
                    .h(move || Length::from(at().height))
                    .bg(look::web_page_backing())
                    .rounded(corners)
                    .overflow_hidden()
                    .child(
                        image(ImageSrc::from(source).size(size))
                            .size_full()
                            .object_fit(ResizeMode::Contain)
                            .label(label.clone())
                            .test_id("page-picture"),
                    )
                    .child(edge.border(px(1.0)).border_color(palette().line))
                    .into_element()
            }
            Shown::Words(why) => line(why, palette().muted),
        });
        let this = self.clone();
        let measured = move |b: &Bounds<Points>| {
            if b.size.width.0 > 0.0 {
                this.wide(&wide_wb, b.size.width.0);
            }
        };
        let content = view().py(px(PAD)).size_full().child(content);
        Some(
            content
                .on_layout(measured)
                .test_id(&format!("picture-{address}"))
                .into_element(),
        )
    }

    /// Asks a web address for its picture's size: the picture itself, drawn
    /// too small to see, which is then in memory.
    fn probe(&self, wb: &Workbench, url: String) -> AnyElement {
        let answered = {
            let (this, wb, url) = (self.clone(), wb.clone(), url.clone());
            move |known: Known| {
                steady(&wb, || {
                    this.known.update(|all| {
                        all.insert(url.clone(), known);
                    });
                });
            }
        };
        let failed = answered.clone();
        let why = format!("Could not be loaded: {url}");
        image(ImageSrc::from(url))
            .absolute()
            .w(px(1.0))
            .h(px(1.0))
            .opacity(0.0)
            .on_load(move |pixels: &Size<DevicePixels>| {
                answered(Known {
                    size: Some(size(px(pixels.width.0 as f32), px(pixels.height.0 as f32))),
                    ..Known::default()
                });
            })
            .on_error(move |_: &str| {
                failed(Known {
                    wrong: Some(why.clone()),
                    ..Known::default()
                });
            })
            .test_id("picture-probe")
            .into_element()
    }

    /// The project's files among the pictures, each once.
    fn files(&self, wb: &Workbench) -> Vec<String> {
        let list = self.list.get_untracked();
        let mut files: Vec<String> = (list.iter())
            .filter_map(|picture| match Self::place(wb, &picture.address) {
                Place::File(path) => Some(path),
                _ => None,
            })
            .collect();
        files.sort_unstable();
        files.dedup();
        files
    }

    /// Asks the daemon how the pictures' files are now, and the size of
    /// those that are new or changed.
    async fn ask(self, wb: Workbench) {
        let ready = wb.link.get_untracked() == Link::Ready;
        let files = self.files(&wb);
        let Some(daemon) = wb.daemon().filter(|_| ready && !files.is_empty()) else {
            return;
        };
        let stats = |paths: Vec<String>, pixels: bool| {
            let stats = daemon.call::<Vec<FileStat>>(Call::StatFiles { paths, pixels });
            // Not answered: nothing is known of them, not that they are gone.
            async move { stats.await.unwrap_or_default() }
        };
        let seen = |path: &String| self.known.with_untracked(|known| known.contains_key(path));
        let (seen, mut news): (Vec<String>, _) = files.into_iter().partition(seen);
        if !seen.is_empty() {
            let mut stats = stats(seen, false).await;
            self.known.with_untracked(|known| {
                stats.retain(|stat| known.get(&stat.path).is_none_or(|k| !k.is_as(stat)));
            });
            news.extend(stats.into_iter().map(|stat| stat.path));
        }
        if !news.is_empty() {
            self.told(&wb, stats(news, true).await);
        }
    }

    fn told(&self, wb: &Workbench, news: Vec<FileStat>) {
        if news.is_empty() {
            return;
        }
        let project = wb.project_path().unwrap_or_default();
        let mut fetch = Vec::new();
        let take = |known: &mut HashMap<String, Known>| {
            for stat in news {
                let judged = judged(&stat, name(&stat.path, &project));
                let known = known.entry(stat.path.clone()).or_default();
                // Gone at one look: it may be being written again.
                if stat.mtime_ms.is_none() && known.copy.is_some() && known.stamp.is_some() {
                    known.stamp = None;
                    continue;
                }
                match judged {
                    Err(why) => {
                        *known = Known {
                            wrong: Some(why),
                            ..Known::default()
                        }
                    }
                    Ok(said) => {
                        known.wrong = None;
                        known.said = said;
                        if known.copy.is_none() {
                            known.size = said;
                        }
                        // One already drawn is drawn anew; one whose size
                        // only the file tells is asked for it.
                        if known.copy.is_some() || said.is_none() {
                            fetch.push(stat.path.clone());
                        }
                    }
                }
                known.stamp = stamp(&stat);
            }
        };
        steady(wb, || self.known.update(take));
        for path in fetch {
            self.fetch(wb, path);
        }
    }

    /// Fetches the file `path`, once at a time, and draws it.
    fn fetch(&self, wb: &Workbench, path: String) {
        let Some(daemon) = wb.daemon() else {
            return;
        };
        let known = |path: &str| self.known.with_untracked(|known| known.get(path).cloned());
        let Some(before) = known(&path) else {
            return;
        };
        if !self.coming.borrow_mut().insert(path.clone()) {
            return;
        }
        let (this, wb_now) = (self.clone(), wb.clone());
        wb.task(async move {
            let copied = copied(&daemon, path.clone(), before.said).await;
            this.coming.borrow_mut().remove(&path);
            let project = wb_now.project_path().unwrap_or_default();
            let mut again = false;
            steady(&wb_now, || {
                this.known.update(|all| {
                    let Some(known) = all.get_mut(&path) else {
                        return;
                    };
                    // It changed while it came.
                    if known.stamp != before.stamp {
                        again = known.wrong.is_none();
                        return;
                    }
                    match copied {
                        Ok((copy, size)) => {
                            known.size = Some(size);
                            known.copy = Some(Copied(Rc::new(copy)));
                        }
                        // The one before stays, and it is asked once more.
                        Err(_) if known.copy.is_some() && known.doubted != known.stamp => {
                            known.doubted = known.stamp.take();
                        }
                        Err(why) => {
                            tracing::info!("page picture {path}: {why:#}");
                            known.copy = None;
                            known.size = None;
                            let name = name(&path, &project);
                            known.wrong = Some(format!("Could not be read: {name}"));
                        }
                    }
                });
            });
            if again {
                this.fetch(&wb_now, path);
            }
        });
    }

    /// Lives with the page's view: looks at the files when the text names
    /// others, when the daemon answers again, and once a second.
    pub(super) fn follow(&self, wb: &Workbench) {
        let (this, here) = (self.clone(), wb.clone());
        effect(move || {
            this.list.with(|_| ());
            here.link.with(|_| ());
            untracked(|| here.task(this.clone().ask(here.clone())));
        });
        let (this, wb) = (self.clone(), wb.clone());
        spawn(async move {
            loop {
                let _ = runtime()
                    .spawn(async { tokio::time::sleep(EVERY).await })
                    .await;
                this.clone().ask(wb.clone()).await;
            }
        });
    }
}

/// `path` as it is said: from the project's folder.
fn name<'a>(path: &'a str, project: &str) -> &'a str {
    let inside = path.strip_prefix(project).unwrap_or(path);
    inside.trim_start_matches('/')
}

/// A copy of the file `path`, and its size: `said`, or what the copy says.
async fn copied(
    daemon: &Rc<Daemon>,
    path: String,
    said: Option<Size<Points>>,
) -> Result<(MediaFile, Size<Points>)> {
    let copy = media::load(daemon, path).await?;
    if let Some(size) = said {
        return Ok((copy, size));
    }
    let at = copy.path().to_path_buf();
    let bytes = runtime()
        .spawn_blocking(move || std::fs::read(at))
        .await??;
    let natural = Natural::of(&bytes).map(|natural| natural.points(1.0));
    let natural = natural.filter(|n| {
        n.width.0 >= 1.0 && n.height.0 >= 1.0 && n.width.0 * n.height.0 <= MOST_PIXELS as f32
    });
    Ok((copy, natural.ok_or_else(|| anyhow::anyhow!("no picture"))?))
}

/// The picture written in a `data:` address.
fn written(data: &str) -> Shown {
    let bytes = (data.split_once(";base64,"))
        .and_then(|(_, data)| sandhill_proto::decode_base64(data).ok());
    let natural = bytes.and_then(|bytes| Natural::of(&bytes));
    match natural {
        Some(natural) => Shown::Picture {
            source: data.to_string(),
            size: natural.points(1.0),
        },
        None => Shown::Words("The picture written in this address can't be read.".into()),
    }
}

fn line(words: impl Into<SharedString>, colour: AdaptiveColor) -> AnyElement {
    let words = words.into();
    view()
        .h(move || px(look::control_row()))
        .justify_center()
        .child(
            text(words)
                .text_size(move || px(look::small()))
                .text_color(colour)
                .number_of_lines(1),
        )
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stat(path: &str, size: u64, pixels: Option<[u32; 2]>) -> FileStat {
        FileStat {
            path: path.into(),
            mtime_ms: Some(1),
            size,
            directory_revision: None,
            pixels,
        }
    }

    #[test]
    fn an_address_leads_to_the_project_or_says_why_not() {
        let place = |address: &str| place(address, "/lab/project/reports", "/lab/project");
        let file = |path: &str| Place::File(path.into());
        assert_eq!(place("a.png"), file("/lab/project/reports/a.png"));
        assert_eq!(place("../a%20b.png"), file("/lab/project/a b.png"));
        assert_eq!(
            place("my plot.png"),
            file("/lab/project/reports/my plot.png")
        );
        for web in ["https://example.org/a.png", "HTTPS://example.org/a.png"] {
            assert_eq!(place(web), Place::Web(web.into()));
        }
        for (address, why) in [
            ("http://example.org/a.png", "Only https://"),
            ("//example.org/a.png", "Only https://"),
            ("../../a.png", "Outside this project"),
            ("/etc/a.png", "Outside this project"),
            ("~/a.png", "Outside this project"),
            ("file:///etc/a.png", "Outside this project"),
            ("a%2.png", "Not a file's address"),
            ("fig:one.png", "Not a file's address"),
        ] {
            let Place::Refused(said) = place(address) else {
                panic!("{address}");
            };
            assert!(said.starts_with(why), "{address}: {said}");
            assert!(said.ends_with(address), "{address}: {said}");
        }
    }

    #[test]
    fn what_cannot_be_shown_says_why() {
        let of = |stat: &FileStat| judged(stat, "a").map(|size| size.map(|s| s.width.0));
        assert_eq!(of(&stat("/a.png", 9, Some([70, 50]))), Ok(Some(70.0)));
        assert_eq!(of(&stat("/a.svg", 9, None)), Ok(None));
        let gone = FileStat {
            mtime_ms: None,
            ..stat("/a.png", 0, None)
        };
        let folder = FileStat {
            directory_revision: Some("1".into()),
            ..stat("/a.png", 0, None)
        };
        for (stat, why) in [
            (gone, "No such file in this project: a"),
            (folder, "Not a kind of picture shown here: a"),
            (
                stat("/a.pdf", 9, None),
                "Not a kind of picture shown here: a",
            ),
            (
                stat("/a.qmd", 9, None),
                "Not a kind of picture shown here: a",
            ),
            (
                stat("/a.png", 60 << 20, Some([70, 50])),
                "Too large to show here (60.0 MB): a",
            ),
            (
                stat("/a.png", 9, Some([30_000, 20_000])),
                "Too large to show here (30,000 × 20,000 pixels): a",
            ),
        ] {
            assert_eq!(of(&stat), Err(why.to_string()));
        }
    }

    #[test]
    fn a_picture_keeps_its_shape_and_fits() {
        let at = |w: f32, h: f32, room: f32| {
            let size = drawn(size(px(w), px(h)), None, room);
            (size.width.0.round(), size.height.0.round())
        };
        assert_eq!(at(300.0, 200.0, 900.0), (300.0, 200.0));
        assert_eq!(at(2100.0, 1500.0, 900.0), (720.0, 514.0));
        assert_eq!(at(2100.0, 1500.0, 420.0), (420.0, 300.0));
        assert_eq!(at(1000.0, 10_000.0, 900.0), (144.0, 1440.0));
    }

    #[test]
    fn a_picture_is_as_wide_as_its_text_asks() {
        let at = |asked: Width, room: f32| {
            let size = drawn(size(px(300.0), px(200.0)), Some(asked), room);
            (size.width.0.round(), size.height.0.round())
        };
        assert_eq!(at(Width::Points(150.0), 900.0), (150.0, 100.0));
        assert_eq!(at(Width::Points(600.0), 900.0), (600.0, 400.0));
        assert_eq!(at(Width::Part(0.5), 900.0), (450.0, 300.0));
        // Never wider than the page.
        assert_eq!(at(Width::Points(3000.0), 840.0), (840.0, 560.0));
        assert_eq!(at(Width::Part(2.0), 420.0), (420.0, 280.0));
    }

    #[test]
    fn a_blocks_id_names_its_picture() {
        for address in ["a.png", "../figures/a b.png", "https://example.org/a/b.png"] {
            assert_eq!(parse_id(&block_id(address, 2)), Some((2, address)));
        }
        assert_eq!(parse_id("3/out/1"), None);
    }
}
