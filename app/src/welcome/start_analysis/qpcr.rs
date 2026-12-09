//! Start an Analysis for RT-qPCR (Juanjose, 2026-12-08, Q1016 to Q1034;
//! `docs/design/western-qpcr-plan.md`, sections 1 and 10): Your plates,
//! with "Analyse on:" (built like Your images' "Find cells on:"), the
//! folder of the machine's exports on that device, then Name and place on
//! that device. The background program there finds the exports by their
//! names and first lines (`FindQpcr`); Create makes the analysis
//! (`CreateQpcr`), which reads them and links them into `data/`.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_link::LOCAL;
use sandhill_proto::{Call, QpcrFound, QpcrLayout};

use super::super::widgets::{self, Kind, wp};
use super::super::{Welcome, base_name, host_label, parent_of};
use super::{Stage, button, file_line, heading, muted, row, setup};
use crate::look;
use crate::quick::single_cell::python::download::decimal_size;

/// The kind's line under "What kind of data?" (drawing `start-groups`).
pub const KIND_LINE: &str = "Gene expression from a real-time PCR machine’s export: Sandhill checks the replicates, the blanks and the reference genes, then works out the fold changes.";
/// Your plates' explanation.
pub const PLATES_LINE: &str = "The machine’s exports (a Bio-Rad CFX’s Quantification Cq Results, an Applied Biosystems or QuantStudio results export, a LightCycler Cp table, an RDML file, or a plain table), in one folder on the device that holds them. Sandhill looks in the folder and below it, reads them with its own readers and links to them without copying. Which well holds which sample and which gene is read from the files, and you check it in the first step.";

/// Your plates, as chosen in Start an Analysis.
#[derive(Clone, Debug, PartialEq)]
pub struct PlatesStart {
    /// The device that reads the exports: where they are.
    pub host: String,
    pub folder: Option<String>,
    /// The folder is being looked through.
    pub looking: bool,
    pub found: Option<Result<QpcrFound, String>>,
    /// Answers for an earlier folder or device are dropped.
    pub generation: u64,
}

impl Default for PlatesStart {
    fn default() -> Self {
        PlatesStart {
            host: LOCAL.to_string(),
            folder: None,
            looking: false,
            found: None,
            generation: 0,
        }
    }
}

/// How a layout reads in a count: "Bio-Rad CFX".
pub fn layout_label(layout: QpcrLayout) -> &'static str {
    match layout {
        QpcrLayout::Cfx => "Bio-Rad CFX",
        QpcrLayout::AppliedBiosystems => "Applied Biosystems",
        QpcrLayout::QuantStudio2 => "QuantStudio",
        QpcrLayout::LightCycler => "LightCycler",
        QpcrLayout::Rdml => "RDML",
        QpcrLayout::Table => "plain table",
    }
}

/// "6 exports, 1.2 MB, in /Volumes/Lab/qPCR/2026-11-18 LNCaP R1881".
pub fn found_summary(found: &QpcrFound, folder: &str) -> String {
    let bytes: u64 = found.exports.iter().map(|f| f.bytes).sum();
    let n = found.exports.len();
    format!(
        "{n} {}, {}, in {folder}",
        if n == 1 { "export" } else { "exports" },
        decimal_size(bytes)
    )
}

/// The line under it: what they are, the melt peaks, and where they are
/// read.
pub fn found_detail(found: &QpcrFound, device: &str) -> String {
    let mut counts: Vec<(QpcrLayout, usize)> = Vec::new();
    for export in &found.exports {
        match counts.iter_mut().find(|(l, _)| *l == export.layout) {
            Some((_, n)) => *n += 1,
            None => counts.push((export.layout, 1)),
        }
    }
    counts.sort_by_key(|c| std::cmp::Reverse(c.1));
    let parts: Vec<String> = counts
        .iter()
        .map(|(layout, n)| match layout {
            QpcrLayout::Table if *n > 1 => format!("{n} plain tables"),
            _ => format!("{n} {}", layout_label(*layout)),
        })
        .collect();
    let melt = found.exports.iter().filter(|e| e.melt.is_some()).count();
    let melt = match melt {
        0 => String::new(),
        n if n == found.exports.len() => ", each with its melt peaks".into(),
        n => format!(", {n} with melt peaks"),
    };
    let device = if device == "This Mac" {
        "this Mac".to_string()
    } else {
        device.to_string()
    };
    format!(
        "{}{melt}. Their wells are read in the first step, on {device}.",
        crate::quick::guided::reads::pipeline::words::listed(&parts)
    )
}

