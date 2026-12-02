//! Sandhill's own tool sets for counting reads, on R and Python: sandhill-rnaseq
//! (the quick count's Salmon, fastp and MultiQC; `docs/design/fastq-bulk-plan.md`,
//! drawn in its screens page as screen 12) on every device, and
//! sandhill-nextflow (the full pipeline's Nextflow and Java;
//! `docs/design/fastq-nfcore-plan.md`, its screens page's section 8) on
//! servers. Each row offers Make… with its review before anything runs,
//! says what it is ready for with the settled pinned line and Check and
//! Repair, or needs repair with Repair…. Counting makes them when needed,
//! so no visit here is required.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_link::LOCAL;
use sandhill_proto::{
    Call, CellFinder, ImagingAddon, ImagingCellToolsReview, ReadsToolsReview, ReadsToolsState,
};

use super::super::Welcome;
use super::super::widgets::{Kind, wp};
use super::{Section, boxed, btn, card_body, detail, lasting, row, row_d};
use crate::look;
use crate::quick::single_cell::python::download::decimal_size;

/// One of the two tool sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Which {
    Rnaseq,
    Cells,
    Nextflow,
    /// sandhill-imaging: the readers for microscope files (Juanjose,
    /// 2026-12-01, questions 472 and 486).
    Imaging,
}

