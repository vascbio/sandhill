//! Start an Analysis for immunofluorescence images (Juanjose, 2026-12-01,
//! questions 476 and 480; `docs/design/immunostaining-plan.md`, section 2;
//! drawn as `s-kind` to `s-place` in
//! `docs/design/ui/immunofluorescence/screens-page.html`): Your images with
//! "Find cells on:" (built like FASTQ's "Count on:"), the images folder on
//! that device and an optional sample sheet, then Name and place on the
//! device that holds the images. The background program there finds the
//! files by their names only (`find_images`): nothing is installed or read
//! yet. Create makes the analysis (`create_imaging`).

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_link::LOCAL;
use sandhill_proto::{Call, ImageCandidate};

use super::super::widgets::{self, Kind, wp};
use super::super::{Welcome, base_name, host_label, parent_of};
use super::{Stage, button, file_line, heading, muted, row, setup};
use crate::look;
use crate::quick::single_cell::python::download::decimal_size;

/// The kind's line under "What kind of data?".
pub const KIND_LINE: &str = "Stained cells or tissue from a confocal or widefield microscope: Sandhill reads the microscope’s own files and checks every picture before anything is measured.";
/// Your images' explanation.
pub const IMAGES_LINE: &str = "The microscope’s own files (Zeiss .czi, Leica .lif, Nikon .nd2, Olympus .oir, OME-TIFF or TIFF), in one folder on the device that holds them, where the images are read and the cells found. Sandhill looks in the folder and below it, and links to the files without copying them. Which picture belongs to which sample is guessed from the names, or read from a sample sheet, and you confirm it in the first step.";

/// Your images, as chosen in Start an Analysis.
#[derive(Clone, Debug, PartialEq)]
pub struct ImagesStart {
    /// The device that reads the images and finds the cells: where they are.
    pub host: String,
    pub folder: Option<String>,
    /// The folder is being looked through.
    pub looking: bool,
    pub found: Option<Result<Vec<ImageCandidate>, String>>,
    /// The sample sheet's path on that device.
    pub sheet: Option<String>,
    /// Answers for an earlier folder or device are dropped.
    pub generation: u64,
}

impl Default for ImagesStart {
    fn default() -> Self {
        ImagesStart {
            host: LOCAL.to_string(),
            folder: None,
            looking: false,
            found: None,
            sheet: None,
            generation: 0,
        }
    }
}

/// How a format reads in a count: "Zeiss .czi", "JPEG".
pub fn format_label(format: &str, n: usize) -> String {
    let many = n != 1;
    match format {
        "czi" => "Zeiss .czi".into(),
        "lif" => "Leica .lif".into(),
        "nd2" => "Nikon .nd2".into(),
        "oir" => "Olympus .oir".into(),
        "ims" => "Imaris .ims".into(),
        "vsi" => "Olympus .vsi".into(),
        "ome-tiff" => "OME-TIFF".into(),
        "tiff" if many => "TIFFs".into(),
        "tiff" => "TIFF".into(),
        "jpeg" if many => "JPEGs".into(),
        "jpeg" => "JPEG".into(),
        "png" if many => "PNGs".into(),
        "png" => "PNG".into(),
        other => other.to_string(),
    }
}

/// "78 Zeiss .czi and 1 JPEG", most first.
pub fn formats_line(found: &[ImageCandidate]) -> String {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for image in found {
        match counts.iter_mut().find(|(f, _)| *f == image.format) {
            Some((_, n)) => *n += 1,
            None => counts.push((image.format.clone(), 1)),
        }
    }
    counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let parts: Vec<String> = counts
        .iter()
        .map(|(format, n)| format!("{n} {}", format_label(format, *n)))
        .collect();
    crate::quick::guided::reads::pipeline::words::listed(&parts)
}

/// "79 microscope files, 7.1 GB, in /Volumes/Imaging/tumour-vessels".
pub fn found_summary(found: &[ImageCandidate], folder: &str) -> String {
    let bytes: u64 = found.iter().map(|f| f.bytes).sum();
    let n = found.len();
    format!(
        "{n} microscope {}, {}, in {folder}",
        if n == 1 { "file" } else { "files" },
        decimal_size(bytes)
    )
}