impl PlatesStart {
    /// One line on what was found (bold when there is something to go on
    /// with), and the lines under it: the detail, and each file set aside.
    pub fn found_lines(&self) -> Option<(bool, String, Vec<String>)> {
        let folder = self.folder.as_deref()?;
        if self.looking {
            return Some((
                false,
                format!("Looking for a PCR machine’s exports in {folder} and below it…"),
                Vec::new(),
            ));
        }
        match self.found.as_ref()? {
            Ok(found) if found.exports.is_empty() => Some((
                false,
                format!(
                    "No exports found in {folder}. Sandhill reads a CFX’s Quantification Cq Results, an Applied Biosystems or QuantStudio results export, a LightCycler Cp table, an RDML file, or a plain table with a Cq column."
                ),
                aside_lines(found),
            )),
            Ok(found) => {
                let mut lines = vec![found_detail(found, &host_label(&self.host))];
                lines.extend(aside_lines(found));
                Some((true, found_summary(found, folder), lines))
            }
            Err(err) => Some((false, err.clone(), Vec::new())),
        }
    }

    fn ready(&self) -> bool {
        !self.looking && matches!(&self.found, Some(Ok(found)) if !found.exports.is_empty())
    }
}

fn aside_lines(found: &QpcrFound) -> Vec<String> {
    found
        .aside
        .iter()
        .map(|a| format!("{}: {}", a.file, a.reason))
        .collect()
}

/// Another device reads the exports: the folder is chosen again there.
pub fn choose_host(host: String) {
    let s = setup();
    if s.plates.with_untracked(|r| r.host == host) {
        return;
    }
    s.plates.update(|r| {
        *r = PlatesStart {
            host,
            generation: r.generation + 1,
            ..PlatesStart::default()
        }
    });
    super::clear_place();
}

/// Your plates: where the exports are, the folder and what was found.
pub fn plates_page(w: &Welcome, page: View) -> View {
    let p = wp();
    let s = setup();
    // Drawn again as devices connect or go.
    w.machines.with(|_| ());
    let hosts = w.hosts();
    let r = s.plates.get();
    let connected = w.daemon(&r.host).is_some();
    let found = r.found_lines().map(|(ok, first, lines)| {
        let first: View = if ok {
            view().child(
                text(first)
                    .font_weight(FontWeight::MEDIUM)
                    .test_id("analysis-plates-found"),
            )
        } else if r.looking {
            view().child(muted(&first).test_id("analysis-plates-found"))
        } else {
            view().child(
                text(first)
                    .text_color(p.err)
                    .test_id("analysis-plates-found"),
            )
        };
        view()
            .gap(px(look::GAP_2))
            .child(first)
            .children(lines.into_iter().map(|line| widgets::small(line, p.muted)))
    });
    let ready = r.ready() && connected;
    let folder_w = w.clone();
    page.child(heading("Your plates"))
        .child(muted(PLATES_LINE))
        .child(super::reads::device_row(
            "Analyse on:",
            "analysis-plates-on",
            &r.host,
            hosts,
            choose_host,
        ))
        .children(super::reads::connection(w, &r.host))
        .child(file_line("Exports folder", r.folder.clone()))
        .children(found)
        .child(
            row()
                .child(super::back(Stage::Kind))
                .child(button(
                    "Choose the Folder…",
                    "analysis-choose-plates",
                    Kind::Plain,
                    connected && !r.looking,
                    move || choose_folder(&folder_w),
                ))
                .child(button(
                    "Continue",
                    "analysis-plates-continue",
                    Kind::Primary,
                    ready,
                    to_place,
                )),
        )
}

