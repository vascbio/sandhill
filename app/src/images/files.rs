//! Microscope files opened from Files (questions 477, 490 and 491): which
//! files ask the daemon first, what each answer shows, and the tab's words
//! when the picture can't show (`v-missing`, `v-review`, and a file no
//! reader opens).

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::ImageOpen;

use super::{Doc, State, words};
use crate::icons::picture;
use crate::look::{self, palette};
use crate::workbench::{Folder, Workbench};

/// Files the image view asks the daemon about before anything else
/// opens them: the microscope makers' formats, OME-TIFF and TIFF (a plain
/// TIFF comes back as a picture for today's preview). JPEG and PNG go
/// straight to the preview.
pub fn is_microscope(path: &str) -> bool {
    matches!(
        words::extension(path).as_str(),
        "czi" | "lif" | "nd2" | "oir" | "oib" | "oif" | "ims" | "vsi" | "ome-tiff" | "tif" | "tiff"
    )
}

/// What the tab does with the daemon's answer.
#[derive(Clone, Debug, PartialEq)]
pub enum AfterOpen {
    /// The image view.
    Show,
    /// Today's preview (an 8-bit colour TIFF).
    Preview,
    /// Offer Make sandhill-imaging….
    Missing,
    /// Say why, and how to export it.
    Unsupported { reason: String, export: String },
    /// The daemon couldn't answer.
    Failed(String),
}

/// The tab's choice when the daemon couldn't answer for `path`: a TIFF
/// keeps today's preview, as it did before the image view asked first;
/// any other file says what went wrong.
pub fn after_failure(path: &str, error: String) -> AfterOpen {
    if crate::media::is_media(path) {
        AfterOpen::Preview
    } else {
        AfterOpen::Failed(error)
    }
}

/// The tab's choice for `path` given `reply`. A plain picture the preview
/// can't show (`.oib` and `.oif`, which the daemon's readers don't know
/// yet) is said to be unsupported instead.
pub fn after_open(path: &str, reply: &ImageOpen) -> AfterOpen {
    match reply {
        ImageOpen::Ready { .. } => AfterOpen::Show,
        ImageOpen::NeedsImaging => AfterOpen::Missing,
        ImageOpen::Unsupported { reason, export } => AfterOpen::Unsupported {
            reason: reason.clone(),
            export: export.clone(),
        },
        ImageOpen::PlainPicture if crate::media::is_media(path) => AfterOpen::Preview,
        ImageOpen::PlainPicture => AfterOpen::Unsupported {
            reason: words::no_reader(path),
            export: words::export(path),
        },
    }
}

/// The microscope files in `rel`'s folder, by name, and where `rel` is
/// among them, as the tree last read the folder (tracked; see
/// [`read_folder`]).
pub fn folder_files(wb: &Workbench, rel: &str) -> Option<(usize, Vec<String>)> {
    let parent = parent_of(rel);
    let listing = wb.folders.with(|f| f.get(&parent).cloned());
    let Some(Folder::Ready(entries)) = listing else {
        return None;
    };
    let mut names: Vec<String> = entries
        .iter()
        .filter(|e| e.kind == sandhill_proto::EntryKind::File && is_microscope(&e.name))
        .map(|e| e.name.clone())
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    let list: Vec<String> = names
        .into_iter()
        .map(|n| {
            if parent.is_empty() {
                n
            } else {
                format!("{parent}/{n}")
            }
        })
        .collect();
    let at = list.iter().position(|r| r == rel)?;
    Some((at, list))
}

/// `rel`'s folder in the project, `""` at its root.
fn parent_of(rel: &str) -> String {
    rel.rsplit_once('/').map_or("", |(p, _)| p).to_string()
}

/// Reads `rel`'s folder for the bar's "1 of 4 microscope files in data"
/// and ← →, unless the tree has (as a file from Files opens).
pub fn read_folder(wb: &Workbench, rel: &str) {
    let parent = parent_of(rel);
    if !wb.folders.with_untracked(|f| f.contains_key(&parent)) {
        wb.read_folder(parent);
    }
}

/// The folder's name for the bar ("data"), the project's at its root.
pub fn folder_name(wb: &Workbench, rel: &str) -> String {
    match rel.rsplit_once('/') {
        Some((parent, _)) => parent.rsplit('/').next().unwrap_or(parent).to_string(),
        None => wb
            .project
            .with(|p| p.as_ref().map(|p| p.name.clone()))
            .unwrap_or_else(|| "the project".into()),
    }
}

