//! Copy the Tracks to This Mac (phase 4 of
//! `docs/design/done/genome-browser-plan.md`, sections 7 and 8; Juanjose,
//! 2026-12-07, Q945: A): the Signal's ⋯ offers it with the tracks' size.
//! A review names what is copied (each bigWig with its size, the open
//! regions and the changed regions as BED files, the IGV session) and the
//! folder, picked with the system's folder picker; Copy the Tracks then
//! copies them with the mechanism Download to this Mac uses (4 MiB pieces,
//! a temporary name until whole) into a new folder, with a progress card
//! and Stop in the window's stack of notices. The alignments stay on the
//! server. The folder holds `igv_session.xml`, with paths relative to
//! itself, for people who use IGV; Sandhill never starts IGV, checks for it
//! or links to it.

use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use base64::Engine;
use nsh_core::prelude::*;
use sandhill_proto::{
    Call, FileBytes, MAX_READ_BYTES, QuickColours, SIGNAL_IGV_SESSION, SignalCopy, SignalCopyFile,
    SignalCopyKind, SignalDescription,
};

use super::place::{self, Window};
use super::{SignalTab, device_said, group_order};
use crate::look::motion::Moves as _;
use crate::look::{self, Floats as _, palette};
use crate::quick::single_cell::python::download::decimal_size;
use crate::workbench::Workbench;

/// Pieces asked for ahead of the one being written: enough to keep the
/// link busy, few enough that the tab's own reads aren't held behind a
/// queue of 5.6 MB answers.
const IN_FLIGHT: usize = 2;

/// The review over the Signal: what is copied and where to.
#[derive(Clone, Debug, PartialEq)]
pub struct Review {
    /// The daemon's list, once read, or why it couldn't be.
    pub listing: Option<Result<SignalCopy, String>>,
    /// The folder the new folder is made in: Downloads at first.
    pub parent: PathBuf,
    /// The bytes free there.
    pub free: Option<u64>,
    /// The place in view when the review opened: the session's locus.
    pub window: Option<Window>,
}

/// A copy under way, as its card in the stack shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CopyTask {
    /// The new folder on this Mac.
    pub folder: String,
    /// The file being copied.
    pub file: String,
    pub done: u64,
    pub total: u64,
    pub files_done: usize,
    pub files: usize,
    pub stopping: bool,
}

/// How a copy ended, for the check aid.
#[derive(Clone, Debug, PartialEq)]
pub struct Copied {
    pub folder: PathBuf,
    pub files: usize,
    pub bytes: u64,
    pub seconds: f64,
    pub result: Result<(), String>,
}

/// ⋯'s item, with the tracks' size: "Copy the Tracks to This Mac
/// (1.6 GB)…".
pub fn menu_label(d: &SignalDescription) -> String {
    let bytes: u64 = d.tracks.iter().map(|t| t.bytes).sum();
    if bytes == 0 {
        "Copy the Tracks to This Mac…".into()
    } else {
        format!("Copy the Tracks to This Mac ({})…", decimal_size(bytes))
    }
}

/// The name of the folder made for `analysis`'s tracks.
pub fn folder_name(analysis: &str) -> String {
    let clean: String = analysis
        .chars()
        .map(|c| if matches!(c, '/' | ':') { '-' } else { c })
        .collect();
    let clean = clean.trim().trim_start_matches('.');
    if clean.is_empty() {
        "Signal tracks".into()
    } else {
        format!("{clean} tracks")
    }
}

/// The Mac's Downloads folder.
fn downloads() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
        .join("Downloads")
}

/// The bytes free for a new file in `folder`'s volume.
pub fn free_bytes(folder: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `path` is a valid C string and `stat` is a writable statvfs.
    let ok = unsafe { libc::statvfs(path.as_ptr(), &mut stat) } == 0;
    ok.then(|| stat.f_bavail as u64 * stat.f_frsize as u64)
}

/// `path` with the home folder said as `~`.
pub fn home_said(path: &Path) -> String {
    let shown = path.to_string_lossy().into_owned();
    match std::env::var("HOME") {
        Ok(home) if !home.is_empty() && shown.starts_with(&home) => {
            format!("~{}", &shown[home.len()..])
        }
        _ => shown,
    }
}

/// The words of a review's row for `file`: what it is, and its file's
/// name under it.
pub fn file_words(file: &SignalCopyFile, copy: &SignalCopy, left_out: &[String]) -> String {
    let higher = copy.higher.as_deref().unwrap_or("the first group");
    let regions = |n: Option<u64>| {
        n.map(|n| {
            format!(
                ", {} {}",
                place::grouped(n),
                match (n == 1, copy.chip) {
                    (true, false) => "region",
                    (false, false) => "regions",
                    (true, true) => "peak",
                    (false, true) => "peaks",
                }
            )
        })
        .unwrap_or_default()
    };
    match file.kind {
        SignalCopyKind::Track => match (&file.sample, &file.group) {
            (Some(sample), _) if left_out.contains(sample) => format!("{sample} (left out)"),
            (Some(sample), _) => sample.clone(),
            (None, Some(group)) => format!("{group}, its samples together"),
            (None, None) => file.name.clone(),
        },
        // ChIP-seq's peaks, gained and lost in the first group.
        SignalCopyKind::OpenRegions if copy.chip => format!("Peaks{}", regions(file.regions)),
        SignalCopyKind::Opened if copy.chip => {
            format!("Gained in {higher}{}", regions(file.regions))
        }
        SignalCopyKind::Closed if copy.chip => {
            format!("Lost in {higher}{}", regions(file.regions))
        }
        SignalCopyKind::OpenRegions => format!("Open regions{}", regions(file.regions)),
        SignalCopyKind::Opened => format!("Opened in {higher}{}", regions(file.regions)),
        SignalCopyKind::Closed => format!("Closed in {higher}{}", regions(file.regions)),
    }
}