/// The line under it: what they are, and where they are read.
pub fn found_detail(found: &[ImageCandidate], device: &str) -> String {
    let device = if device == "This Mac" {
        "this Mac".to_string()
    } else {
        device.to_string()
    };
    format!(
        "{}, by their names. Their channels and settings are read in the first step, on {device}.",
        formats_line(found)
    )
}

impl ImagesStart {
    /// One line on what was found (bold when there is something to go on
    /// with), and the line under it.
    pub fn found_lines(&self) -> Option<(bool, String, Option<String>)> {
        let folder = self.folder.as_deref()?;
        if self.looking {
            return Some((
                false,
                format!("Looking for microscope files in {folder} and below it…"),
                None,
            ));
        }
        match self.found.as_ref()? {
            Ok(found) if found.is_empty() => Some((
                false,
                format!(
                    "No microscope files found in {folder}. Sandhill looks for .czi, .lif, .nd2, .oir, OME-TIFF and TIFF files in it and below it."
                ),
                None,
            )),
            Ok(found) => Some((
                true,
                found_summary(found, folder),
                Some(found_detail(found, &host_label(&self.host))),
            )),
            Err(err) => Some((false, err.clone(), None)),
        }
    }

    fn ready(&self) -> bool {
        !self.looking && matches!(&self.found, Some(Ok(found)) if !found.is_empty())
    }
}

/// Immunofluorescence images picked: Your images.
pub fn choose() {
    let s = setup();
    batch(|| {
        s.from_fastq.set(false);
        s.problem.set(None);
        s.stage.set(Stage::Images);
    });
}

/// Another device reads the images: the folder and sheet are chosen again
/// there.
pub fn choose_host(host: String) {
    let s = setup();
    if s.images.with_untracked(|r| r.host == host) {
        return;
    }
    s.images.update(|r| {
        *r = ImagesStart {
            host,
            generation: r.generation + 1,
            ..ImagesStart::default()
        }
    });
    batch(|| {
        s.parent.set(None);
        s.name.set(String::new());
        s.problem.set(None);
    });
}

/// Your images: where the images are, the folder, the sheet and what was
/// found by the files' names.
pub fn images_page(w: &Welcome, page: View) -> View {
    let p = wp();
    let s = setup();
    // Drawn again as devices connect or go.
    w.machines.with(|_| ());
    let hosts = w.hosts();
    let r = s.images.get();
    let connected = w.daemon(&r.host).is_some();
    let found = r.found_lines().map(|(ok, first, detail)| {
        let first: View = if ok {
            view().child(
                text(first)
                    .font_weight(FontWeight::MEDIUM)
                    .test_id("analysis-images-found"),
            )
        } else if r.looking {
            view().child(muted(&first).test_id("analysis-images-found"))
        } else {
            view().child(
                text(first)
                    .text_color(p.err)
                    .test_id("analysis-images-found"),
            )
        };
        view()
            .gap(px(look::GAP_2))
            .child(first)
            .children(detail.map(|d| widgets::small(d, p.muted)))
    });
    let ready = r.ready() && connected;
    let (folder_w, sheet_w) = (w.clone(), w.clone());
    let has_sheet = r.sheet.is_some();
    page.child(heading("Your images"))
        .child(muted(IMAGES_LINE))
        .child(super::reads::device_row(
            "Find cells on:",
            "analysis-images-on",
            &r.host,
            hosts,
            choose_host,
        ))
        .children(super::reads::connection(w, &r.host))
        .child(file_line("Images folder", r.folder.clone()))
        .child(file_line("Sample sheet", r.sheet.clone()))
        .children(found)
        .child(
            row()
                .child(super::back(Stage::Kind))
                .child(button(
                    "Choose the Folder…",
                    "analysis-choose-images",
                    Kind::Plain,
                    connected && !r.looking,
                    move || choose_folder(&folder_w),
                ))
                .child(button(
                    if has_sheet {
                        "Remove the Sample Sheet"
                    } else {
                        "Choose a Sample Sheet…"
                    },
                    "analysis-choose-images-sheet",
                    Kind::Plain,
                    connected || has_sheet,
                    move || {
                        if setup().images.with_untracked(|r| r.sheet.is_some()) {
                            setup().images.update(|r| r.sheet = None);
                            setup().problem.set(None);
                        } else {
                            choose_sheet(&sheet_w);
                        }
                    },
                ))
                .child(button(
                    "Continue",
                    "analysis-images-continue",
                    Kind::Primary,
                    ready,
                    to_place,
                )),
        )
}