/// The tab when the picture can't show: the file's icon, what is wrong,
/// and what can be done.
pub fn message(wb: &Workbench, doc: &Doc, state: &State) -> View {
    let p = palette();
    let rel = doc.rel.get_untracked();
    let (title, lines, actions): (&str, Vec<String>, Vec<AnyElement>) = match state {
        State::NeedsImaging => {
            let device = crate::welcome::host_label(&wb.host);
            let size = super::review_hook::files_size_line(wb);
            let make = doc.clone();
            (
                "Sandhill can’t show this file yet",
                vec![words::missing_line(&rel, &device, size.as_deref())],
                vec![
                    crate::window::button("Make sandhill-imaging…", true)
                        .test_id("image-make")
                        .on_press(move || super::make(&make))
                        .into_element(),
                    elsewhere(wb, doc),
                ],
            )
        }
        State::Unsupported { reason, export } => (
            "Sandhill can’t show this file",
            vec![reason.clone(), export.clone()],
            vec![elsewhere(wb, doc)],
        ),
        State::Failed(err) => (
            "This file couldn’t be opened",
            vec![err.clone()],
            vec![elsewhere(wb, doc)],
        ),
        _ => ("", Vec::new(), Vec::new()),
    };
    let mut column = view()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(look::GAP_4))
        .px(px(look::PANE_PAD_X))
        .py(px(look::GAP_12))
        .test_id("image-message")
        .child(picture(&crate::icons::file_icon(&rel), look::icon))
        .child(
            text(title.to_string())
                .text_size(move || px(look::body()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text)
                .text_center(),
        );
    for line in lines {
        column = column.child(
            text(line)
                .max_w(px(420.0))
                .text_size(move || px(look::small()))
                .text_color(p.muted)
                .text_center()
                .select_text(),
        );
    }
    let mut buttons = view()
        .flex_row()
        .flex_wrap()
        .justify_center()
        .gap(px(look::GAP_8))
        .mt(px(look::GAP_12 - look::GAP_4));
    for action in actions {
        buttons = buttons.child(action);
    }
    column.child(buttons)
}

/// Open in the Default App.
fn elsewhere(wb: &Workbench, doc: &Doc) -> AnyElement {
    let (wb, doc) = (wb.clone(), doc.clone());
    crate::window::button("Open in the Default App", false)
        .test_id("image-default-app")
        .on_press(move || super::open_elsewhere(&wb, &doc))
        .into_element()
}

/// The review of `sandhill-imaging`, in the tab (`v-review`): Cancel goes
/// back; once made, the file opens again.
pub fn review(wb: &Workbench, doc: &Doc) -> View {
    let (cancel_doc, made_doc, made_wb) = (doc.clone(), doc.clone(), wb.clone());
    let cancel: Rc<dyn Fn()> = Rc::new(move || super::cancel_review(&cancel_doc));
    let made: Rc<dyn Fn()> = Rc::new(move || super::made(&made_wb, &made_doc));
    view()
        .flex_1()
        .min_h(px(0.0))
        .test_id("image-review")
        .child(
            scroll().flex_1().child(
                view()
                    .px(px(20.0))
                    .py(px(16.0))
                    .gap(px(look::GAP_8))
                    .child(super::review_hook::files_review(wb, cancel, made)),
            ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandhill_proto::ImageProjection;

    #[test]
    fn microscope_files_ask_the_daemon_and_pictures_keep_the_preview() {
        for rel in [
            "data/a.czi",
            "a.LIF",
            "x/HUVEC_ctrl_01.nd2",
            "a.oir",
            "a.oib",
            "a.oif",
            "a.ims",
            "a.vsi",
            "a.ome.tif",
            "stack.tif",
            "stack.TIFF",
        ] {
            assert!(is_microscope(rel), "{rel}");
        }
        for rel in [
            "a.png",
            "a.jpg",
            "a.jpeg",
            "notes.md",
            "a.h5ad",
            "tif",
            "a.czi.txt",
        ] {
            assert!(!is_microscope(rel), "{rel}");
        }
    }

    #[test]
    fn each_answer_has_its_place() {
        let ready = ImageOpen::Ready {
            fields: Vec::new(),
            ranges: Vec::new(),
            projection: ImageProjection::Projection,
            group: None,
            tile_size: 256,
        };
        assert_eq!(after_open("a.nd2", &ready), AfterOpen::Show);
        assert_eq!(
            after_open("a.nd2", &ImageOpen::NeedsImaging),
            AfterOpen::Missing
        );
        // An 8-bit colour TIFF keeps today's preview.
        assert_eq!(
            after_open("photo.tif", &ImageOpen::PlainPicture),
            AfterOpen::Preview
        );
        // An Olympus .oib is no picture the preview shows.
        match after_open("data/a.oib", &ImageOpen::PlainPicture) {
            AfterOpen::Unsupported { reason, export } => {
                assert_eq!(
                    reason,
                    "Sandhill’s microscope readers don’t open Olympus .oib files yet."
                );
                assert!(export.contains("export as OME-TIFF"));
            }
            other => panic!("{other:?}"),
        }
        let unsupported = ImageOpen::Unsupported {
            reason: "No reader.".into(),
            export: "Export it.".into(),
        };
        assert_eq!(
            after_open("a.ims", &unsupported),
            AfterOpen::Unsupported {
                reason: "No reader.".into(),
                export: "Export it.".into()
            }
        );
        // The daemon failing: a TIFF keeps today's preview; a microscope
        // file says what went wrong.
        assert_eq!(after_failure("scan.TIF", "lost".into()), AfterOpen::Preview);
        assert_eq!(
            after_failure("a.czi", "lost".into()),
            AfterOpen::Failed("lost".into())
        );
    }
}
