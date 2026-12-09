//! Start an Analysis for a Western blot (Juanjose, 2026-12-08, Q1016 to
//! Q1034; `docs/design/western-qpcr-plan.md`, sections 1 to 3; phase 3):
//! Your blots, with "Analyse on:" (built like Your plates'), the folder of
//! the imager's pictures on that device, then Name and place on that
//! device. The background program there finds the pictures by their names
//! (`FindBlots`); Create makes the analysis (`CreateBlots`), which links
//! them into `data/`; the Guide's first step reads them.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_link::LOCAL;
use sandhill_proto::{BlotFound, Call};

use super::super::widgets::{self, Kind, wp};
use super::super::{Welcome, base_name, host_label, parent_of};
use super::{Stage, button, file_line, heading, muted, row, setup};
use crate::look;
use crate::quick::single_cell::python::download::decimal_size;

/// The kind's line under "What kind of data?" (drawing `start-groups`).
pub const KIND_LINE: &str = "Protein bands from a gel imager’s own pictures: Sandhill finds the lanes and bands, evens out the loading and compares the groups.";
/// Your blots' explanation.
pub const BLOTS_LINE: &str = "The imager’s own pictures (the TIFFs it exports for analysis: Bio-Rad, iBright, Amersham, Azure, LI-COR or a film scan), in one folder on the device that holds them. Sandhill looks in the folder and below it and links to them without copying. A picture saved for a figure is set aside when the imager’s own is there; you say what each picture shows in the first step.";

/// Your blots, as chosen in Start an Analysis.
#[derive(Clone, Debug, PartialEq)]
pub struct BlotsStart {
    /// The device that reads the pictures: where they are.
    pub host: String,
    pub folder: Option<String>,
    /// The folder is being looked through.
    pub looking: bool,
    pub found: Option<Result<BlotFound, String>>,
    /// Answers for an earlier folder or device are dropped.
    pub generation: u64,
}

impl Default for BlotsStart {
    fn default() -> Self {
        BlotsStart {
            host: LOCAL.to_string(),
            folder: None,
            looking: false,
            found: None,
            generation: 0,
        }
    }
}

/// "4 pictures, 12.4 MB, in /Volumes/Lab/Blots/2026-11-20 LNCaP R1881".
pub fn found_summary(found: &BlotFound, folder: &str) -> String {
    let bytes: u64 = found.pictures.iter().map(|f| f.bytes).sum();
    let n = found.pictures.len();
    format!(
        "{n} {}, {}, in {folder}",
        if n == 1 { "picture" } else { "pictures" },
        decimal_size(bytes)
    )
}

/// The line under it: where they are read.
pub fn found_detail(device: &str) -> String {
    let device = if device == "This Mac" {
        "this Mac".to_string()
    } else {
        device.to_string()
    };
    format!(
        "Each is read in the first step, on {device}, with sandhill-imaging, Sandhill’s picture readers."
    )
}

impl BlotsStart {
    /// One line on what was found (bold when there is something to go on
    /// with), and the lines under it: the detail, and each file set aside.
    pub fn found_lines(&self) -> Option<(bool, String, Vec<String>)> {
        let folder = self.folder.as_deref()?;
        if self.looking {
            return Some((
                false,
                format!("Looking for blot pictures in {folder} and below it…"),
                Vec::new(),
            ));
        }
        match self.found.as_ref()? {
            Ok(found) if found.pictures.is_empty() => Some((
                false,
                format!(
                    "No blot pictures found in {folder}. Sandhill reads TIFFs (an imager’s export for analysis, LI-COR’s, a Typhoon’s .gel), and pictures saved for a figure only when nothing else is there."
                ),
                aside_lines(found),
            )),
            Ok(found) => {
                let mut lines = vec![found_detail(&host_label(&self.host))];
                lines.extend(aside_lines(found));
                Some((true, found_summary(found, folder), lines))
            }
            Err(err) => Some((false, err.clone(), Vec::new())),
        }
    }

    fn ready(&self) -> bool {
        !self.looking && matches!(&self.found, Some(Ok(found)) if !found.pictures.is_empty())
    }
}

fn aside_lines(found: &BlotFound) -> Vec<String> {
    found
        .aside
        .iter()
        .map(|a| format!("{}: {}", a.file, a.reason))
        .collect()
}

/// Another device reads the pictures: the folder is chosen again there.
pub fn choose_host(host: String) {
    let s = setup();
    if s.blots.with_untracked(|r| r.host == host) {
        return;
    }
    s.blots.update(|r| {
        *r = BlotsStart {
            host,
            generation: r.generation + 1,
            ..BlotsStart::default()
        }
    });
    super::clear_place();
}