/// Choose the Folder…: the Mac's own window on this Mac, Sandhill's
/// chooser on a server.
pub fn choose_folder(w: &Welcome) {
    let host = setup().images.with_untracked(|r| r.host.clone());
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
        format!("Choose the Images Folder on {}", host_label(&host)),
        "Choose".into(),
        None,
        Vec::new(),
        Rc::new(move |picked: Option<String>| {
            chosen.folder.set(None);
            if let Some(path) = picked
                && setup().images.with_untracked(|r| r.host == picked_host)
                && chosen.daemon(&picked_host).is_some()
            {
                take_folder(&chosen, path);
            }
        }),
    );
    w.folder.set(Some(dialog));
}

/// Looks through the folder and below it, by the files' names only.
pub fn take_folder(w: &Welcome, folder: String) {
    let s = setup();
    let host = s.images.with_untracked(|r| r.host.clone());
    let Some(daemon) = w.daemon(&host) else {
        return;
    };
    let mut generation = 0;
    s.images.update(|r| {
        r.generation += 1;
        generation = r.generation;
        r.folder = Some(folder.clone());
        r.looking = true;
        r.found = None;
    });
    batch(|| {
        s.parent.set(None);
        s.name.set(String::new());
        s.problem.set(None);
    });
    let found = daemon.call::<Vec<ImageCandidate>>(Call::FindImages { folder });
    w.task(async move {
        let found = found.await.map_err(|err| format!("{err:#}"));
        setup().images.update(|r| {
            if r.generation == generation {
                r.looking = false;
                r.found = Some(found);
            }
        });
    });
}

/// Choose a Sample Sheet…: a table on the device that holds the images.
pub fn choose_sheet(w: &Welcome) {
    let host = setup().images.with_untracked(|r| r.host.clone());
    if host == LOCAL {
        let picked = crate::checks::pick_paths(
            nsh_core::file_dialog::OpenDialog::files().button_label("Choose"),
        );
        let w2 = w.clone();
        w.task(async move {
            if let Ok(Some(paths)) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                take_sheet(&w2, path.to_string_lossy().into_owned());
            }
        });
        return;
    }
    let Some(daemon) = w.daemon(&host) else {
        return;
    };
    let chosen = w.clone();
    let start = setup().images.with_untracked(|r| r.folder.clone());
    let dialog = super::super::folder_dialog::FolderDialog::new(
        daemon,
        format!("Choose a Sample Sheet on {}", host_label(&host)),
        "Choose".into(),
        start,
        Vec::new(),
        Rc::new(move |picked: Option<String>| {
            chosen.folder.set(None);
            if let Some(path) = picked {
                take_sheet(&chosen, path);
            }
        }),
    )
    .files(super::is_table, false);
    w.folder.set(Some(dialog));
}

/// The sheet, kept for Your samples (it is read there, where it is).
pub fn take_sheet(_w: &Welcome, path: String) {
    let s = setup();
    if !super::is_table(&path) {
        s.problem.set(Some(
            "Choose a table: CSV, TSV, text or Excel, gzipped or not.".into(),
        ));
        return;
    }
    s.images.update(|r| r.sheet = Some(path));
    s.problem.set(None);
}