/// Choose the Folder…: the Mac's own window on this Mac, Sandhill's
/// chooser on a server.
pub fn choose_folder(w: &Welcome) {
    let host = setup().plates.with_untracked(|r| r.host.clone());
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
        format!("Choose the Exports Folder on {}", host_label(&host)),
        "Choose".into(),
        None,
        Vec::new(),
        Rc::new(move |picked: Option<String>| {
            chosen.folder.set(None);
            if let Some(path) = picked
                && setup().plates.with_untracked(|r| r.host == picked_host)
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
    let host = s.plates.with_untracked(|r| r.host.clone());
    let Some(daemon) = w.daemon(&host) else {
        return;
    };
    let mut generation = 0;
    s.plates.update(|r| {
        r.generation += 1;
        generation = r.generation;
        r.folder = Some(folder.clone());
        r.looking = true;
        r.found = None;
    });
    super::clear_place();
    let found = daemon.call::<QpcrFound>(Call::FindQpcr { folder });
    w.task(async move {
        let found = found.await.map_err(|err| format!("{err:#}"));
        take_found(generation, found);
    });
}

/// What the device found, for the folder still chosen.
pub fn take_found(generation: u64, found: Result<QpcrFound, String>) {
    setup().plates.update(|r| {
        if r.generation == generation {
            r.looking = false;
            r.found = Some(found);
        }
    });
}

/// Continue: Name and place, beside the exports folder.
pub fn to_place() {
    let s = setup();
    let r = s.plates.get_untracked();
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
/// exports.
pub fn choose_parent(w: &Welcome) {
    super::choose_parent_on(w, setup().plates.with_untracked(|r| r.host.clone()));
}

/// Create: the analysis folder on the device that reads the exports, with
/// links to them in `data/`, opened there.
pub fn create(w: &Welcome) {
    let s = setup();
    let r = s.plates.get_untracked();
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
    let created = daemon.call::<String>(Call::CreateQpcr {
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

/// Name and place: today's page, on the device that reads the exports.
pub fn place_page(w: &Welcome, page: View) -> View {
    let host = setup().plates.with(|r| r.host.clone());
    let (parent_w, create_w) = (w.clone(), w.clone());
    super::name_and_place(
        w,
        page,
        "LNCaP R1881 qPCR",
        Some((host, true)),
        Stage::Plates,
        move || choose_parent(&parent_w),
        move || create(&create_w),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandhill_proto::{QpcrAside, QpcrCandidate};

    fn export(relative: &str, layout: QpcrLayout, bytes: u64, melt: bool) -> QpcrCandidate {
        QpcrCandidate {
            source: format!("/Volumes/Lab/qPCR/{relative}"),
            relative: relative.into(),
            bytes,
            layout,
            melt: melt
                .then(|| relative.replace("Quantification Cq Results", "Melt Curve Peak Results")),
            curves: None,
        }
    }

    #[test]
    fn the_found_lines_read_as_meant() {
        let found = QpcrFound {
            exports: ["KLK3", "TMPRSS2", "FKBP5", "GAPDH", "HPRT1", "TBP"]
                .iter()
                .map(|t| {
                    export(
                        &format!("{t} -  Quantification Cq Results.xlsx"),
                        QpcrLayout::Cfx,
                        200_000,
                        true,
                    )
                })
                .collect(),
            aside: vec![QpcrAside {
                file: "run.pcrd".into(),
                reason: "CFX Maestro’s own run file.".into(),
            }],
        };
        assert_eq!(
            found_summary(&found, "/Volumes/Lab/qPCR/2026-11-18"),
            "6 exports, 1.2 MB, in /Volumes/Lab/qPCR/2026-11-18"
        );
        assert_eq!(
            found_detail(&found, "This Mac"),
            "6 Bio-Rad CFX, each with its melt peaks. Their wells are read in the first step, on this Mac."
        );
        let start = PlatesStart {
            folder: Some("/Volumes/Lab/qPCR/2026-11-18".into()),
            found: Some(Ok(found)),
            ..PlatesStart::default()
        };
        let (ok, _, lines) = start.found_lines().unwrap();
        assert!(ok && start.ready());
        assert_eq!(lines[1], "run.pcrd: CFX Maestro’s own run file.");

        let empty = PlatesStart {
            folder: Some("/data/empty".into()),
            found: Some(Ok(QpcrFound::default())),
            ..PlatesStart::default()
        };
        let (ok, line, _) = empty.found_lines().unwrap();
        assert!(!ok && !empty.ready());
        assert!(line.starts_with("No exports found in /data/empty."));
    }

    #[test]
    fn an_answer_for_an_earlier_folder_is_dropped() {
        let runtime = nsh_core::element::reactive::Runtime::default();
        let _entered = runtime.enter();
        choose_host("lab-server".into());
        let generation = setup().plates.with_untracked(|r| r.generation);
        setup().plates.update(|r| {
            r.generation += 1;
            r.folder = Some("/data/second".into());
            r.looking = true;
        });
        take_found(generation, Ok(QpcrFound::default()));
        assert!(
            setup()
                .plates
                .with_untracked(|r| r.looking && r.found.is_none())
        );
    }
}