/// The review's line under its title.
pub fn review_line(analysis: &str, device: &str) -> String {
    format!(
        "{analysis}’s tracks and regions, with an IGV session, go into a new folder on this Mac. The alignments stay on {device}."
    )
}

/// What is short of room: "This Mac has 1.2 GB free there; the copy needs
/// 1.6 GB.", or none.
pub fn room_problem(needed: u64, free: Option<u64>) -> Option<String> {
    let free = free?;
    // A little to spare for the session and the system.
    (free < needed.saturating_add(needed / 50 + 50_000_000)).then(|| {
        format!(
            "This Mac has {} free there; the copy needs {}.",
            decimal_size(free),
            decimal_size(needed)
        )
    })
}

// ---- The IGV session ---------------------------------------------------

/// A signal track or a region list in the session.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionTrack {
    /// The file's name in the folder: the session's own folder.
    pub file: String,
    pub name: String,
    /// `0xRRGGBB`.
    pub colour: u32,
}

/// IGV's own name for a genome Sandhill names by its assembly, when IGV
/// has one ("GRCh38.p14" is IGV's "hg38").
pub fn igv_genome(genome: &str) -> Option<&'static str> {
    let assembly = genome.split(".p").next().unwrap_or(genome);
    Some(match assembly {
        "GRCh38" => "hg38",
        "GRCh37" => "hg19",
        "GRCm39" => "mm39",
        "GRCm38" => "mm10",
        "GRCz11" => "danRer11",
        "mRatBN7.2" | "mRatBN7" => "rn7",
        _ => return None,
    })
}

/// IGV's locus for a window: 1-based, the end included, no commas.
pub fn igv_locus(w: &Window) -> String {
    let (start, end) = w.bases();
    format!("{}:{}-{}", w.chromosome, u64::from(start) + 1, end)
}

/// The session's signal tracks and region lists: every group's track
/// first, in Your samples' order and the project's colours, then every
/// sample's in its group's colour; the open regions in grey, the opened
/// and closed regions in the project's higher and lower colours.
pub fn session_tracks(
    copy: &SignalCopy,
    d: &SignalDescription,
    levels: &[String],
    colours: &QuickColours,
) -> (Vec<SessionTrack>, Vec<SessionTrack>) {
    let groups = group_order(d, levels);
    let colour_of = |group: &str| {
        let at = groups.iter().position(|g| g == group).unwrap_or(0);
        super::colour::parse(&colours.group(group, at, groups.len())).unwrap_or(0x7F7F7F)
    };
    let tracks: Vec<&SignalCopyFile> = copy
        .files
        .iter()
        .filter(|f| f.kind == SignalCopyKind::Track)
        .collect();
    let mut signal = Vec::new();
    for sample in [false, true] {
        for group in &groups {
            for file in tracks
                .iter()
                .filter(|f| f.group.as_deref() == Some(group.as_str()))
                .filter(|f| f.sample.is_some() == sample)
            {
                signal.push(SessionTrack {
                    file: file.name.clone(),
                    name: file_words(file, copy, &d.left_out).replace(", its samples together", ""),
                    colour: colour_of(group),
                });
            }
        }
    }
    let higher = colours_or(&colours.higher, 0xE41A1C);
    let lower = colours_or(&colours.lower, 0x1F78B4);
    let features = copy
        .files
        .iter()
        .filter_map(|file| {
            let colour = match file.kind {
                SignalCopyKind::Track => return None,
                SignalCopyKind::OpenRegions => 0x808080,
                SignalCopyKind::Opened => higher,
                SignalCopyKind::Closed => lower,
            };
            let name = file_words(file, copy, &[]);
            let name = name.split(", ").next().unwrap_or(&name).to_string();
            Some(SessionTrack {
                file: file.name.clone(),
                name,
                colour,
            })
        })
        .collect();
    (signal, features)
}

fn colours_or(text: &str, fallback: u32) -> u32 {
    super::colour::parse(text).unwrap_or(fallback)
}