/// Your blots: where the pictures are, the folder and what was found.
pub fn blots_page(w: &Welcome, page: View) -> View {
    let p = wp();
    let s = setup();
    // Drawn again as devices connect or go.
    w.machines.with(|_| ());
    let hosts = w.hosts();
    let r = s.blots.get();
    let connected = w.daemon(&r.host).is_some();
    let found = r.found_lines().map(|(ok, first, lines)| {
        let first: View = if ok {
            view().child(
                text(first)
                    .font_weight(FontWeight::MEDIUM)
                    .test_id("analysis-blots-found"),
            )
        } else if r.looking {
            view().child(muted(&first).test_id("analysis-blots-found"))
        } else {
            view().child(
                text(first)
                    .text_color(p.err)
                    .test_id("analysis-blots-found"),
            )
        };
        view()
            .gap(px(look::GAP_2))
            .child(first)
            .children(lines.into_iter().map(|line| widgets::small(line, p.muted)))
    });
    let ready = r.ready() && connected;
    let folder_w = w.clone();
    page.child(heading("Your blots"))
        .child(muted(BLOTS_LINE))
        .child(super::reads::device_row(
            "Analyse on:",
            "analysis-blots-on",
            &r.host,
            hosts,
            choose_host,
        ))
        .children(super::reads::connection(w, &r.host))
        .child(file_line("Pictures folder", r.folder.clone()))
        .children(found)
        .child(
            row()
                .child(super::back(Stage::Kind))
                .child(button(
                    "Choose the Folder…",
                    "analysis-choose-blots",
                    Kind::Plain,
                    connected && !r.looking,
                    move || choose_folder(&folder_w),
                ))
                .child(button(
                    "Continue",
                    "analysis-blots-continue",
                    Kind::Primary,
                    ready,
                    to_place,
                )),
        )
}

/// Choose the Folder…: the Mac's own window on this Mac, Sandhill's
/// chooser on a server.
pub fn choose_folder(w: &Welcome) {
    let host = setup().blots.with_untracked(|r| r.host.clone());
    if host == LOCAL {
        let picked = crate::checks::pick_paths(
            nsh_core::file_dialog::OpenDialog::folders().button_label("Choose"),
        );
        let w2 = w.clone();
        w.task(async move {
            if let Ok(Some(paths)) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                take_folder(&w2, path.to_string_lossy().into_owned());
            }
        });
        return;
    }
    let Some(daemon) = w.daemon(&host) else {
        return;
    };
    let chosen = w.clone();
    let picked_host = host.clone();
    let dialog = super::super::folder_dialog::FolderDialog::new(
        daemon,
        format!("Choose the Pictures Folder on {}", host_label(&host)),
        "Choose".into(),
        None,
        Vec::new(),
        Rc::new(move |picked: Option<String>| {
            chosen.folder.set(None);
            if let Some(path) = picked
                && setup().blots.with_untracked(|r| r.host == picked_host)
                && chosen.daemon(&picked_host).is_some()
            {
                take_folder(&chosen, path);
            }
        }),
    );
    w.folder.set(Some(dialog));
}

/// Looks through the folder and below it.
pub fn take_folder(w: &Welcome, folder: String) {
    let s = setup();
    let host = s.blots.with_untracked(|r| r.host.clone());
    let Some(daemon) = w.daemon(&host) else {
        return;
    };
    let mut generation = 0;
    s.blots.update(|r| {
        r.generation += 1;
        generation = r.generation;
        r.folder = Some(folder.clone());
        r.looking = true;
        r.found = None;
    });
    super::clear_place();
    let found = daemon.call::<BlotFound>(Call::FindBlots { folder });
    w.task(async move {
        let found = found.await.map_err(|err| format!("{err:#}"));
        take_found(generation, found);
    });
}

/// What the device found, for the folder still chosen.
pub fn take_found(generation: u64, found: Result<BlotFound, String>) {
    setup().blots.update(|r| {
        if r.generation == generation {
            r.looking = false;
            r.found = Some(found);
        }
    });
}

/// Continue: Name and place, beside the pictures folder.
pub fn to_place() {
    let s = setup();
    let r = s.blots.get_untracked();
    if !r.ready() {
        return;
    }
    let base = r.folder.clone().unwrap_or_default();
    let stem = base_name(&base).to_string();
    batch(|| {
        if s.name.get_untracked().trim().is_empty() {
            s.name.set(format!("{stem} analysis"));
        }
        if s.parent.get_untracked().is_none() && !base.is_empty() {
            s.parent.set(Some(parent_of(&base)));
        }
        s.stage.set(Stage::Place);
        s.problem.set(None);
    });
}

