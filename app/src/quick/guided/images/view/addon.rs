//! The review before a cell finder's add-on is put into sandhill-imaging
//! (questions 503 and 505; drawn as `addReview` and `cellposeReview`):
//! what it adds and each licence, the graphics chip, the measured size and
//! time (estimates where not measured), the tool, where it goes and the
//! command. The classical way adds scikit-image and Shapely; InstanSeg adds
//! PyTorch and its model; Cellpose comes only on request, after its
//! non-commercial training data is named.

use nsh_core::prelude::*;
use sandhill_proto::{CellFinder, ImagingCellToolsReview};

use super::super::cells_words::chip_name;
use super::super::review::{package_row, section, short_licence, size_line, size_note};
use super::super::words;
use super::{Mark, Page, mark_line};
use crate::look;
use crate::quick::guided::reads::view::{ok_line, review_box};
use crate::quick::guided::view::{prose, row, t};
use crate::quick::single_cell::python::download::decimal_size;
use crate::quick::view::{gp, line, small_button};
use crate::welcome::widgets::Kind;

fn version(review: &ImagingCellToolsReview, name: &str) -> String {
    review
        .imaging
        .tools
        .pinned_packages
        .iter()
        .chain(review.imaging.tools.plan.packages.iter())
        .find(|p| p.name.eq_ignore_ascii_case(name))
        .and_then(|p| p.version.clone())
        .unwrap_or_default()
}

fn licence(review: &ImagingCellToolsReview, name: &str, fallback: &str) -> String {
    review
        .imaging
        .licences
        .get(name)
        .map(|l| short_licence(l))
        .unwrap_or_else(|| fallback.to_string())
}

/// "PyTorch 2.14", from "2.14.1".
fn short(v: &str) -> String {
    v.split('.').take(2).collect::<Vec<_>>().join(".")
}

/// The lines of What it adds: (what, licence).
pub fn adds(review: &ImagingCellToolsReview, finder: CellFinder) -> Vec<(String, String)> {
    let skimage = version(review, "scikit-image");
    let shapely = version(review, "shapely");
    let model = review.models.first();
    let model_line = |what: &str| {
        model.map(|m| {
            (
                format!(
                    "{what} {}, {}, fetched once and checked by its SHA-256",
                    m.version,
                    decimal_size(m.bytes)
                ),
                m.licence
                    .split(" (")
                    .next()
                    .unwrap_or(&m.licence)
                    .to_string(),
            )
        })
    };
    match finder {
        CellFinder::Classical => vec![
            (
                format!("scikit-image {skimage}, for finding and measuring nuclei"),
                licence(review, "scikit-image", "BSD-3"),
            ),
            (
                format!("Shapely {shapely}, for outlines and excluded regions"),
                licence(review, "shapely", "BSD-3"),
            ),
        ],
        CellFinder::InstanSeg => {
            let mut v = vec![
                (
                    format!(
                        "PyTorch {}, conda-forge’s plain build",
                        short(&version(review, "pytorch"))
                    ),
                    licence(review, "pytorch", "BSD-3 style"),
                ),
                (
                    format!("instanseg-torch {}", version(review, "instanseg-torch")),
                    licence(review, "instanseg-torch", "Apache-2.0"),
                ),
                (
                    "fastremap, which InstanSeg uses".into(),
                    licence(review, "fastremap", "LGPL-3.0"),
                ),
                (
                    format!(
                        "scikit-image {skimage} and Shapely {shapely}, for measuring cells and excluded regions"
                    ),
                    licence(review, "scikit-image", "BSD-3"),
                ),
            ];
            v.extend(model_line("InstanSeg’s fluorescence model"));
            v
        }
        CellFinder::Cellpose => {
            let mut v = vec![(
                format!(
                    "Cellpose {}, from PyPI, on the PyTorch already added",
                    version(review, "cellpose")
                ),
                licence(review, "cellpose", "BSD-3"),
            )];
            if let Some(m) = model {
                v.push((
                    format!(
                        "Its {} model, {}, fetched once and checked by its SHA-256",
                        m.name,
                        decimal_size(m.bytes)
                    ),
                    m.licence.clone(),
                ));
            }
            v
        }
    }
}