/// Text for an XML attribute.
fn attribute(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

fn rgb(colour: u32) -> String {
    format!(
        "{},{},{}",
        (colour >> 16) & 0xFF,
        (colour >> 8) & 0xFF,
        colour & 0xFF
    )
}

/// The IGV session (IGV desktop's session format, version 8, as IGV
/// 2.19.9 writes and reads it): `genome` IGV's name for the genome,
/// `locus` where it opens; every path relative to the session's own
/// folder, so the folder can be moved or sent whole. The signal tracks
/// share one scale (IGV's group autoscale), as on the Signal tab.
pub fn igv_session(
    genome: &str,
    locus: Option<&str>,
    signal: &[SessionTrack],
    features: &[SessionTrack],
) -> String {
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n");
    xml.push_str(&format!("<Session genome=\"{}\"", attribute(genome)));
    if let Some(locus) = locus {
        xml.push_str(&format!(" locus=\"{}\"", attribute(locus)));
    }
    xml.push_str(" nextAutoscaleGroup=\"2\" version=\"8\">\n    <Resources>\n");
    for track in signal.iter().chain(features) {
        xml.push_str(&format!(
            "        <Resource name=\"{}\" path=\"{}\"/>\n",
            attribute(&track.name),
            attribute(&track.file)
        ));
    }
    xml.push_str("    </Resources>\n    <Panel name=\"DataPanel\">\n");
    for track in signal {
        xml.push_str(&format!(
            "        <Track attributeKey=\"{name}\" autoScale=\"true\" autoscaleGroup=\"1\" color=\"{colour}\" fontSize=\"10\" id=\"{id}\" name=\"{name}\" renderer=\"BAR_CHART\" visible=\"true\" windowFunction=\"mean\"/>\n",
            name = attribute(&track.name),
            colour = rgb(track.colour),
            id = attribute(&track.file),
        ));
    }
    xml.push_str("    </Panel>\n    <Panel name=\"FeaturePanel\">\n");
    for track in features {
        xml.push_str(&format!(
            "        <Track attributeKey=\"{name}\" color=\"{colour}\" fontSize=\"10\" id=\"{id}\" name=\"{name}\" visible=\"true\"/>\n",
            name = attribute(&track.name),
            colour = rgb(track.colour),
            id = attribute(&track.file),
        ));
    }
    xml.push_str("    </Panel>\n</Session>\n");
    xml
}

// ---- Opening the review ------------------------------------------------

impl SignalTab {
    /// ⋯'s Copy the Tracks to This Mac…: the review over the Signal, its
    /// list read from the daemon.
    pub fn copy_review(&self, wb: &Workbench) {
        let parent = downloads();
        let free = free_bytes(&parent);
        self.inner().copy_review.set(Some(Review {
            listing: None,
            parent,
            free,
            window: self.inner().window.get_untracked(),
        }));
        let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
            self.set_listing(Err(format!("Not connected to {}.", device_said(&wb.host))));
            return;
        };
        // The review only lists: nothing is written into the analysis
        // until Copy the Tracks is pressed.
        let call = daemon.call::<SignalCopy>(Call::SignalCopy {
            project,
            write: false,
        });
        let tab = self.clone();
        wb.task(async move {
            tab.set_listing(call.await.map_err(|err| format!("{err:#}")));
        });
    }

    fn set_listing(&self, listing: Result<SignalCopy, String>) {
        self.inner().copy_review.update(|r| {
            if let Some(r) = r {
                r.listing = Some(listing);
            }
        });
    }

    /// The review's Cancel, Escape or a click outside it.
    pub fn copy_cancel(&self) {
        self.inner().copy_review.set(None);
    }

    /// Choose…: the system's folder picker, Downloads first.
    fn copy_choose(&self, wb: &Workbench) {
        let start = self
            .inner()
            .copy_review
            .with_untracked(|r| r.as_ref().map(|r| r.parent.clone()))
            .unwrap_or_else(downloads);
        let picked = crate::checks::pick_paths(
            nsh_core::file_dialog::OpenDialog::folders()
                .directory(start)
                .button_label("Choose"),
        );
        let tab = self.clone();
        wb.task(async move {
            if let Ok(Some(paths)) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                tab.copy_parent(path);
            }
        });
    }

    /// The folder the new folder goes in, as Choose… sets it.
    pub fn copy_parent(&self, parent: PathBuf) {
        let free = free_bytes(&parent);
        self.inner().copy_review.update(|r| {
            if let Some(r) = r {
                r.parent = parent;
                r.free = free;
            }
        });
    }

    /// Copy the Tracks: a new folder in the one chosen, and the copy in
    /// the stack of notices until it ends.
    pub fn copy_start(&self, wb: &Workbench) {
        let Some(review) = self.inner().copy_review.get_untracked() else {
            return;
        };
        let Some(Ok(reviewed)) = review.listing.clone() else {
            return;
        };
        let (Some(daemon), Some(d), Some(project)) =
            (wb.daemon(), self.description_untracked(), wb.project_path())
        else {
            return;
        };
        let (levels, colours) = super::levels_and_colours(wb, &d);
        // Now the changed regions' BED files are written on the server,
        // and the list read again with every file's size now.
        let written = daemon.call::<SignalCopy>(Call::SignalCopy {
            project,
            write: true,
        });
        let copy = reviewed;
        // A new folder, never one there already (Downloads made first if
        // this Mac has none, as Download to this Mac does).
        let folder =
            crate::panes::files::download::free_name(&review.parent, &folder_name(&copy.name));
        if let Err(err) =
            std::fs::create_dir_all(&review.parent).and_then(|()| std::fs::create_dir(&folder))
        {
            wb.notice
                .problem(format!("Could not make {}: {err}", home_said(&folder)));
            return;
        }
        self.inner().copy_review.set(None);
        let total: u64 = copy.files.iter().map(|f| f.bytes).sum();
        let notices = wb.notice;
        let id = notices.start_copy(CopyTask {
            folder: home_said(&folder),
            file: copy
                .files
                .first()
                .map(|f| f.name.clone())
                .unwrap_or_default(),
            done: 0,
            total,
            files_done: 0,
            files: copy.files.len() + 1,
            stopping: false,
        });
        *self.inner().copied.borrow_mut() = None;
        self.inner().copy_card.set(Some(id));
        self.inner().copying.set(true);
        let tab = self.clone();
        let device = device_said(&wb.host);
        let locus = review.window.as_ref().map(igv_locus);
        wb.task(async move {
            let started = Instant::now();
            let copy = match written.await {
                Ok(copy) => copy,
                Err(err) => {
                    let _ = std::fs::remove_dir(&folder);
                    notices.remove(id);
                    notices.problem(format!("Could not copy the tracks: {err:#}"));
                    tab.inner().copy_card.set(None);
                    tab.inner().copying.set(false);
                    return;
                }
            };
            let total: u64 = copy.files.iter().map(|f| f.bytes).sum();
            notices.update_copy(id, |t| {
                t.total = total;
                t.files = copy.files.len() + 1;
            });
            let (signal, features) = session_tracks(&copy, &d, &levels, &colours);
            let genome = copy.genome.split(".p").next().unwrap_or(&copy.genome);
            let session = igv_session(
                igv_genome(&copy.genome).unwrap_or(genome),
                locus.as_deref(),
                &signal,
                &features,
            );
            let result = copy_files(&daemon, &copy.files, &folder, notices, id, &device).await;
            let result = result.and_then(|()| {
                std::fs::write(folder.join(SIGNAL_IGV_SESSION), session.as_bytes()).map_err(|err| {
                    Ended::Failed(format!("Could not write the IGV session: {err}."))
                })
            });
            let seconds = started.elapsed().as_secs_f64();
            notices.remove(id);
            let files = copy.files.len() + 1;
            match &result {
                Ok(()) => {
                    notices.notice(format!(
                        "Copied the tracks to {}: {files} files, {}, in {}.",
                        home_said(&folder),
                        decimal_size(total),
                        crate::units::duration((seconds * 1000.0) as i64)
                    ));
                    // Shown in Finder, as Download to this Mac does; not
                    // while the check aid drives the app.
                    if crate::checks::folder().is_none() {
                        let _ = reveal_path(folder.clone()).await;
                    }
                }
                Err(Ended::Stopped) => {
                    clean_up(&folder, &copy.files);
                    notices.notice("Stopped copying the tracks. Nothing was kept.");
                }
                Err(Ended::Failed(err)) => {
                    clean_up(&folder, &copy.files);
                    notices.problem(format!(
                        "Could not copy the tracks: {err} Nothing was kept."
                    ));
                }
            }
            *tab.inner().copied.borrow_mut() = Some(Copied {
                folder,
                files,
                bytes: total,
                seconds,
                result: result.map_err(|ended| match ended {
                    Ended::Stopped => "stopped".to_string(),
                    Ended::Failed(err) => err,
                }),
            });
            tab.inner().copy_card.set(None);
            tab.inner().copying.set(false);
        });
    }
}