impl Which {
    pub fn name(self) -> &'static str {
        match self {
            Which::Rnaseq => "sandhill-rnaseq",
            Which::Cells => "Single-cell add-on",
            Which::Nextflow => "sandhill-nextflow",
            Which::Imaging => "sandhill-imaging",
        }
    }

    /// The packages the row and the review name first.
    fn first(self) -> &'static [&'static str] {
        match self {
            Which::Rnaseq => &["salmon", "fastp", "multiqc"],
            Which::Cells => &["simpleaf", "alevin-fry", "piscem", "r-matrix", "matrix"],
            Which::Nextflow => &["nextflow", "openjdk", "java"],
            Which::Imaging => &["tifffile", "czifile", "nd2"],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Found {
    rnaseq: Option<Result<ReadsToolsReview, String>>,
    cells: Option<Result<ReadsToolsReview, String>>,
    nextflow: Option<Result<ReadsToolsReview, String>>,
    imaging: Option<Result<ReadsToolsReview, String>>,
    /// The cell finders added to sandhill-imaging, read once its readers
    /// are ready (question 505).
    finding: Vec<(CellFinder, Result<ImagingCellToolsReview, String>)>,
    /// Bio-Formats and the NVIDIA card, added only on request (questions
    /// 546 and 547).
    addons: Vec<(ImagingAddon, Result<ImagingCellToolsReview, String>)>,
}

/// What Welcome knows of each device's tool sets. Cheap to copy.
#[derive(Clone)]
pub(super) struct State {
    found: Signal<HashMap<String, Found>>,
    reading: Rc<RefCell<HashSet<String>>>,
    /// The review open under its row.
    open: Signal<Option<Which>>,
    /// The review's Show All.
    all: Signal<bool>,
    /// Check and Repair found nothing to repair.
    matched: Signal<Option<Which>>,
}

impl State {
    pub fn new() -> Self {
        State {
            found: signal(HashMap::new()),
            reading: Rc::default(),
            open: signal(None),
            all: signal(false),
            matched: signal(None),
        }
    }

    /// Reads the device again the next time the page shows.
    pub fn forget(&self, host: &str) {
        self.found.update(|f| {
            f.remove(host);
        });
        self.open.set(None);
    }
}

// ---- Words -------------------------------------------------------------------

/// The row's line before the set is made.
pub fn offer_line(which: Which, device: &str) -> String {
    match which {
        Which::Cells => "Adds simpleaf to sandhill-rnaseq for single-cell FASTQ files.".into(),
        Which::Rnaseq => format!(
            "For counting reads in bulk RNA-seq: Salmon, fastp and MultiQC, at the versions Sandhill tested. Made the first time you count, or now. Tools already on {device} stay as they are."
        ),
        Which::Nextflow => format!(
            "For the full pipeline on servers, nf-core/rnaseq: Nextflow and Java, at the versions Sandhill tested. Made the first time you run the full pipeline, or now. Nextflow and Java already on {device} stay as they are."
        ),
        Which::Imaging => format!(
            "For immunofluorescence images: Python and the readers for microscope files (Zeiss, Leica, Nikon, Olympus and OME-TIFF), at the versions Sandhill tested. Made the first time Your images reads, or now. Python already on {device} stays as it is."
        ),
    }
}

fn version(review: &ReadsToolsReview, names: &[&str]) -> Option<String> {
    review
        .plan
        .packages
        .iter()
        .chain(review.pinned_packages.iter())
        .find(|p| names.iter().any(|n| p.name.eq_ignore_ascii_case(n)))
        .and_then(|p| p.version.clone())
}

fn major(v: &str) -> &str {
    v.split('.').next().unwrap_or(v)
}

/// The review's first line: "Make sandhill-nextflow with Nextflow 26.10.7,
/// Java 21 and the packages on Sandhill’s tested list in
/// ~/.sandhill/environment."
pub fn review_head(which: Which, review: &ReadsToolsReview) -> String {
    let repair = review.plan.state == ReadsToolsState::NeedsRepair;
    if which == Which::Cells {
        return if repair {
            "Repair the single-cell add-on for sandhill-rnaseq.".into()
        } else {
            "Add simpleaf and its dependencies to sandhill-rnaseq.".into()
        };
    }
    if repair {
        return format!("Repair {} in ~/.sandhill/environment.", which.name());
    }
    let with = match which {
        Which::Rnaseq => {
            let parts: Vec<String> = [
                ("Salmon", &["salmon"][..]),
                ("fastp", &["fastp"][..]),
                ("MultiQC", &["multiqc"][..]),
            ]
            .iter()
            .filter_map(|(label, names)| version(review, names).map(|v| format!("{label} {v}")))
            .collect();
            parts.join(", ")
        }
        Which::Cells => unreachable!("single-cell review handled above"),
        Which::Imaging => [
            ("Python", &["python"][..]),
            ("tifffile", &["tifffile"][..]),
            ("czifile", &["czifile"][..]),
        ]
        .iter()
        .filter_map(|(label, names)| version(review, names).map(|v| format!("{label} {v}")))
        .collect::<Vec<_>>()
        .join(", "),
        Which::Nextflow => {
            let mut parts = Vec::new();
            if let Some(v) = version(review, &["nextflow"]) {
                parts.push(format!("Nextflow {v}"));
            }
            if let Some(v) = version(review, &["java", "openjdk"]) {
                parts.push(format!("Java {}", major(&v)));
            }
            parts.join(", ")
        }
    };
    if with.is_empty() {
        format!(
            "Make {} with the packages on Sandhill’s tested list in ~/.sandhill/environment.",
            which.name()
        )
    } else {
        format!(
            "Make {} with {with} and the packages on Sandhill’s tested list in ~/.sandhill/environment.",
            which.name()
        )
    }
}

pub fn why(which: Which) -> &'static str {
    match which {
        Which::Rnaseq => "Why: counting reads for bulk RNA-seq.",
        Which::Cells => "Simpleaf counts molecules from paired reads. Sandhill finds the cells.",
        Which::Nextflow => "Why: running the full pipeline, nf-core/rnaseq.",
        Which::Imaging => {
            "Why: reading microscope files and checking the pictures, for the immunofluorescence Guide."
        }
    }
}

/// "About 289 MB to download · 212 GB free".
pub fn size_line(review: &ReadsToolsReview) -> String {
    let mut parts = vec![format!(
        "About {} to download",
        decimal_size(review.plan.download_bytes)
    )];
    if review.plan.is_single_cell() {
        parts.push(format!(
            "About {} installed",
            decimal_size(review.plan.installed_bytes)
        ));
    }
    if let Some(space) = &review.space {
        parts.push(format!("{} free", decimal_size(space.free_bytes)));
    }
    parts.join(" · ")
}

pub const TOOL_LINE: &str = "Tool: micromamba, Sandhill’s own, from conda-forge and bioconda.";
pub const PINNED_LINE: &str = "Pinned by Sandhill: these versions move only after Sandhill’s tests pass with the new ones, and you see what changed.";

/// The made row's line: "Ready for the full pipeline".
pub fn ready_line(which: Which) -> &'static str {
    match which {
        Which::Rnaseq => "Ready for counting reads",
        Which::Cells => "Ready for counting single-cell reads",
        Which::Nextflow => "Ready for the full pipeline",
        Which::Imaging => "Ready for immunofluorescence images",
    }
}