/// Continue: Name and place, beside the images folder.
pub fn to_place() {
    let s = setup();
    let r = s.images.get_untracked();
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
/// images.
pub fn choose_parent(w: &Welcome) {
    let s = setup();
    let host = s.images.with_untracked(|r| r.host.clone());
    if host == LOCAL {
        let picked = crate::checks::pick_paths(
            nsh_core::file_dialog::OpenDialog::folders().button_label("Put It Here"),
        );
        w.task(async move {
            if let Ok(Some(paths)) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                setup()
                    .parent
                    .set(Some(path.to_string_lossy().into_owned()));
            }
        });
        return;
    }
    let Some(daemon) = w.daemon(&host) else {
        return;
    };
    let chosen = w.clone();
    let dialog = super::super::folder_dialog::FolderDialog::new(
        daemon,
        format!("Put It Here on {}", host_label(&host)),
        "Choose".into(),
        s.parent.get_untracked(),
        Vec::new(),
        Rc::new(move |picked: Option<String>| {
            chosen.folder.set(None);
            if let Some(path) = picked {
                setup().parent.set(Some(path));
            }
        }),
    );
    w.folder.set(Some(dialog));
}

/// Create: the analysis folder on the device that reads the images, with
/// links to them in `data/`, opened there.
pub fn create(w: &Welcome) {
    let s = setup();
    let r = s.images.get_untracked();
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
    let created = daemon.call::<String>(Call::CreateImaging {
        parent,
        name,
        folder,
        sheet: r.sheet.clone(),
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

/// Name and place: today's page, on the device that reads the images.
pub fn place_page(w: &Welcome, page: View) -> View {
    let s = setup();
    let creating = s.creating.get();
    let has_parent = s.parent.with(Option::is_some);
    let host = s.images.with(|r| r.host.clone());
    let connected = w.daemon(&host).is_some();
    let (parent_w, create_w) = (w.clone(), w.clone());
    page.child(heading("Name and place"))
        .child(muted(
            "Sandhill makes a folder for the analysis, with links to your files in data/ (your files stay where they are and aren't copied), the results in results/ and the report.",
        ))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(text("Name").w(px(110.0)).flex_shrink_0())
                .child(
                    widgets::field(s.name, "tumour-vessels")
                        .flex_1()
                        .test_id("analysis-name"),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(file_line("Goes in", s.parent.get()).flex_1())
                .child(button(
                    "Change…",
                    "analysis-change-parent",
                    Kind::Plain,
                    connected,
                    move || choose_parent(&parent_w),
                )),
        )
        .child(text(format!("Device: {}", host_label(&host))))
        .child(
            row().child(super::back(Stage::Images)).child(button(
                if creating { "Creating…" } else { "Create" },
                "analysis-create",
                Kind::Primary,
                !creating && has_parent && connected,
                move || create(&create_w),
            )),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(relative: &str, format: &str, bytes: u64) -> ImageCandidate {
        ImageCandidate {
            source: format!("/Volumes/Imaging/tumour-vessels/{relative}"),
            relative: relative.into(),
            format: format.into(),
            bytes,
        }
    }

    #[test]
    fn the_found_lines_read_as_drawn() {
        let mut found: Vec<ImageCandidate> = (0..78)
            .map(|i| image(&format!("P01_T_field{i:02}.czi"), "czi", 90_000_000))
            .collect();
        found.push(image("P03_T_merged.jpg", "jpeg", 1_000_000));
        assert_eq!(
            found_summary(&found, "/Volumes/Imaging/tumour-vessels"),
            "79 microscope files, 7.0 GB, in /Volumes/Imaging/tumour-vessels"
        );
        assert_eq!(
            found_detail(&found, "This Mac"),
            "78 Zeiss .czi and 1 JPEG, by their names. Their channels and settings are read in the first step, on this Mac."
        );
        assert_eq!(
            found_detail(&found[..2], "lab-server"),
            "2 Zeiss .czi, by their names. Their channels and settings are read in the first step, on lab-server."
        );
        let start = ImagesStart {
            folder: Some("/data/empty".into()),
            found: Some(Ok(Vec::new())),
            ..ImagesStart::default()
        };
        let (ok, line, _) = start.found_lines().unwrap();
        assert!(!ok);
        assert!(line.starts_with("No microscope files found in /data/empty."));
        assert!(!start.ready());
    }
}