/// Stop, on the copy's card.
pub fn stop(notices: crate::notices::Notices, id: u64) {
    notices.update_copy(id, |t| t.stopping = true);
}

/// Why a copy ended before the end.
#[derive(Debug, PartialEq)]
enum Ended {
    Stopped,
    Failed(String),
}

impl From<String> for Ended {
    fn from(err: String) -> Self {
        Ended::Failed(err)
    }
}

/// Removes what a copy that didn't finish wrote: each file and its
/// temporary name, by their own paths, then the folder it made, once
/// empty.
fn clean_up(folder: &Path, files: &[SignalCopyFile]) {
    for file in files {
        for name in [file.name.clone(), format!("{}.download", file.name)] {
            let path = folder.join(&name);
            if path.is_file() {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    let _ = std::fs::remove_file(folder.join(SIGNAL_IGV_SESSION));
    let _ = std::fs::remove_dir(folder);
}

/// Copies each file into `folder` in pieces of 4 MiB, under a temporary
/// name until it is whole, checking that it stays the size and date it
/// had; Stop is looked at between pieces.
async fn copy_files(
    daemon: &Rc<crate::daemon::Daemon>,
    files: &[SignalCopyFile],
    folder: &Path,
    notices: crate::notices::Notices,
    id: u64,
    device: &str,
) -> Result<(), Ended> {
    let mut done_before = 0u64;
    for (at, file) in files.iter().enumerate() {
        notices.update_copy(id, |t| {
            t.file = file.name.clone();
            t.files_done = at;
        });
        let target = folder.join(&file.name);
        let partial = folder.join(format!("{}.download", file.name));
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&partial)
            .map_err(|err| format!("Could not write {}: {err}.", file.name))?;
        let piece = |offset: u64| {
            daemon.call::<FileBytes>(Call::ReadBytes {
                path: file.path.clone(),
                offset,
                limit: Some(MAX_READ_BYTES),
            })
        };
        let mut asked = VecDeque::new();
        let mut next = 0u64;
        let mut written = 0u64;
        let mut stamp: Option<(u64, i64)> = None;
        loop {
            while asked.len() < IN_FLIGHT && (next < file.bytes || next == 0 && asked.is_empty()) {
                asked.push_back((next, piece(next)));
                next += MAX_READ_BYTES;
            }
            let Some((offset, answer)) = asked.pop_front() else {
                break;
            };
            let part = answer
                .await
                .map_err(|err| format!("Reading {} stopped: {err:#}.", file.name))?;
            let now = (part.size, part.mtime_ms);
            if stamp.is_some_and(|was| was != now) || part.size != file.bytes {
                return Err(Ended::Failed(format!(
                    "{} changed on {device} while it was copied. Copy again.",
                    file.name
                )));
            }
            stamp = Some(now);
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(part.data.trim())
                .map_err(|err| format!("{} came garbled: {err}.", file.name))?;
            if part.offset != offset || offset != written {
                return Err(Ended::Failed(format!(
                    "{} came out of order. Copy again.",
                    file.name
                )));
            }
            out.write_all(&bytes)
                .map_err(|err| format!("Could not write {}: {err}.", file.name))?;
            written += bytes.len() as u64;
            notices.update_copy(id, |t| t.done = done_before + written);
            crate::checks::hold_copy().await;
            if notices.copy(id).is_none_or(|t| t.stopping) {
                return Err(Ended::Stopped);
            }
            if bytes.is_empty() || written >= part.size {
                break;
            }
            if asked.is_empty() && next >= part.size {
                break;
            }
        }
        // Answers asked ahead and not needed are dropped.
        drop(asked);
        if written != file.bytes {
            return Err(Ended::Failed(format!(
                "{} came short: {} of {}.",
                file.name,
                decimal_size(written),
                decimal_size(file.bytes)
            )));
        }
        out.sync_all()
            .map_err(|err| format!("Could not write {}: {err}.", file.name))?;
        drop(out);
        std::fs::rename(&partial, &target)
            .map_err(|err| format!("Could not name {}: {err}.", file.name))?;
        done_before += written;
    }
    notices.update_copy(id, |t| {
        t.files_done = files.len();
        t.file = SIGNAL_IGV_SESSION.into();
    });
    Ok(())
}

// ---- Drawing -----------------------------------------------------------

/// The review over the Signal (over its own window when it is in one):
/// what is copied with each size, the folder with Choose…, the room
/// left, Cancel and Copy the Tracks. Escape or a click outside is Cancel.
pub fn review_card(wb: &Workbench, tab: &SignalTab) -> View {
    let (wb, tab) = (wb.clone(), tab.clone());
    let review = tab.inner().copy_review;
    // When reading what to copy began, for its time from 3 seconds (Q1294).
    let reading_since = look::motion::since_when(move || {
        review.with(|r| r.as_ref().is_some_and(|r| r.listing.is_none()))
    });
    // Over the whole Signal; only the card and its dimmed back take the
    // pointer, and nothing does while there is no review.
    view()
        .absolute()
        .inset_0()
        .pointer_events(nsh_core::PointerEvents::BoxNone)
        .child(dynamic(move || {
            let r = review.get()?;
            let p = palette();
            let (cancel, escape, outside, choose, go) = (
                tab.clone(),
                tab.clone(),
                tab.clone(),
                (tab.clone(), wb.clone()),
                (tab.clone(), wb.clone()),
            );
            look::on_escape(move || escape.copy_cancel());
            let device = device_said(&wb.host);
            let left_out = tab
                .description()
                .map(|d| d.left_out.clone())
                .unwrap_or_default();
            let mut card = view()
                .w(px(look::CARD_FORM_WIDTH))
                .max_w(relative(0.95))
                .max_h(relative(0.92))
                .p(px(look::CARD_PAD))
                .gap(px(look::GAP_12))
                .on_float()
                .rises_in()
                .test_id("signal-copy-card")
                .on_press(|| {})
                .child(
                    text("Copy the tracks to This Mac?")
                        .text_size(move || px(look::title()))
                        .line_height(look::title_line())
                        .font_weight(FontWeight::SEMIBOLD),
                );
            let mut ready = false;
            match &r.listing {
                None => {
                    card = card.child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(look::GAP_6))
                            .child(look::motion::spinner(look::icon_small))
                            .child(text("Reading what to copy…").text_color(p.muted))
                            .child(
                                look::motion::wait_time_since(move || reading_since.get(), |t| t)
                                    .text_color(p.muted),
                            ),
                    );
                }
                Some(Err(err)) => {
                    card = card.child(text(err.clone()).text_color(p.err).select_text());
                }
                Some(Ok(copy)) => {
                    ready = true;
                    let needed: u64 = copy.files.iter().map(|f| f.bytes).sum();
                    card = card
                        .child(text(review_line(&copy.name, &device)))
                        .child(file_list(copy, &left_out, r.window.as_ref()));
                    if copy.higher.is_none() {
                        card = card.child(
                            text("The changed regions come once Find changed regions has run.")
                                .text_size(move || px(look::small()))
                                .text_color(p.muted),
                        );
                    }
                    let into = r.parent.join(folder_name(&copy.name));
                    card = card.child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(look::GAP_8))
                            .child(
                                view()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .gap(px(look::GAP_2))
                                    .child(text("Into a new folder"))
                                    .child(
                                        text(home_said(&into))
                                            .text_size(move || px(look::small()))
                                            .text_color(p.muted)
                                            .number_of_lines(1)
                                            .select_text()
                                            .test_id("signal-copy-folder"),
                                    ),
                            )
                            .child(
                                crate::window::button("Choose…", false)
                                    .test_id("signal-copy-choose")
                                    .on_press(move || choose.0.copy_choose(&choose.1)),
                            ),
                    );
                    let mut room = format!("{} in all", decimal_size(needed));
                    if let Some(free) = r.free {
                        room.push_str(&format!(" · {} free on this Mac", decimal_size(free)));
                    }
                    card = card.child(
                        text(room)
                            .text_size(move || px(look::small()))
                            .text_color(p.muted)
                            .tabular_nums()
                            .test_id("signal-copy-room"),
                    );
                    if let Some(problem) = room_problem(needed, r.free) {
                        ready = false;
                        card = card.child(text(problem).text_color(p.err));
                    }
                    if tab.inner().copying.get() {
                        ready = false;
                        card = card.child(
                        text("A copy of these tracks is under way. Stop it first, or wait for it.")
                            .text_color(p.muted),
                    );
                    }
                }
            }
            let go_button = crate::window::button("Copy the Tracks", true)
                .test_id("signal-copy-go")
                .on_press(move || go.0.copy_start(&go.1));
            card = card.child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(look::GAP_8))
                    .child(
                        crate::window::button("Cancel", false)
                            .test_id("signal-copy-cancel")
                            .on_press(move || cancel.copy_cancel()),
                    )
                    .child(if ready {
                        go_button
                    } else {
                        go_button.opacity(0.5).disabled(true)
                    }),
            );
            Some(
                view()
                    .absolute()
                    .inset_0()
                    .items_center()
                    .justify_center()
                    .bg(p.scrim)
                    .z_index(30)
                    .on_press(move || outside.copy_cancel())
                    .child(card),
            )
        }))
}