/// What it is ready for: "The full pipeline, nf-core/rnaseq 3.28.0
/// (Nextflow 26.10.7)".
pub fn ready_for(which: Which, review: &ReadsToolsReview) -> String {
    match which {
        Which::Rnaseq => match version(review, &["salmon"]) {
            Some(v) => format!("Counting reads, bulk RNA-seq (Salmon {v})"),
            None => "Counting reads, bulk RNA-seq".into(),
        },
        Which::Cells => version(review, &["simpleaf"]).map_or_else(
            || "Counting single-cell reads".into(),
            |v| format!("Counting single-cell reads (simpleaf {v})"),
        ),
        Which::Nextflow => match version(review, &["nextflow"]) {
            Some(v) => format!("The full pipeline, nf-core/rnaseq 3.28.0 (Nextflow {v})"),
            None => "The full pipeline, nf-core/rnaseq 3.28.0".into(),
        },
        Which::Imaging => {
            let parts: Vec<String> = ["tifffile", "czifile", "nd2"]
                .iter()
                .filter_map(|n| version(review, &[n]).map(|v| format!("{n} {v}")))
                .collect();
            if parts.is_empty() {
                "Immunofluorescence images, guided".into()
            } else {
                format!("Immunofluorescence images, guided ({})", parts.join(", "))
            }
        }
    }
}

/// "Needs repair: Java isn’t where Sandhill installed it", or how many
/// packages differ.
pub fn repair_line(review: &ReadsToolsReview) -> String {
    match review.differences.as_slice() {
        [one] if one.installed.is_none() => {
            format!(
                "Needs repair: {} isn’t where Sandhill installed it",
                one.name
            )
        }
        [_] => "Needs repair: 1 package differs from Sandhill’s tested list".into(),
        many if !many.is_empty() => format!(
            "Needs repair: {} packages differ from Sandhill’s tested list",
            many.len()
        ),
        _ => "Needs repair: it differs from Sandhill’s tested list".into(),
    }
}

/// The pinned packages, the first few named, and how many more.
fn packages(review: &ReadsToolsReview, which: Which, all: bool) -> (Vec<(String, String)>, usize) {
    let list: Vec<&sandhill_proto::PlannedPackage> = if review.pinned_packages.is_empty() {
        review.plan.packages.iter().collect()
    } else {
        review.pinned_packages.iter().collect()
    };
    let named = |p: &&sandhill_proto::PlannedPackage| {
        which
            .first()
            .iter()
            .any(|n| p.name.eq_ignore_ascii_case(n) || p.spec.starts_with(n))
    };
    let mut shown: Vec<&sandhill_proto::PlannedPackage> =
        list.iter().copied().filter(named).collect();
    if shown.is_empty() || all {
        shown = if all {
            list.clone()
        } else {
            list.iter().take(3).copied().collect()
        };
    }
    let rest = list.len().saturating_sub(shown.len());
    let difference = |name: &str| {
        review
            .differences
            .iter()
            .find(|d| d.name.eq_ignore_ascii_case(name))
    };
    (
        shown
            .iter()
            .map(|p| {
                let label = format!(
                    "{} {}",
                    p.name.to_lowercase(),
                    p.version.as_deref().map(major_minor).unwrap_or_default()
                );
                let note = match difference(&p.name) {
                    Some(d) if d.installed.is_none() => format!(
                        "Missing: Sandhill’s list has {} {}",
                        p.name.to_lowercase(),
                        d.expected.as_deref().unwrap_or("")
                    ),
                    Some(d) => format!(
                        "Sandhill’s list has {}",
                        d.expected.as_deref().unwrap_or("")
                    ),
                    None => p.source.clone(),
                };
                (label.trim_end().to_string(), note)
            })
            .collect(),
        rest,
    )
}

/// Java's "21.0.13.1" as people name it, "21"; other versions as pinned.
fn major_minor(v: &str) -> String {
    v.to_string()
}

// ---- Reading -----------------------------------------------------------------