/// The review's first line.
pub fn head(finder: CellFinder, device: &str, repair: bool) -> String {
    let verb = if repair { "Repair" } else { "Add" };
    match finder {
        CellFinder::Classical => format!(
            "{verb} the classical way in sandhill-imaging on {device}: scikit-image and Shapely, at the versions Sandhill tested."
        ),
        CellFinder::InstanSeg => format!(
            "{verb} cell finding in sandhill-imaging on {device}: PyTorch, InstanSeg and its fluorescence model, at the versions Sandhill tested."
        ),
        CellFinder::Cellpose => format!(
            "{verb} Cellpose in sandhill-imaging on {device}: Cellpose and its model, on request."
        ),
    }
}

pub fn why(finder: CellFinder) -> &'static str {
    match finder {
        CellFinder::Classical => {
            "Why: the classical way finds nuclei with a brightness line and splits touching ones at their waists. It needs no PyTorch and no model."
        }
        CellFinder::InstanSeg => {
            "Why: InstanSeg is a trained network from QuPath’s team that outlines crowded nuclei in tissue; it runs on PyTorch. The readers already in sandhill-imaging stay as they are."
        }
        CellFinder::Cellpose => {
            "Why on request: Sandhill installs nothing under non-commercial terms by default. InstanSeg stays the default; Cellpose is a choice for the hardest pictures."
        }
    }
}

/// The graphics-chip line.
pub fn chip_line(finder: CellFinder, page: &Page) -> String {
    let stats = page.g.stats.as_ref();
    if page.server {
        let cores = stats
            .map(|s| format!(" ({} cores)", s.cpu.cores))
            .unwrap_or_default();
        return format!(
            "{}: cells are found on its processor{cores}. An NVIDIA card comes later, only if you ask, with NVIDIA’s licence shown first.",
            page.device
        );
    }
    let chip = chip_name(stats)
        .map(|c| format!(" ({c})"))
        .unwrap_or_default();
    match finder {
        CellFinder::Classical => format!(
            "The classical way runs on {}’s processor; it needs no graphics chip.",
            page.device
        ),
        CellFinder::InstanSeg => format!(
            "{}’s graphics chip{chip} finds the cells. PyTorch stays on 2.14: 2.15 needs macOS 15 for the chip, and Sandhill supports macOS 14.",
            page.device
        ),
        CellFinder::Cellpose => format!(
            "{}’s graphics chip{chip}. On a processor Cellpose is slow: its makers ask for a graphics chip.",
            page.device
        ),
    }
}

/// What the review box's buttons do.
pub struct AddOnActions {
    pub command: super::Act,
}

/// The review's box for `finder`.
pub fn review_view(
    page: &Page,
    review: &ImagingCellToolsReview,
    finder: CellFinder,
    a: &AddOnActions,
) -> View {
    let p = gp();
    let tools = &review.imaging.tools;
    let repair = tools.plan.state == sandhill_proto::ReadsToolsState::NeedsRepair;
    let mut packages = view().pl(px(look::GAP_12)).gap(px(look::GAP_2));
    for (what, licence) in adds(review, finder) {
        packages = packages.child(package_row(what, licence));
    }
    let (size, estimated) = size_line(&review.imaging);
    let mut b = review_box(&format!("imaging-addon-{}", finder_id(finder)))
        .child(t(head(finder, page.device, repair)).font_weight(FontWeight::MEDIUM));
    if finder == CellFinder::Cellpose {
        b = b.child(mark_line(
            Mark::Warn,
            "Cellpose’s models are trained on images licensed for non-commercial use (CC BY-NC): fine for academic research, not for commercial work.",
            true,
        ));
    }
    b = b
        .child(prose(why(finder)))
        .child(section("What it adds"))
        .child(packages);
    if finder == CellFinder::InstanSeg {
        b = b.child(prose(
            "The model was trained on images shared under CC BY 4.0. fastremap is used unchanged, which its licence allows. Nothing here is under non-commercial terms.",
        ));
    }
    b = b
        .child(section("Graphics chip"))
        .child(ok_line(chip_line(finder, page)))
        .child(section("In all"))
        .child(t(size).test_id("imaging-addon-size"))
        .child(prose(size_note(estimated)));
    match finder {
        CellFinder::InstanSeg => {
            b = b
                .child(prose(
                    "Tool: micromamba from conda-forge, then pip for instanseg-torch. Pinned by Sandhill: these versions move only after Sandhill’s tests pass with the new ones, and you see what changed.",
                ))
                .child(prose(format!(
                    "Your images stay on {}. The model is fetched before the run; nothing is fetched while cells are found.",
                    page.device
                )));
        }
        CellFinder::Cellpose => {
            b = b.child(prose(
                "Never fetched by Cellpose itself: Sandhill fetches the model into its own folder and points Cellpose at it.",
            ));
        }
        CellFinder::Classical => {
            b = b.child(prose(
                "Tool: micromamba from conda-forge. Pinned by Sandhill: these versions move only after Sandhill’s tests pass with the new ones, and you see what changed.",
            ));
        }
    }
    let command = a.command.clone();
    b = b.child(
        row()
            .child(
                prose(
                    "Added to sandhill-imaging in Sandhill’s own folder. In Settings → R and Python it shows under sandhill-imaging.",
                )
                .flex_1()
                .min_w(px(0.0)),
            )
            .child(
                small_button(
                    if page.g.show_command {
                        "Hide the Command"
                    } else {
                        "Show the Command"
                    },
                    Kind::Plain,
                    true,
                    move || command(),
                )
                .test_id("imaging-addon-command"),
            ),
    );
    if page.g.show_command {
        let commands: Vec<String> = tools
            .plan
            .steps
            .iter()
            .map(|s| s.command.clone())
            .filter(|c| !c.is_empty())
            .collect();
        b = b.child(
            view()
                .p(px(look::GAP_8))
                .rounded(px(look::CONTROL_RADIUS))
                .bg(p.ink(look::ROW_HOVER))
                .child(
                    text(if commands.is_empty() {
                        "micromamba install, from Sandhill’s tested list".to_string()
                    } else {
                        commands.join("\n")
                    })
                    .font_family(look::mono_family)
                    .text_size(move || px(look::small()))
                    .select_text(),
                ),
        );
    }
    for problem in &tools.problems {
        b = b.child(line(problem.clone(), p.err));
    }
    b
}