/// The files, each with its size: the tracks, the regions, the session.
fn file_list(copy: &SignalCopy, left_out: &[String], window: Option<&Window>) -> View {
    let p = palette();
    let row = |what: String, name: String, size: Option<u64>, id: String| {
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_12))
            .min_h(move || px(look::dense_row()))
            .test_id(&id)
            .child(
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(text(what).number_of_lines(1))
                    .child(
                        text(name)
                            .text_size(move || px(look::small()))
                            .text_color(p.muted)
                            .number_of_lines(1),
                    ),
            )
            .child(
                text(size.map(decimal_size).unwrap_or_default())
                    .text_color(p.muted)
                    .tabular_nums()
                    .flex_none(),
            )
    };
    let heading = |words: &str| {
        text(words.to_string())
            .text_size(move || px(look::small()))
            .text_color(p.muted)
            .font_weight(FontWeight::MEDIUM)
    };
    let mut list = view().gap(px(look::GAP_4));
    let tracks: Vec<&SignalCopyFile> = copy
        .files
        .iter()
        .filter(|f| f.kind == SignalCopyKind::Track)
        .collect();
    list = list.child(heading(&format!(
        "{} {}",
        tracks.len(),
        if tracks.len() == 1 { "track" } else { "tracks" }
    )));
    for (at, file) in tracks.iter().enumerate() {
        list = list.child(row(
            file_words(file, copy, left_out),
            file.name.clone(),
            Some(file.bytes),
            format!("signal-copy-file-{at}"),
        ));
    }
    list = list
        .child(view().h(px(look::GAP_4)))
        .child(heading("Regions"));
    for (at, file) in copy
        .files
        .iter()
        .filter(|f| f.kind != SignalCopyKind::Track)
        .enumerate()
    {
        list = list.child(row(
            file_words(file, copy, left_out),
            file.name.clone(),
            Some(file.bytes),
            format!("signal-copy-region-{at}"),
        ));
    }
    let opens = window
        .map(|w| format!("IGV session, opening at {}", w.said()))
        .unwrap_or_else(|| "IGV session".into());
    list = list.child(view().h(px(look::GAP_4))).child(row(
        opens,
        format!("{SIGNAL_IGV_SESSION}, for people who use IGV"),
        None,
        "signal-copy-session".into(),
    ));
    view().flex_shrink(1.0).min_h(px(0.0)).child(
        scroll()
            .max_h(px(360.0))
            .test_id("signal-copy-list")
            .child(list),
    )
}