impl Welcome {
    /// Reads what `host` has of the two tool sets, once.
    fn reads_tools_read(&self, host: &str) {
        let q = &self.ready.reads_tools;
        if q.found.with_untracked(|f| f.contains_key(host))
            || !q.reading.borrow_mut().insert(host.to_string())
        {
            return;
        }
        let Some(daemon) = self.daemon(host) else {
            q.reading.borrow_mut().remove(host);
            return;
        };
        let rnaseq = daemon.call::<ReadsToolsReview>(Call::PlanReadsTools);
        let cells = daemon.call::<ReadsToolsReview>(Call::PlanCellReadsTools);
        let nextflow =
            (host != LOCAL).then(|| daemon.call::<ReadsToolsReview>(Call::PlanPipelineTools));
        // The imaging review carries more (licences, the measurement); its
        // tool set reads as the others'.
        let imaging = daemon.call::<ReadsToolsReview>(Call::PlanImagingTools);
        let (q, host) = (q.clone(), host.to_string());
        let addons = daemon.clone();
        lasting(async move {
            let rnaseq = rnaseq.await.map_err(|e| format!("{e:#}"));
            let cells = cells.await.map_err(|e| format!("{e:#}"));
            let nextflow = match nextflow {
                Some(call) => Some(call.await.map_err(|e| format!("{e:#}"))),
                None => None,
            };
            let imaging = Some(imaging.await.map_err(|e| format!("{e:#}")));
            // Each finder's review, one after another and only once the
            // readers are ready: the daemon keeps one review at a time, so
            // a readers' Make or Repair review is never replaced.
            let mut finding = Vec::new();
            let mut on_request = Vec::new();
            if matches!(&imaging, Some(Ok(r)) if r.plan.state == ReadsToolsState::Ready) {
                for finder in [
                    CellFinder::InstanSeg,
                    CellFinder::Classical,
                    CellFinder::Cellpose,
                ] {
                    let review = addons
                        .call::<ImagingCellToolsReview>(Call::PlanImageCellTools { finder })
                        .await
                        .map_err(|e| format!("{e:#}"));
                    finding.push((finder, review));
                }
                for addon in [ImagingAddon::BioFormats, ImagingAddon::Nvidia] {
                    let review = addons
                        .call::<ImagingCellToolsReview>(Call::PlanImagingAddon { addon })
                        .await
                        .map_err(|e| format!("{e:#}"));
                    on_request.push((addon, review));
                }
            }
            q.reading.borrow_mut().remove(&host);
            q.found.update(|f| {
                f.insert(
                    host.clone(),
                    Found {
                        rnaseq: Some(rnaseq),
                        cells: Some(cells),
                        nextflow,
                        imaging,
                        finding,
                        addons: on_request,
                    },
                );
            });
        });
    }

    /// Make…, Repair… and Check and Repair: the review under the row, read
    /// again first.
    fn reads_tools_review(&self, which: Which, check: bool) {
        let q = &self.ready.reads_tools;
        let host = self.ready.host.get_untracked();
        q.matched.set(None);
        q.found.update(|f| {
            f.remove(&host);
        });
        self.reads_tools_read(&host);
        q.open.set(Some(which));
        if check {
            // Check and Repair: say so when nothing differs, once read.
            let (q2, h2) = (q.clone(), host.clone());
            lasting(async move {
                for _ in 0..60 {
                    timer(std::time::Duration::from_millis(250)).await;
                    let state = q2.found.with_untracked(|f| {
                        f.get(&h2).and_then(|found| {
                            let review = match which {
                                Which::Rnaseq => found.rnaseq.as_ref(),
                                Which::Cells => found.cells.as_ref(),
                                Which::Nextflow => found.nextflow.as_ref(),
                                Which::Imaging => found.imaging.as_ref(),
                            }?;
                            review.as_ref().ok().map(|r| r.plan.state)
                        })
                    });
                    if let Some(state) = state {
                        if state == ReadsToolsState::Ready {
                            q2.open.set(None);
                            q2.matched.set(Some(which));
                        }
                        return;
                    }
                }
            });
        }
    }

    /// The review's Make or Repair.
    fn reads_tools_run(&self, which: Which, review: String) {
        self.ready.reads_tools.open.set(None);
        let (call, title, notice) = match which {
            Which::Rnaseq => (
                Call::RunReadsTools { review },
                "Making sandhill-rnaseq",
                "sandhill-rnaseq is ready.",
            ),
            Which::Cells => (
                Call::RunReadsTools { review },
                "Adding the single-cell tools",
                "The single-cell add-on is ready.",
            ),
            Which::Nextflow => (
                Call::RunPipelineTools { review },
                "Making sandhill-nextflow",
                "sandhill-nextflow is ready.",
            ),
            Which::Imaging => (
                Call::RunImagingTools { review },
                "Making sandhill-imaging",
                "sandhill-imaging is ready.",
            ),
        };
        self.quick_start_install(
            call,
            Section::Environment,
            title.into(),
            Some(notice.into()),
        );
    }
}