pub fn finder_id(finder: CellFinder) -> &'static str {
    match finder {
        CellFinder::InstanSeg => "instanseg",
        CellFinder::Classical => "classical",
        CellFinder::Cellpose => "cellpose",
    }
}

// ---- On request: the NVIDIA card and Bio-Formats (questions 546, 547) ----

/// What it adds: each package the review names a licence for, then the
/// licences of what comes without a package (CUDA, cuDNN).
fn addon_rows(review: &ImagingCellToolsReview) -> Vec<(String, String)> {
    let tools = &review.imaging.tools;
    let licences = &review.imaging.licences;
    let mut shown = std::collections::BTreeSet::new();
    let mut rows = Vec::new();
    for pkg in tools
        .pinned_packages
        .iter()
        .chain(tools.plan.packages.iter())
    {
        let Some(licence) = licences
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(&pkg.name))
            .map(|(n, l)| (n.clone(), l.clone()))
        else {
            continue;
        };
        if !shown.insert(licence.0.to_ascii_lowercase()) {
            continue;
        }
        let what = match &pkg.version {
            Some(v) => format!("{} {v}", pkg.name),
            None => pkg.name.clone(),
        };
        rows.push((what, short_licence(&licence.1)));
    }
    for (name, licence) in licences {
        if shown.insert(name.to_ascii_lowercase()) {
            rows.push((name.clone(), short_licence(licence)));
        }
    }
    rows
}

/// The NVIDIA cards found, each with whether it can be used.
fn card_lines(page: &Page, nvidia: &serde_json::Value) -> Vec<View> {
    let cards = nvidia["cards"].as_array().cloned().unwrap_or_default();
    if cards.is_empty() {
        return vec![mark_line(
            Mark::Warn,
            format!("No NVIDIA card was found on {}.", page.device),
            true,
        )];
    }
    let need = format!(
        "compute capability {} and driver {} or newer",
        nvidia["minimum_compute_capability"]
            .as_f64()
            .map_or_else(|| "8.0".into(), |c| format!("{c:.1}")),
        nvidia["minimum_driver"].as_str().unwrap_or("525.60.13")
    );
    cards
        .iter()
        .map(|c| {
            let name = c["name"].as_str().unwrap_or("NVIDIA card");
            let driver = c["driver"].as_str().unwrap_or("unknown");
            if c["supported"] == true {
                ok_line(format!(
                    "{}: {name}, driver {driver}. The driver is {}’s own; Sandhill installs no driver.",
                    page.device, page.device
                ))
            } else {
                mark_line(
                    Mark::Warn,
                    format!("{}: {name}, driver {driver}. It needs {need}.", page.device),
                    true,
                )
            }
        })
        .collect()
}