/// A copy's card in the stack (`surface`, the stack's card): "Copying the
/// tracks to This Mac…", the share done, Stop, the bar, and the file and
/// bytes under it.
pub fn progress_card(
    surface: View,
    notices: crate::notices::Notices,
    id: u64,
    task: impl Fn() -> CopyTask + Copy + 'static,
) -> View {
    let p = palette();
    surface
        .gap(px(look::GAP_4))
        .test_id("signal-copy-progress")
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(crate::notices::mark("signal", p.faint, "signal-copy-mark"))
                .child(
                    text("Copying the tracks to This Mac…")
                        .flex_1()
                        .min_w(px(0.0))
                        .number_of_lines(1),
                )
                .child(dynamic(move || {
                    let t = task();
                    Some(if t.stopping {
                        text("Stopping…").text_color(p.muted)
                    } else {
                        text(format!(
                            "{}%",
                            (look::bar_share(t.done, t.total).unwrap_or(0.0) * 100.0).floor()
                                as u32
                        ))
                        .text_color(p.muted)
                        .tabular_nums()
                    })
                }))
                .child(when(
                    move || !task().stopping,
                    move || {
                        crate::window::button("Stop", false)
                            .test_id("signal-copy-stop")
                            .on_press(move || stop(notices, id))
                    },
                )),
        )
        .child(look::progress_bar_of(move || {
            let t = task();
            look::bar_share(t.done, t.total)
        }))
        .child(dynamic(move || {
            let t = task();
            text(format!(
                "{} of {} · file {} of {}: {}",
                decimal_size(t.done),
                decimal_size(t.total),
                (t.files_done + 1).min(t.files),
                t.files,
                t.file
            ))
            .text_color(p.muted)
            .tabular_nums()
            .number_of_lines(1)
        }))
        .child(dynamic(move || {
            text(format!("Into {}", task().folder))
                .text_color(p.muted)
                .number_of_lines(1)
        }))
}