// ---- Drawing -------------------------------------------------------------------

/// The two rows, under the environment's choice.
pub(super) fn rows(w: &Welcome, busy: bool) -> Option<View> {
    let q = &w.ready.reads_tools;
    let host = w.ready.host.get();
    untracked(|| w.reads_tools_read(&host));
    let found = q.found.with(|f| f.get(&host).cloned());
    let device = super::super::host_label(&host);
    let mut out = view().gap(px(look::GAP_6)).test_id("reads-tools");
    let mut any = false;
    let found = found?;
    for (which, review) in [
        (Which::Rnaseq, found.rnaseq.as_ref()),
        (Which::Cells, found.cells.as_ref()),
        (Which::Nextflow, found.nextflow.as_ref()),
        (Which::Imaging, found.imaging.as_ref()),
    ] {
        let Some(Ok(review)) = review else {
            continue;
        };
        if review.plan.state == ReadsToolsState::Unsupported {
            continue;
        }
        any = true;
        out = out.child(tool_box(w, which, review, &device, busy));
        if which == Which::Imaging && review.plan.state == ReadsToolsState::Ready {
            out = out.children(addon_rows(&found.finding, &found.addons, &device));
        }
    }
    any.then_some(out)
}

/// The finders' pinned versions people know them by: "PyTorch 2.14,
/// instanseg-torch 0.1.2, InstanSeg's fluorescence model 0.1.1".
fn finder_versions(reviews: &[&ImagingCellToolsReview]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for r in reviews {
        for (label, names) in [
            ("PyTorch", &["torch", "pytorch"][..]),
            ("instanseg-torch", &["instanseg-torch"][..]),
            ("scikit-image", &["scikit-image"][..]),
            ("shapely", &["shapely"][..]),
            ("cellpose", &["cellpose"][..]),
        ] {
            if let Some(v) = version(&r.imaging.tools, names) {
                let part = format!("{label} {v}");
                if !parts.contains(&part) {
                    parts.push(part);
                }
            }
        }
        for m in &r.models {
            let part = format!("{} {}", m.name, m.version);
            if !parts.contains(&part) {
                parts.push(part);
            }
        }
    }
    parts.join(", ")
}