/// Change…: the folder the analysis goes in, on the device that reads the
/// pictures.
pub fn choose_parent(w: &Welcome) {
    super::choose_parent_on(w, setup().blots.with_untracked(|r| r.host.clone()));
}

/// Create: the analysis folder on the device that reads the pictures,
/// with links to them in `data/`, opened there.
pub fn create(w: &Welcome) {
    let s = setup();
    let r = s.blots.get_untracked();
    let Some(daemon) = w.daemon(&r.host) else {
        s.problem.set(Some(format!(
            "{} isn't connected. Connect, then try again.",
            host_label(&r.host)
        )));
        return;
    };
    let (Some(folder), Some(parent)) = (r.folder.clone(), s.parent.get_untracked()) else {
        return;
    };
    let name = s.name.get_untracked().trim().to_string();
    if name.is_empty() {
        s.problem.set(Some(
            "Give the analysis a name: it is the folder's too.".into(),
        ));
        return;
    }
    if s.creating.get_untracked() {
        return;
    }
    s.creating.set(true);
    s.problem.set(None);
    let host = r.host.clone();
    let created = daemon.call::<String>(Call::CreateBlots {
        parent,
        name,
        folder,
    });
    let w2 = w.clone();
    w.task(async move {
        let created = created.await;
        setup().creating.set(false);
        match created {
            Ok(project) => {
                setup().clear();
                w2.open_projects_at(host, vec![project]);
            }
            Err(err) => setup().problem.set(Some(format!("{err:#}"))),
        }
    });
}

/// Name and place: today's page, on the device that reads the pictures.
pub fn place_page(w: &Welcome, page: View) -> View {
    let host = setup().blots.with(|r| r.host.clone());
    let (parent_w, create_w) = (w.clone(), w.clone());
    super::name_and_place(
        w,
        page,
        "LNCaP R1881 blots",
        Some((host, true)),
        Stage::Blots,
        move || choose_parent(&parent_w),
        move || create(&create_w),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandhill_proto::{BlotAside, BlotCandidate};

    #[test]
    fn the_found_lines_read_as_meant() {
        let found = BlotFound {
            pictures: ["PSA", "AR", "GAPDH", "StainFree"]
                .iter()
                .map(|p| BlotCandidate {
                    source: format!("/Volumes/Lab/Blots/blot1_{p}.tif"),
                    relative: format!("blot1_{p}.tif"),
                    bytes: 3_100_000,
                })
                .collect(),
            aside: vec![BlotAside {
                file: "blot1.scn".into(),
                reason: "Image Lab’s own file.".into(),
                display_copy: false,
            }],
        };
        assert_eq!(
            found_summary(&found, "/Volumes/Lab/Blots/2026-11-20"),
            "4 pictures, 12.4 MB, in /Volumes/Lab/Blots/2026-11-20"
        );
        let start = BlotsStart {
            folder: Some("/Volumes/Lab/Blots/2026-11-20".into()),
            found: Some(Ok(found)),
            ..BlotsStart::default()
        };
        let (ok, _, lines) = start.found_lines().unwrap();
        assert!(ok && start.ready());
        assert_eq!(
            lines[0],
            "Each is read in the first step, on this Mac, with sandhill-imaging, Sandhill’s picture readers."
        );
        assert_eq!(lines[1], "blot1.scn: Image Lab’s own file.");

        let empty = BlotsStart {
            folder: Some("/data/empty".into()),
            found: Some(Ok(BlotFound::default())),
            ..BlotsStart::default()
        };
        let (ok, line, _) = empty.found_lines().unwrap();
        assert!(!ok && !empty.ready());
        assert!(line.starts_with("No blot pictures found in /data/empty."));
    }

    #[test]
    fn an_answer_for_an_earlier_folder_is_dropped() {
        let runtime = nsh_core::element::reactive::Runtime::default();
        let _entered = runtime.enter();
        choose_host("another-device".into());
        let generation = setup().blots.with_untracked(|r| r.generation);
        setup().blots.update(|r| {
            r.generation += 1;
            r.folder = Some("/data/second".into());
            r.looking = true;
        });
        take_found(generation, Ok(BlotFound::default()));
        assert!(
            setup()
                .blots
                .with_untracked(|r| r.looking && r.found.is_none())
        );
    }
}