/// How long a check waits between looks at a copy.
pub const CHECK_EVERY: Duration = Duration::from_millis(200);

#[cfg(test)]
mod tests {
    use super::*;
    use sandhill_proto::SignalTrackInfo;

    fn file(
        kind: SignalCopyKind,
        name: &str,
        group: Option<&str>,
        sample: Option<&str>,
    ) -> SignalCopyFile {
        SignalCopyFile {
            path: format!("/srv/study/{name}"),
            name: name.into(),
            bytes: 300_000_000,
            kind,
            group: group.map(str::to_owned),
            sample: sample.map(str::to_owned),
            regions: None,
        }
    }

    fn encode() -> (SignalCopy, SignalDescription) {
        let mut files = vec![
            file(
                SignalCopyKind::Track,
                "K562.mRp.clN.bigWig",
                Some("K562"),
                None,
            ),
            file(
                SignalCopyKind::Track,
                "K562_REP1.mLb.clN.bigWig",
                Some("K562"),
                Some("K562_REP1"),
            ),
            file(
                SignalCopyKind::Track,
                "GM12878.mRp.clN.bigWig",
                Some("GM12878"),
                None,
            ),
            file(
                SignalCopyKind::Track,
                "GM12878_REP1.mLb.clN.bigWig",
                Some("GM12878"),
                Some("GM12878_REP1"),
            ),
            file(SignalCopyKind::OpenRegions, "open-regions.bed", None, None),
            file(
                SignalCopyKind::Opened,
                "changed-regions-opened.bed",
                None,
                None,
            ),
            file(
                SignalCopyKind::Closed,
                "changed-regions-closed.bed",
                None,
                None,
            ),
        ];
        files[4].regions = Some(152_344);
        files[5].regions = Some(1);
        let copy = SignalCopy {
            name: "GM12878 vs K562".into(),
            files,
            higher: Some("K562".into()),
            lower: Some("GM12878".into()),
            genome: "GRCh38.p14".into(),
            chip: false,
        };
        let track = |group: &str, sample: Option<&str>| SignalTrackInfo {
            path: String::new(),
            group: group.into(),
            sample: sample.map(str::to_owned),
            bytes: 300_000_000,
            control: None,
            scale: None,
        };
        let d = SignalDescription {
            tracks: vec![
                track("K562", None),
                track("K562", Some("K562_REP1")),
                track("GM12878", None),
                track("GM12878", Some("GM12878_REP1")),
            ],
            left_out: vec!["GM12878_REP1".into()],
            ..Default::default()
        };
        (copy, d)
    }