/// Cell finding and Cellpose under sandhill-imaging (`f-settings`): added
/// with Find the cells' review, and checked and repaired with
/// sandhill-imaging, so they carry no buttons of their own.
fn addon_rows(
    found: &[(CellFinder, Result<ImagingCellToolsReview, String>)],
    on_request: &[(ImagingAddon, Result<ImagingCellToolsReview, String>)],
    device: &str,
) -> Option<View> {
    if found.is_empty() {
        return None;
    }
    let p = wp();
    let ready = |finder: CellFinder| {
        found
            .iter()
            .find(|(f, _)| *f == finder)
            .and_then(|(_, r)| r.as_ref().ok())
            .filter(|r| r.imaging.tools.plan.state == ReadsToolsState::Ready)
    };
    let finding: Vec<&ImagingCellToolsReview> = [CellFinder::InstanSeg, CellFinder::Classical]
        .into_iter()
        .filter_map(ready)
        .collect();
    let line = |added: bool, name: String, under: String, id: &str| {
        view()
            .flex_row()
            .items_start()
            .gap(px(look::GAP_6))
            .pl(px(look::GAP_12 + look::GAP_12))
            .test_id(id)
            .child(if added {
                crate::icons::icon("step.done", look::icon_small, p.ok).into_element()
            } else {
                view()
                    .size(px(12.0))
                    .mt(px(1.0))
                    .rounded_full()
                    .border_1()
                    .border_color(p.line)
                    .into_element()
            })
            .child(
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap(px(look::GAP_2))
                    .child(
                        text(name)
                            .text_size(move || px(look::small()))
                            .text_color(if added { p.text } else { p.muted }),
                    )
                    .child(detail(under)),
            )
    };
    let finding_row = if finding.is_empty() {
        line(
            false,
            "Cell finding, not added yet".into(),
            "Find the cells adds it to sandhill-imaging the first time, after its review.".into(),
            "sandhill-imaging-finding",
        )
    } else {
        line(
            true,
            "Cell finding, added to sandhill-imaging".into(),
            format!(
                "{}. Checked and repaired with sandhill-imaging.",
                finder_versions(&finding)
            ),
            "sandhill-imaging-finding",
        )
    };
    let cellpose_row = match ready(CellFinder::Cellpose) {
        Some(r) => line(
            true,
            "Cellpose, added on request".into(),
            format!(
                "{}. Its models are trained on images for non-commercial use.",
                finder_versions(&[r])
            ),
            "sandhill-imaging-cellpose",
        ),
        None => line(
            false,
            "Cellpose, on request".into(),
            "Not added. Its models are trained on images for non-commercial use; Find the cells offers it.".into(),
            "sandhill-imaging-cellpose",
        ),
    };
    let added = |addon: ImagingAddon| {
        on_request
            .iter()
            .find(|(a, _)| *a == addon)
            .and_then(|(_, r)| r.as_ref().ok())
            .filter(|r| r.imaging.tools.plan.state == ReadsToolsState::Ready)
    };
    let version_of = |r: &ImagingCellToolsReview, name: &str| {
        r.imaging
            .tools
            .pinned_packages
            .iter()
            .chain(r.imaging.tools.plan.packages.iter())
            .find(|p| p.name.eq_ignore_ascii_case(name))
            .and_then(|p| p.version.clone())
    };
    let bio_row = match added(ImagingAddon::BioFormats) {
        Some(r) => line(
            true,
            "Bio-Formats, added on request".into(),
            format!(
                "Bio-Formats {} (GPL-2.0-or-later){}. Used only for files the Python readers can’t open.",
                version_of(r, "Bio-Formats").unwrap_or_else(|| "8.5.0".into()),
                version_of(r, "openjdk")
                    .map(|v| format!(" and OpenJDK {v}"))
                    .unwrap_or_default()
            ),
            "sandhill-imaging-bio-formats",
        ),
        None => line(
            false,
            "Bio-Formats, on request".into(),
            "Not added. Your images offers it for files the Python readers can’t open; it is under the GPL and runs on Java.".into(),
            "sandhill-imaging-bio-formats",
        ),
    };
    let nvidia_row = match added(ImagingAddon::Nvidia) {
        Some(_) => line(
            true,
            "NVIDIA card, added on request".into(),
            format!(
                "CUDA and cuDNN under NVIDIA’s licence. Find the cells on {device} uses the card until Use the Processor."
            ),
            "sandhill-imaging-nvidia",
        ),
        None => line(
            false,
            "NVIDIA card, on request".into(),
            "Only on a Linux server with an NVIDIA card: Find the cells offers it there.".into(),
            "sandhill-imaging-nvidia",
        ),
    };
    Some(
        view()
            .gap(px(look::GAP_6))
            .child(finding_row)
            .child(bio_row)
            .child(cellpose_row)
            .child(nvidia_row),
    )
}

fn package_lines(
    review: &ReadsToolsReview,
    which: Which,
    all: Signal<bool>,
    warn_missing: bool,
) -> View {
    let p = wp();
    let (list, rest) = packages(review, which, all.get());
    let mut v = view().pl(px(look::GAP_12)).gap(px(look::GAP_2));
    for (label, note) in list {
        let warn =
            warn_missing && note.starts_with("Missing") || note.starts_with("Sandhill’s list");
        v = v.child(
            view()
                .child(detail(label).text_color(p.text))
                .child(detail(note).text_color(if warn { p.warn } else { p.muted })),
        );
    }
    if rest > 0 || all.get() {
        let toggle = all;
        v = v.child(
            view()
                .flex_row()
                .gap(px(look::GAP_4))
                .child(detail("and the rest of Sandhill’s tested list ·"))
                .child(
                    detail(if all.get() { "Show Fewer" } else { "Show All" })
                        .text_color(p.text)
                        .cursor_pointer()
                        .on_press(move || toggle.update(|a| *a = !*a)),
                ),
        );
    }
    v
}