/// An on-request add-on's review card (drawn as `nvReview` and
/// `bfReview`): its licence first, why it is on request, what it adds,
/// the card, the size, then Cancel and the add. Escape is Cancel.
pub fn addon_card(page: &Page, a: &super::Actions) -> Option<View> {
    use sandhill_proto::ImagingAddon;
    let card = page.g.addon.as_ref()?;
    let p = gp();
    let close = a.cells.act(|wb| wb.images_addon_close());
    let add = a.cells.act(|wb| wb.images_addon_add());
    look::on_escape({
        let close = close.clone();
        move || close()
    });
    let unread = page
        .imaging
        .aside
        .iter()
        .filter(|s| super::super::addons_run::for_bio_formats(s))
        .count();
    let (head, warn, why, foot, button, id) = match card.addon {
        ImagingAddon::Nvidia => (
            format!(
                "Use {}’s NVIDIA card for finding cells: PyTorch’s CUDA build and NVIDIA’s libraries, added to sandhill-imaging on {}.",
                page.device, page.device
            ),
            "NVIDIA’s CUDA and cuDNN libraries come under NVIDIA’s own licence, not an open-source one: they may be used, not changed or passed on. Sandhill never copies them anywhere else.",
            "Why on request: the processor finds the cells already. The card is faster, but brings software under NVIDIA’s terms.",
            "NVIDIA card, on request",
            "Use the Card",
            "nvidia",
        ),
        ImagingAddon::BioFormats => (
            format!(
                "Add Bio-Formats to sandhill-imaging on {}, for the {} the Python readers can’t open.",
                page.device,
                words::n(unread, "file", "files")
            ),
            "Bio-Formats is under the GPL (version 2 or later), and it runs on Java. It reads your files; Sandhill’s own code stays separate from it.",
            "Why on request: the Python readers open .czi, .lif, .nd2, .oir and OME-TIFF without Java. Bio-Formats is used only for the files they can’t open; it never replaces them.",
            "Bio-Formats, on request",
            "Add Bio-Formats",
            "bio-formats",
        ),
    };
    let mut b = view()
        .gap(px(look::GAP_6))
        .child(t(head).font_weight(FontWeight::MEDIUM))
        .child(mark_line(Mark::Warn, warn, true))
        .child(prose(why));
    let mut ready = false;
    match &card.review {
        None => b = b.child(prose("Reading what it adds…")),
        Some(Err(err)) => {
            b = b.child(line(format!("Its review couldn’t be read: {err}"), p.err));
        }
        Some(Ok((review, nvidia))) => {
            let tools = &review.imaging.tools;
            ready = tools.review.is_some() && tools.problems.is_empty();
            let mut packages = view().pl(px(look::GAP_12)).gap(px(look::GAP_2));
            for (what, licence) in addon_rows(review) {
                packages = packages.child(package_row(what, licence));
            }
            b = b.child(section("What it adds")).child(packages);
            if card.addon == ImagingAddon::Nvidia {
                b = b
                    .child(section("The card"))
                    .children(card_lines(page, nvidia));
            }
            let (size, estimated) = size_line(&review.imaging);
            b = b
                .child(section("In all"))
                .child(t(size))
                .child(prose(size_note(estimated)));
            if card.addon == ImagingAddon::BioFormats {
                b = b.child(prose(
                    "Pinned by Sandhill and fetched once; Bio-Formats fetches nothing by itself. It reads your files where they are and writes nothing beside them.",
                ));
            } else {
                b = b.child(prose(
                    "Pinned by Sandhill: these versions move only after Sandhill’s tests pass with the new ones. Find the cells then runs on the card; Use the Processor goes back.",
                ));
            }
            for problem in &tools.problems {
                b = b.child(line(problem.clone(), p.err));
            }
        }
    }
    let busy = page.sending();
    let foot = row()
        .pt(px(look::GAP_6))
        .child(line(foot, p.muted).flex_1().min_w(px(0.0)))
        .child(
            small_button("Cancel", Kind::Plain, true, move || close())
                .test_id(&format!("addon-{id}-cancel")),
        )
        .child(
            small_button(button, Kind::Primary, ready && !busy, move || add())
                .test_id(&format!("addon-{id}-add")),
        );
    Some(
        look::float_surface()
            .p(px(look::GAP_12))
            .gap(px(look::GAP_6))
            .max_w(px(640.0))
            .test_id(&format!("addon-{id}"))
            .child(b)
            .child(foot),
    )
}