    #[test]
    fn the_menu_and_the_review_say_what_is_copied() {
        let (copy, d) = encode();
        assert_eq!(menu_label(&d), "Copy the Tracks to This Mac (1.2 GB)…");
        assert_eq!(
            menu_label(&SignalDescription::default()),
            "Copy the Tracks to This Mac…"
        );
        let words: Vec<String> = copy
            .files
            .iter()
            .map(|f| file_words(f, &copy, &d.left_out))
            .collect();
        assert_eq!(
            words,
            [
                "K562, its samples together",
                "K562_REP1",
                "GM12878, its samples together",
                "GM12878_REP1 (left out)",
                "Open regions, 152,344 regions",
                "Opened in K562, 1 region",
                "Closed in K562",
            ]
        );
        assert_eq!(
            review_line("GM12878 vs K562", "lab-server"),
            "GM12878 vs K562’s tracks and regions, with an IGV session, go into a new folder on this Mac. The alignments stay on lab-server."
        );
        assert_eq!(folder_name("GM12878 vs K562"), "GM12878 vs K562 tracks");
        assert_eq!(folder_name("a/b: c"), "a-b- c tracks");
        assert_eq!(folder_name(".."), "Signal tracks");
    }

    #[test]
    fn the_copy_waits_for_room() {
        assert_eq!(room_problem(1_579_000_000, None), None);
        assert_eq!(room_problem(1_579_000_000, Some(500_000_000_000)), None);
        assert_eq!(
            room_problem(1_579_000_000, Some(1_200_000_000)).as_deref(),
            Some("This Mac has 1.2 GB free there; the copy needs 1.6 GB.")
        );
    }

    #[test]
    fn igv_names_the_genome_and_the_place_its_own_way() {
        assert_eq!(igv_genome("GRCh38.p14"), Some("hg38"));
        assert_eq!(igv_genome("GRCh38"), Some("hg38"));
        assert_eq!(igv_genome("GRCm39"), Some("mm39"));
        assert_eq!(igv_genome("own genome"), None);
        let gata1 = Window {
            chromosome: "chrX".into(),
            start: 48_762_000.0,
            width: 44_000.0,
        };
        assert_eq!(igv_locus(&gata1), "chrX:48762001-48806000");
        assert_eq!(gata1.said(), "chrX:48,762,001-48,806,000");
    }

    #[test]
    fn the_session_lists_the_groups_first_in_their_colours_on_one_scale() {
        let (copy, d) = encode();
        let colours = QuickColours {
            higher: "#E41A1C".into(),
            lower: "#1F78B4".into(),
            groups: vec![
                ("GM12878".into(), "#3C5488".into()),
                ("K562".into(), "#E64B35".into()),
            ],
            ..QuickColours::default()
        };
        let levels = vec!["GM12878".to_string(), "K562".to_string()];
        let (signal, features) = session_tracks(&copy, &d, &levels, &colours);
        let names: Vec<&str> = signal.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(
            names,
            ["GM12878", "K562", "GM12878_REP1 (left out)", "K562_REP1"]
        );
        assert_eq!(signal[0].colour, 0x3C5488);
        assert_eq!(signal[3].colour, 0xE64B35);
        let names: Vec<&str> = features.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["Open regions", "Opened in K562", "Closed in K562"]);
        assert_eq!(features[1].colour, 0xE41A1C);
        assert_eq!(features[2].colour, 0x1F78B4);
        let xml = igv_session("hg38", Some("chrX:48762001-48806000"), &signal, &features);
        assert!(xml.starts_with(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n<Session genome=\"hg38\" locus=\"chrX:48762001-48806000\" nextAutoscaleGroup=\"2\" version=\"8\">"
        ));
        assert!(xml.contains("<Resource name=\"GM12878\" path=\"GM12878.mRp.clN.bigWig\"/>"));
        assert!(xml.contains(
            "<Track attributeKey=\"GM12878\" autoScale=\"true\" autoscaleGroup=\"1\" color=\"60,84,136\" fontSize=\"10\" id=\"GM12878.mRp.clN.bigWig\" name=\"GM12878\" renderer=\"BAR_CHART\" visible=\"true\" windowFunction=\"mean\"/>"
        ));
        assert!(xml.contains(
            "<Track attributeKey=\"Opened in K562\" color=\"228,26,28\" fontSize=\"10\" id=\"changed-regions-opened.bed\" name=\"Opened in K562\" visible=\"true\"/>"
        ));
        // Every path is the file's name in the session's own folder.
        assert!(!xml.contains("/srv/"));
        assert_eq!(xml.matches("<Resource ").count(), 7);
        assert_eq!(xml.matches("autoscaleGroup=\"1\"").count(), 4);
    }

    #[test]
    fn awkward_names_are_written_as_xml_text() {
        let track = SessionTrack {
            file: "A&B <1>.bigWig".into(),
            name: "\"KO\" & 'WT'".into(),
            colour: 0x000000,
        };
        let xml = igv_session("hg38", None, &[track], &[]);
        assert!(xml.contains(
            "name=\"&quot;KO&quot; &amp; &apos;WT&apos;\" path=\"A&amp;B &lt;1&gt;.bigWig\""
        ));
        assert!(!xml.contains("locus="));
    }
}