fn tool_box(
    w: &Welcome,
    which: Which,
    review: &ReadsToolsReview,
    device: &str,
    busy: bool,
) -> View {
    let p = wp();
    let q = &w.ready.reads_tools;
    let open = q.open.get() == Some(which);
    let state = review.plan.state;
    let id = |s: &str| {
        format!(
            "{}-{s}",
            if which == Which::Cells {
                "sandhill-rnaseq-cells"
            } else {
                which.name()
            }
        )
    };
    match state {
        ReadsToolsState::NotInstalled => {
            let make = w.clone();
            let line = row_d(which.name(), offer_line(which, device)).child(
                btn(
                    if which == Which::Cells {
                        "Add…"
                    } else {
                        "Make…"
                    },
                    if open { Kind::Primary } else { Kind::Plain },
                    !busy,
                )
                .test_id(&id("make"))
                .on_press(move || make.reads_tools_review(which, false)),
            );
            let mut rows = vec![line.into_element()];
            if open {
                rows.push(review_box(w, which, review).into_element());
            }
            boxed(rows)
        }
        ReadsToolsState::NeedsRepair => {
            let repair = w.clone();
            let line = row(
                which.name(),
                Some(
                    detail(repair_line(review))
                        .text_color(p.warn)
                        .into_element(),
                ),
            )
            .child(
                btn("Repair…", Kind::Plain, !busy)
                    .test_id(&id("repair"))
                    .on_press(move || repair.reads_tools_review(which, false)),
            );
            let mut rows = vec![
                line.into_element(),
                ready_body(w, which, review, busy, true).into_element(),
            ];
            if open {
                rows.push(review_box(w, which, review).into_element());
            }
            boxed(rows)
        }
        _ => {
            let line = row_d(which.name(), ready_line(which));
            let mut rows = vec![
                line.into_element(),
                ready_body(w, which, review, busy, false).into_element(),
            ];
            if q.matched.get() == Some(which) {
                rows.push(
                    card_body()
                        .child(detail(format!(
                            "{} matches Sandhill’s tested list.",
                            which.name()
                        )))
                        .into_element(),
                );
            }
            boxed(rows)
        }
    }
}

/// "Ready for", the pinned versions, the settled pinned line, and Check and
/// Repair.
fn ready_body(
    w: &Welcome,
    which: Which,
    review: &ReadsToolsReview,
    busy: bool,
    repair: bool,
) -> View {
    let p = wp();
    let check = w.clone();
    card_body()
        .child(detail("Ready for").font_weight(FontWeight::SEMIBOLD))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(crate::icons::icon(
                    if repair { "warning" } else { "step.done" },
                    look::icon_small,
                    if repair { p.warn } else { p.ok },
                ))
                .child(text(ready_for(which, review)).text_size(move || px(look::small()))),
        )
        .child(package_lines(review, which, w.ready.reads_tools.all, true))
        .child(detail(PINNED_LINE))
        .child(
            view().flex_row().gap(px(look::GAP_6)).child(
                btn("Check and Repair", Kind::Plain, !busy)
                    .test_id(&format!("{}-check", which.name()))
                    .on_press(move || check.reads_tools_review(which, true)),
            ),
        )
}

/// The ask-first review, as for every install: what, why, the packages,
/// the size, the tool, the commands, then Cancel and Make (or Repair).
fn review_box(w: &Welcome, which: Which, review: &ReadsToolsReview) -> View {
    let p = wp();
    let q = &w.ready.reads_tools;
    let repair = review.plan.state == ReadsToolsState::NeedsRepair;
    let commands: Vec<String> = review
        .plan
        .steps
        .iter()
        .map(|s| s.command.clone())
        .filter(|c| !c.is_empty())
        .collect();
    let mut b = card_body()
        .test_id(&format!("{}-review", which.name()))
        .child(
            text(review_head(which, review))
                .text_size(move || px(look::small()))
                .font_weight(FontWeight::MEDIUM),
        )
        .child(detail(why(which)))
        .child(package_lines(review, which, q.all, false))
        .child(detail(size_line(review)))
        .child(detail(TOOL_LINE));
    if !commands.is_empty() {
        let copy = commands.join("\n");
        b = b
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .child(detail("Command").flex_1())
                    .child(btn("Copy", Kind::Plain, true).on_press(move || {
                        drop(set_clipboard(copy.clone()));
                    })),
            )
            .child(
                view()
                    .p(px(look::GAP_8))
                    .rounded(px(look::CONTROL_RADIUS))
                    .bg(p.ink(look::ROW_HOVER))
                    .child(
                        text(commands.join("\n"))
                            .font_family(look::mono_family)
                            .text_size(move || px(look::small())),
                    ),
            );
    }
    for problem in &review.problems {
        b = b.child(detail(problem.clone()).text_color(p.err));
    }
    let cancel = q.clone();
    let mut buttons = view().flex_row().justify_end().gap(px(look::GAP_8)).child(
        btn("Cancel", Kind::Plain, true)
            .test_id(&format!("{}-review-cancel", which.name()))
            .on_press(move || cancel.open.set(None)),
    );
    if let Some(token) = review.review.clone() {
        let run = w.clone();
        buttons = buttons.child(
            btn(
                if repair {
                    "Repair"
                } else if which == Which::Cells {
                    "Add"
                } else {
                    "Make"
                },
                Kind::Primary,
                true,
            )
            .test_id(&format!("{}-review-run", which.name()))
            .on_press(move || run.reads_tools_run(which, token.clone())),
        );
    }
    b.child(buttons)
}

#[cfg(test)]
mod tests {
    use sandhill_proto::{PlannedPackage, ReadsToolDifference, ReadsToolsPlan};

    use super::*;

    fn package(name: &str, version: &str, source: &str) -> PlannedPackage {
        PlannedPackage {
            name: name.into(),
            spec: format!("{name}={version}"),
            source: source.into(),
            version: Some(version.into()),
        }
    }

    fn nextflow(state: ReadsToolsState) -> ReadsToolsReview {
        ReadsToolsReview {
            plan: ReadsToolsPlan {
                name: "sandhill-nextflow".into(),
                folder: "~/.sandhill/environment/nextflow-tools".into(),
                tool: "Micromamba".into(),
                state,
                packages: vec![
                    package("Nextflow", "26.10.7", "bioconda"),
                    package("Java", "21.0.13.1", "conda-forge"),
                ],
                download_bytes: 288_800_000,
                installed_bytes: 603_700_000,
                steps: Vec::new(),
            },
            review: Some("r".into()),
            space: Some(sandhill_proto::ReadsSpace {
                path: "/home".into(),
                purposes: vec!["Nextflow and Java".into()],
                free_bytes: 212_000_000_000,
                reserve_bytes: 20_000_000_000,
                needed_bytes: 603_700_000,
                enough: true,
            }),
            bytes: 0,
            in_use: false,
            installed: None,
            pinned_packages: Vec::new(),
            differences: Vec::new(),
            problems: Vec::new(),
        }
    }

    #[test]
    fn the_rows_read_as_drawn() {
        assert_eq!(
            offer_line(Which::Nextflow, "lab-server"),
            "For the full pipeline on servers, nf-core/rnaseq: Nextflow and Java, at the versions Sandhill tested. Made the first time you run the full pipeline, or now. Nextflow and Java already on lab-server stay as they are."
        );
        assert_eq!(
            offer_line(Which::Rnaseq, "lab-server"),
            "For counting reads in bulk RNA-seq: Salmon, fastp and MultiQC, at the versions Sandhill tested. Made the first time you count, or now. Tools already on lab-server stay as they are."
        );
        let review = nextflow(ReadsToolsState::NotInstalled);
        assert_eq!(
            review_head(Which::Nextflow, &review),
            "Make sandhill-nextflow with Nextflow 26.10.7, Java 21 and the packages on Sandhill’s tested list in ~/.sandhill/environment."
        );
        assert_eq!(
            why(Which::Nextflow),
            "Why: running the full pipeline, nf-core/rnaseq."
        );
        assert_eq!(size_line(&review), "About 289 MB to download · 212 GB free");
        assert_eq!(ready_line(Which::Nextflow), "Ready for the full pipeline");
        assert_eq!(
            ready_for(Which::Nextflow, &review),
            "The full pipeline, nf-core/rnaseq 3.28.0 (Nextflow 26.10.7)"
        );
        let mut broken = nextflow(ReadsToolsState::NeedsRepair);
        broken.differences = vec![ReadsToolDifference {
            name: "Java".into(),
            expected: Some("21.0.13.1".into()),
            installed: None,
        }];
        assert_eq!(
            repair_line(&broken),
            "Needs repair: Java isn’t where Sandhill installed it"
        );
        assert_eq!(
            review_head(Which::Nextflow, &broken),
            "Repair sandhill-nextflow in ~/.sandhill/environment."
        );
    }
}
