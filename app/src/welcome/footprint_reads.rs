//! Sandhill's Files' rows for counting reads (`docs/design/fastq-bulk-plan.md`,
//! phase 2's References; `docs/design/fastq-nfcore-plan.md`, section 4 and
//! the screens' Sandhill's Files): each reference with its index, the full
//! pipeline's STAR indexes and tool images beside it, Nextflow's pipelines
//! in Sandhill's folder, and work folders put on another disk. Remove is
//! asked in the row, Cancel before the red Remove, and refused while an
//! analysis uses it.

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, PipelineStorage, PipelineStorageItem, ReadsIndex, ReadsReferenceEntry,
    ReadsReferenceUsed, ReadsReferences,
};

use super::footprint::FootprintPage;
use super::widgets::{self, Kind, Size, wp};
use crate::look;
use crate::quick::guided::reads::pipeline::words::{capital, listed, parent, reference_title};
use crate::quick::single_cell::python::download::decimal_size;

/// What Sandhill's Files knows of a device's references and the full
/// pipeline's files.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct ReadsStorage {
    pub references: Option<Result<ReadsReferences, String>>,
    pub pipeline: Option<Result<PipelineStorage, String>>,
    /// The row whose Remove is asked.
    pub asking: Option<Item>,
    pub removing: bool,
    pub error: Option<String>,
}

/// A row that can be removed.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Item {
    Reference(ReadsReferenceUsed),
    Barcode(String, sandhill_proto::ReadsKit),
    Pipeline(PipelineStorageItem),
}

impl FootprintPage {
    /// Reads a device's references and the full pipeline's files; an older
    /// background program without them lists none.
    pub(super) fn read_reads(&self, host: String, daemon: std::rc::Rc<crate::daemon::Daemon>) {
        let references = daemon.call::<ReadsReferences>(Call::ListReadsReferences);
        let pipeline = daemon.call::<PipelineStorage>(Call::PipelineStorage);
        let page = self.clone();
        self.spawn_task(async move {
            let references = references.await.map_err(|e| format!("{e:#}"));
            let pipeline = pipeline.await.map_err(|e| format!("{e:#}"));
            page.edit_device(&host, |d| {
                d.reads.references = Some(references);
                d.reads.pipeline = Some(pipeline);
            });
        });
    }

    /// The check aid's `footprint-gene-ask HOST FOLDER` (Remove… on a
    /// gene file's row), `footprint-gene-remove HOST FOLDER` (its red
    /// Remove) and `footprint-gene-cancel HOST`.
    pub(super) fn check_gene_file(&self, what: &str, host: &str, folder: &str) {
        let item = Item::Pipeline(PipelineStorageItem::GeneFile {
            folder: folder.to_string(),
        });
        match what {
            "ask" => self.ask_remove(host, Some(item)),
            "remove" => self.remove(host.to_string(), item),
            _ => self.ask_remove(host, None),
        }
    }

    fn ask_remove(&self, host: &str, item: Option<Item>) {
        self.edit_device(host, |d| {
            d.reads.asking = item;
            d.reads.error = None;
        });
    }

    /// The row's red Remove.
    fn remove(&self, host: String, item: Item) {
        let Some(daemon) = self.daemon_of(&host) else {
            return;
        };
        self.edit_device(&host, |d| {
            d.reads.removing = true;
            d.reads.error = None;
        });
        let page = self.clone();
        match item {
            Item::Reference(_) | Item::Barcode(_, _) => {
                let request = match item {
                    Item::Reference(reference) => Call::RemoveReadsReference { reference },
                    Item::Barcode(folder, kit) => Call::RemoveReadsBarcodeList { folder, kit },
                    Item::Pipeline(_) => unreachable!(),
                };
                let call = daemon.call::<ReadsReferences>(request);
                self.spawn_task(async move {
                    let reply = call.await;
                    page.edit_device(&host, |d| {
                        d.reads.removing = false;
                        d.reads.asking = None;
                        match reply {
                            Ok(list) => d.reads.references = Some(Ok(list)),
                            Err(e) => d.reads.error = Some(format!("{e:#}")),
                        }
                    });
                    page.refresh_footprint(&host);
                });
            }
            Item::Pipeline(item) => {
                let call = daemon.call::<PipelineStorage>(Call::RemovePipelineStorage { item });
                self.spawn_task(async move {
                    let reply = call.await;
                    page.edit_device(&host, |d| {
                        d.reads.removing = false;
                        d.reads.asking = None;
                        match reply {
                            Ok(storage) => d.reads.pipeline = Some(Ok(storage)),
                            Err(e) => d.reads.error = Some(format!("{e:#}")),
                        }
                    });
                    page.refresh_footprint(&host);
                });
            }
        }
    }
}

// ---- Words -------------------------------------------------------------------

/// The tool images' note, naming the pipelines and versions the daemon
/// found using them: "For nf-core/rnaseq 3.28.0 and nf-core/cutandrun
/// 3.3.0dev, fetched as each tool first ran · used by KO vs WT and CTCF".
pub fn images_note(releases: &[String], names: &[String]) -> String {
    if releases.is_empty() {
        format!("Fetched as each tool first ran · {}", used_by(names))
    } else {
        format!(
            "For {}, fetched as each tool first ran · {}",
            listed(releases),
            used_by(names)
        )
    }
}

/// Nextflow's pipelines' note, naming each pipeline and version it holds:
/// "nf-core/rnaseq 3.28.0 with its plugins · used by KO vs WT".
pub fn pipelines_note(releases: &[String], names: &[String]) -> String {
    match releases {
        [] => format!(
            "Nextflow’s copies of the pipelines, with their plugins · {}",
            used_by(names)
        ),
        [one] => format!("{one} with its plugins · {}", used_by(names)),
        _ => format!(
            "{} with their plugins · {}",
            listed(releases),
            used_by(names)
        ),
    }
}

/// "used by KO vs WT and Time course", or "used by no analysis".
pub fn used_by(names: &[String]) -> String {
    if names.is_empty() {
        "used by no analysis".into()
    } else {
        format!("used by {}", listed(names))
    }
}

fn index_words(index: ReadsIndex) -> &'static str {
    match index {
        ReadsIndex::Full => "Full index (the genome as decoy)",
        ReadsIndex::Small => "Smaller index (transcripts only)",
        ReadsIndex::SingleCell => "Single-cell index (exons and introns)",
    }
}

/// A reference's note: "Full index (the genome as decoy), Salmon 2.12.0 ·
/// built 2026-12-03 · used by KO vs WT and Time course".
pub fn reference_note(entry: &ReadsReferenceEntry) -> String {
    let names: Vec<String> = entry.analyses.iter().map(|a| a.name.clone()).collect();
    let mut parts = Vec::new();
    if entry.sources_only {
        parts.push("Downloaded files, waiting for an index".to_string());
    } else {
        parts.push(format!(
            "{}, {} {}",
            index_words(entry.reference.index),
            if entry.reference.index == ReadsIndex::SingleCell {
                "piscem"
            } else {
                "Salmon"
            },
            entry.reference.salmon_version
        ));
    }
    if !entry.built_on.is_empty() {
        parts.push(format!("built {}", entry.built_on));
    }
    parts.push(used_by(&names));
    parts.join(" · ")
}

/// The question asked in a row: its bold words and its one line.
pub fn remove_question(
    item: &Item,
    bytes: u64,
    device: &str,
    entry: Option<&ReadsReferenceEntry>,
) -> (String, String) {
    match item {
        Item::Reference(reference) => {
            let organism = crate::quick::guided::reads::words::organism_of(reference);
            let release = crate::quick::guided::reads::words::release_name(reference);
            let again = entry.map_or(0, |e| e.downloads_next_time);
            let build = entry
                .and_then(|e| e.build_seconds)
                .map(crate::quick::guided::reads::pipeline::words::span)
                .unwrap_or_else(|| "an hour".into());
            if let sandhill_proto::ReadsReferenceOrigin::Files { name, .. } = &reference.origin {
                // A person's own files: the next analysis copies them again.
                return (
                    format!("Remove your reference {name}?"),
                    format!(
                        "{} on {device}. The next analysis that uses your files copies them again and builds its index: about {build}.",
                        decimal_size(bytes),
                    ),
                );
            }
            (
                format!("Remove the {organism} reference, {release}?"),
                format!(
                    "{} on {device}. The next analysis that needs it downloads it again and builds its index: about {} and {build}.",
                    decimal_size(bytes),
                    decimal_size(again),
                ),
            )
        }
        Item::Barcode(_, kit) => (
            format!("Remove the {} barcode list?", kit.barcode_label()),
            format!(
                "{} on {device}. Sandhill downloads it again when a library needs it.",
                decimal_size(bytes)
            ),
        ),
        Item::Pipeline(PipelineStorageItem::StarIndex { .. }) => (
            "Remove the STAR index?".into(),
            format!(
                "{} on {device}. The next full pipeline run on {device} builds it again, in about an hour.",
                decimal_size(bytes)
            ),
        ),
        Item::Pipeline(PipelineStorageItem::Images { .. }) => (
            "Remove the full pipeline’s tool images?".into(),
            format!(
                "{} on {device}. The next full pipeline run fetches them again.",
                decimal_size(bytes)
            ),
        ),
        Item::Pipeline(PipelineStorageItem::Pipelines { .. }) => (
            "Remove Nextflow’s pipelines?".into(),
            format!(
                "{} on {device}. The next full pipeline run fetches nf-core/rnaseq again.",
                decimal_size(bytes)
            ),
        ),
        Item::Pipeline(PipelineStorageItem::WorkFolder { .. }) => (
            "Remove the work folder?".into(),
            format!(
                "{} on {device}. Continue Counting won’t be possible after.",
                decimal_size(bytes)
            ),
        ),
        Item::Pipeline(PipelineStorageItem::GeneFile { .. }) => (
            "Remove the gene file?".into(),
            format!(
                "{} on {device}. The next Signal tab that shows genes makes it again, in about ten seconds.",
                decimal_size(bytes)
            ),
        ),
    }
}

/// The Signal's gene file's note: "Genes the Signal tab draws · made
/// 2026-12-08 · used by GM12878 vs K562".
pub fn gene_file_note(entry: &sandhill_proto::PipelineGeneFileEntry) -> String {
    let names: Vec<String> = entry.analyses.iter().map(|a| a.name.clone()).collect();
    let mut parts = vec!["Genes the Signal tab draws".to_string()];
    if !entry.built_on.is_empty() {
        parts.push(format!("made {}", entry.built_on));
    }
    parts.push(used_by(&names));
    parts.join(" · ")
}

/// The analyses of `entry` whose Signal tab is open in a window on
/// `host` now.
fn signal_open_on(host: &str, entry: &sandhill_proto::PipelineGeneFileEntry) -> Vec<String> {
    crate::devices::devices()
        .projects_open()
        .into_iter()
        .filter(|(wb, open_host, _)| open_host == host && wb.signal.inner().open.get_untracked())
        .filter_map(|(_, _, folder)| {
            entry
                .analyses
                .iter()
                .find(|a| a.project == folder)
                .map(|a| a.name.clone())
        })
        .collect()
}

/// Why Remove waits for a gene file: it is being made, or a Signal tab
/// that reads it is open.
pub fn gene_file_waiting(making: bool, open: &[String]) -> Option<String> {
    if making {
        return Some("Sandhill is making it now. Remove it once it is made.".into());
    }
    match open {
        [] => None,
        [one] => Some(format!(
            "{one} has its Signal tab open. Remove it once the tab is closed."
        )),
        _ => Some(format!(
            "{} have their Signal tabs open. Remove it once the tabs are closed.",
            listed(open)
        )),
    }
}

// ---- Drawing -------------------------------------------------------------------

fn detail(s: impl Into<String>) -> Text {
    widgets::small(s, wp().muted)
}

/// A row: name, path and note under it, size, Remove…; a line under it
/// when Remove waits for a run.
fn row(
    name: String,
    path: &str,
    note: String,
    bytes: u64,
    remove: Option<View>,
    waiting: Option<String>,
) -> AnyElement {
    let mut under = view().gap(px(look::GAP_2));
    if !path.is_empty() {
        under = under.child(detail(path.to_string()).font_family(look::mono_family));
    }
    if !note.is_empty() {
        under = under.child(detail(note));
    }
    if let Some(waiting) = waiting {
        under = under.child(widgets::small(waiting, wp().text));
    }
    view()
        .flex_row()
        .items_center()
        .w_full()
        .min_h(move || px(look::row()))
        .gap(px(look::GAP_12))
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(look::GAP_2))
                .child(text(name))
                .child(under),
        )
        .child(detail(decimal_size(bytes)).flex_shrink_0().tabular_nums())
        .children(remove)
        .into_element()
}

/// The question in its row: Cancel before the red Remove; Escape is Cancel.
fn ask_row(
    page: &FootprintPage,
    host: &str,
    item: Item,
    question: (String, String),
    busy: bool,
) -> AnyElement {
    let p = wp();
    let (cancel, escape, remove) = (page.clone(), page.clone(), page.clone());
    let (h1, h2, h3) = (host.to_string(), host.to_string(), host.to_string());
    on_key("escape", move |_| escape.ask_remove(&h2, None));
    view()
        .flex_row()
        .items_center()
        .w_full()
        .min_h(move || px(look::row()))
        .gap(px(look::GAP_12))
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .bg(p.ink(look::ROW_HOVER))
        .test_id("footprint-reads-ask")
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(look::GAP_2))
                .child(text(question.0))
                .child(detail(question.1)),
        )
        .child(
            widgets::button("Cancel", None, Kind::Plain, Size::Card)
                .on_press(move || cancel.ask_remove(&h1, None)),
        )
        .child(
            widgets::enabled(
                widgets::button("Remove", None, Kind::Danger, Size::Card),
                !busy,
            )
            .test_id("footprint-reads-remove")
            .on_press(move || remove.remove(h3.clone(), item.clone())),
        )
        .into_element()
}

fn remove_button(page: &FootprintPage, host: &str, item: Item, usable: bool, id: String) -> View {
    let (page, host) = (page.clone(), host.to_string());
    widgets::enabled(
        widgets::button("Remove…", None, Kind::Plain, Size::Card),
        usable,
    )
    .test_id(&id)
    .on_press(move || page.ask_remove(&host, Some(item.clone())))
}

/// The groups' rows: Nextflow's pipelines for Sandhill's folder, then the
/// References and Work folders groups.
pub(super) struct Rows {
    pub folder: Vec<AnyElement>,
    pub references: Vec<AnyElement>,
    pub work_folders: Vec<AnyElement>,
    pub error: Option<String>,
}

pub(super) fn rows(page: &FootprintPage, host: &str, storage: &ReadsStorage) -> Rows {
    let device = super::host_label(host);
    let busy = storage.removing;
    let asked = |item: &Item| storage.asking.as_ref() == Some(item);
    let mut out = Rows {
        folder: Vec::new(),
        references: Vec::new(),
        work_folders: Vec::new(),
        error: storage.error.clone(),
    };
    let pipeline = storage.pipeline.as_ref().and_then(|r| r.as_ref().ok());
    let storage_list = storage.references.as_ref().and_then(|r| r.as_ref().ok());
    if let Some(list) = storage_list {
        for (ix, barcode) in list.barcode_lists.iter().enumerate() {
            let kit = barcode.list.kit;
            let item = Item::Barcode(barcode.folder.clone(), kit);
            if asked(&item) {
                let question = remove_question(&item, barcode.bytes, &device, None);
                out.references
                    .push(ask_row(page, host, item, question, busy));
            } else {
                out.references.push(row(
                    format!("{} barcode list", kit.barcode_label()),
                    &format!("{}/barcodes/{}.txt", barcode.folder, barcode.list.name),
                    if barcode.list.ready {
                        "Checksum verified"
                    } else {
                        "Checksum needs checking"
                    }
                    .into(),
                    barcode.bytes,
                    Some(remove_button(
                        page,
                        host,
                        item,
                        !barcode.in_use && !busy,
                        format!("footprint-barcode-remove-{ix}"),
                    )),
                    barcode.in_use.then(|| {
                        "A count is using the barcode lists. Remove it once counting ends.".into()
                    }),
                ));
            }
        }

        for (ix, entry) in list.entries.iter().enumerate() {
            let item = Item::Reference(entry.reference.clone());
            let bytes = if entry.removable_bytes > 0 {
                entry.removable_bytes
            } else {
                entry.bytes + entry.source_bytes
            };
            if asked(&item) {
                let q = remove_question(&item, bytes, &device, Some(entry));
                out.references.push(ask_row(page, host, item, q, busy));
                continue;
            }
            let counting: Vec<String> = entry
                .analyses
                .iter()
                .filter(|a| a.counting)
                .map(|a| a.name.clone())
                .collect();
            let waiting = (entry.in_use).then(|| match counting.first() {
                Some(name) => format!("{name} is counting with it. Remove it once counting ends."),
                None => "An analysis is counting with it. Remove it once counting ends.".into(),
            });
            let release_folder = parent(&entry.reference.folder);
            out.references.push(row(
                reference_title(&entry.reference),
                &release_folder,
                reference_note(entry),
                bytes,
                Some(remove_button(
                    page,
                    host,
                    item,
                    !entry.in_use && !busy,
                    format!("footprint-reference-remove-{ix}"),
                )),
                waiting,
            ));
            // The Signal's gene file of this release, beside it.
            if let Some(storage) = pipeline {
                for gene in storage
                    .gene_files
                    .iter()
                    .filter(|g| parent(&g.folder) == release_folder)
                {
                    out.references
                        .push(gene_row(page, host, gene, busy, asked, &device));
                }
            }
            // The full pipeline's STAR indexes of this release, beside it.
            if let Some(storage) = pipeline {
                for (jx, star) in storage
                    .star_indexes
                    .iter()
                    .filter(|s| parent(&s.folder) == release_folder)
                    .enumerate()
                {
                    out.references.push(star_row(
                        page,
                        host,
                        star,
                        busy,
                        asked,
                        &device,
                        ix * 10 + jx,
                    ));
                }
            }
        }
    }
    if let Some(storage) = pipeline {
        // STAR indexes whose release isn't listed with the references.
        let releases: Vec<String> = match &storage_list {
            Some(list) => list
                .entries
                .iter()
                .map(|e| parent(&e.reference.folder))
                .collect(),
            None => Vec::new(),
        };
        for (jx, star) in storage
            .star_indexes
            .iter()
            .filter(|s| !releases.contains(&parent(&s.folder)))
            .enumerate()
        {
            out.references
                .push(star_row(page, host, star, busy, asked, &device, 1000 + jx));
        }
        // Gene files whose release isn't listed with the references (a
        // release kept for ATAC-seq only).
        for gene in storage
            .gene_files
            .iter()
            .filter(|g| !releases.contains(&parent(&g.folder)))
        {
            out.references
                .push(gene_row(page, host, gene, busy, asked, &device));
        }
        if let Some(images) = &storage.images {
            let item = Item::Pipeline(PipelineStorageItem::Images {
                folder: images.folder.clone(),
            });
            if asked(&item) {
                let q = remove_question(&item, images.bytes, &device, None);
                out.references.push(ask_row(page, host, item, q, busy));
            } else {
                let names: Vec<String> = images.analyses.iter().map(|a| a.name.clone()).collect();
                out.references.push(row(
                    "The full pipeline’s tool images".into(),
                    &images.folder,
                    images_note(&images.releases, &names),
                    images.bytes,
                    Some(remove_button(
                        page,
                        host,
                        item,
                        !images.in_use && !busy,
                        "footprint-images-remove".into(),
                    )),
                    images.in_use.then(|| {
                        "A full pipeline run is using them. Remove them once the run ends.".into()
                    }),
                ));
            }
        }
        if let Some(pipelines) = &storage.pipelines {
            let item = Item::Pipeline(PipelineStorageItem::Pipelines {
                folder: pipelines.folder.clone(),
            });
            if asked(&item) {
                let q = remove_question(&item, pipelines.bytes, &device, None);
                out.folder.push(ask_row(page, host, item, q, busy));
            } else {
                let names: Vec<String> =
                    pipelines.analyses.iter().map(|a| a.name.clone()).collect();
                out.folder.push(row(
                    "Nextflow’s pipelines".into(),
                    &pipelines.folder,
                    pipelines_note(&pipelines.releases, &names),
                    pipelines.bytes,
                    Some(remove_button(
                        page,
                        host,
                        item,
                        !pipelines.in_use && !busy,
                        "footprint-pipelines-remove".into(),
                    )),
                    pipelines.in_use.then(|| {
                        "A full pipeline run is using them. Remove them once the run ends.".into()
                    }),
                ));
            }
        }
        for (ix, work) in storage.work_folders.iter().enumerate() {
            let item = Item::Pipeline(PipelineStorageItem::WorkFolder {
                folder: work.folder.clone(),
            });
            let bytes = work.bytes.unwrap_or(0);
            if asked(&item) {
                let q = remove_question(&item, bytes, &device, None);
                out.work_folders.push(ask_row(page, host, item, q, busy));
                continue;
            }
            out.work_folders.push(row(
                work.name.clone().unwrap_or_else(|| work.project.clone()),
                &work.folder,
                "The full pipeline’s working files, kept so Continue Counting can reuse finished steps"
                    .into(),
                bytes,
                Some(remove_button(
                    page,
                    host,
                    item,
                    !work.in_use && !busy,
                    format!("footprint-work-remove-{ix}"),
                )),
                work.in_use.then(|| {
                    format!(
                        "{} is running the full pipeline. Remove it once the run ends.",
                        work.name.clone().unwrap_or_else(|| "Its analysis".into())
                    )
                }),
            ));
        }
    }
    out
}

/// The Signal's gene file of a release ("Gene file, GENCODE 50"), with
/// Remove asked in its row; refused while it is being made or a Signal
/// tab that reads it is open on this Mac.
fn gene_row(
    page: &FootprintPage,
    host: &str,
    gene: &sandhill_proto::PipelineGeneFileEntry,
    busy: bool,
    asked: impl Fn(&Item) -> bool,
    device: &str,
) -> AnyElement {
    let item = Item::Pipeline(PipelineStorageItem::GeneFile {
        folder: gene.folder.clone(),
    });
    if asked(&item) {
        let (_, line) = remove_question(&item, gene.bytes, device, None);
        return ask_row(
            page,
            host,
            item,
            (format!("Remove the gene file, {}?", gene.label), line),
            busy,
        );
    }
    let waiting = gene_file_waiting(gene.making, &signal_open_on(host, gene));
    row(
        format!("Gene file, {}", gene.label),
        &gene.folder,
        gene_file_note(gene),
        gene.bytes,
        Some(remove_button(
            page,
            host,
            item,
            waiting.is_none() && !busy,
            "footprint-gene-file-remove".into(),
        )),
        waiting,
    )
}

fn star_row(
    page: &FootprintPage,
    host: &str,
    star: &sandhill_proto::PipelineStarIndexEntry,
    busy: bool,
    asked: impl Fn(&Item) -> bool,
    device: &str,
    ix: usize,
) -> AnyElement {
    let item = Item::Pipeline(PipelineStorageItem::StarIndex {
        folder: star.folder.clone(),
    });
    // Bulk ATAC-seq's and ChIP-seq's shared BWA index (Juanjose,
    // 2026-12-08, Q1011), and CUT&RUN's and CUT&Tag's Bowtie2 index
    // (phase 3, 2026-12-09): their own words, the same Remove.
    let bwa = star.tool == "BWA";
    let bowtie2 = star.tool == "Bowtie2";
    let tool = if bwa {
        "BWA"
    } else if bowtie2 {
        "Bowtie2"
    } else {
        "STAR"
    };
    if asked(&item) {
        let organism = star.reference.organism_name();
        let (_, line) = remove_question(&item, star.bytes, device, None);
        let line = if bwa {
            format!(
                "{} on {device}. The next Bulk ATAC-seq or ChIP-seq run on {device} builds it again, in about 40 minutes.",
                decimal_size(star.bytes)
            )
        } else if bowtie2 {
            format!(
                "{} on {device}. The next CUT&RUN or CUT&Tag run on {device} builds it again, in about a quarter of an hour.",
                decimal_size(star.bytes)
            )
        } else {
            line
        };
        return ask_row(
            page,
            host,
            item,
            (format!("Remove the {organism} {tool} index?"), line),
            busy,
        );
    }
    let names: Vec<String> = star.analyses.iter().map(|a| a.name.clone()).collect();
    let title = reference_title(&star.reference);
    let title = match title.split_once(" (") {
        Some((head, _)) => format!("{head}: {tool} index"),
        None => format!("{title}: {tool} index"),
    };
    let made_for = if bwa {
        "Bulk ATAC-seq and ChIP-seq".to_owned()
    } else if bowtie2 {
        "CUT&RUN and CUT&Tag".to_owned()
    } else {
        star.pipeline.clone()
    };
    let running = star
        .analyses
        .iter()
        .find(|a| a.counting)
        .map(|a| a.name.clone());
    row(
        capital(&title),
        &star.folder,
        format!(
            "For {made_for}, {tool} {} · built {} · {}",
            star.star_version,
            star.built_on,
            used_by(&names)
        ),
        star.bytes,
        Some(remove_button(
            page,
            host,
            item,
            !star.in_use && !busy,
            if bwa {
                format!("footprint-bwa-remove-{ix}")
            } else if bowtie2 {
                format!("footprint-bowtie2-remove-{ix}")
            } else {
                format!("footprint-star-remove-{ix}")
            },
        )),
        star.in_use.then(|| match running {
            Some(name) => {
                if bwa || bowtie2 {
                    format!("{name} is finding peaks with it. Remove it once the run ends.")
                } else {
                    format!(
                        "{name} is running the full pipeline with it. Remove it once the run ends."
                    )
                }
            }
            None => "A full pipeline run is using it. Remove it once the run ends.".into(),
        }),
    )
}

#[cfg(test)]
mod tests {
    use sandhill_proto::{ReadsOrganism, ReadsReferenceAnalysis, ReadsReferenceOrigin};

    use super::*;

    fn human() -> ReadsReferenceUsed {
        ReadsReferenceUsed {
            organism: ReadsOrganism::Human,
            release: "50".into(),
            genome: "GRCh38.p14".into(),
            index: ReadsIndex::Full,
            folder: "/scratch/sandhill-references/human-50/full-salmon-2.12.0".into(),
            salmon_version: "2.12.0".into(),
            origin: ReadsReferenceOrigin::Gencode,
        }
    }

    fn analysis(name: &str) -> ReadsReferenceAnalysis {
        ReadsReferenceAnalysis {
            project: format!("/data/projects/{name}"),
            name: name.into(),
            counting: false,
        }
    }

    #[test]
    fn the_rows_and_their_questions_read_as_drawn() {
        let entry = ReadsReferenceEntry {
            reference: human(),
            sources_only: false,
            built_on: "2026-12-03".into(),
            bytes: 18_000_000_000,
            in_use: false,
            intact: true,
            source_bytes: 1_400_000_000,
            removable_bytes: 19_400_000_000,
            downloads_next_time: 1_100_000_000,
            build_seconds: Some(3600),
            analyses: vec![analysis("KO vs WT"), analysis("Time course")],
        };
        assert_eq!(
            reference_note(&entry),
            "Full index (the genome as decoy), Salmon 2.12.0 · built 2026-12-03 · used by KO vs WT and Time course"
        );
        assert_eq!(used_by(&[]), "used by no analysis");
        let names = ["KO vs WT".to_string(), "Time course".to_string()];
        let rnaseq = ["nf-core/rnaseq 3.28.0".to_string()];
        assert_eq!(
            images_note(&rnaseq, &names),
            "For nf-core/rnaseq 3.28.0, fetched as each tool first ran · used by KO vs WT and Time course"
        );
        assert_eq!(
            pipelines_note(&rnaseq, &names),
            "nf-core/rnaseq 3.28.0 with its plugins · used by KO vs WT and Time course"
        );
        // Each pipeline the daemon found, not nf-core/rnaseq for every one
        // (seen on the CUT&RUN runs, 2026-12-09).
        let both = [
            "nf-core/chipseq 2.2.0dev".to_string(),
            "nf-core/cutandrun 3.3.0dev".to_string(),
        ];
        assert_eq!(
            pipelines_note(&both, &[]),
            "nf-core/chipseq 2.2.0dev and nf-core/cutandrun 3.3.0dev with their plugins · used by no analysis"
        );
        assert_eq!(
            images_note(&both[1..], &names),
            "For nf-core/cutandrun 3.3.0dev, fetched as each tool first ran · used by KO vs WT and Time course"
        );
        assert_eq!(
            images_note(&[], &[]),
            "Fetched as each tool first ran · used by no analysis"
        );
        let item = Item::Reference(human());
        assert_eq!(
            remove_question(&item, 19_400_000_000, "lab-server", Some(&entry)),
            (
                "Remove the human reference, GENCODE 50?".into(),
                "19.4 GB on lab-server. The next analysis that needs it downloads it again and builds its index: about 1.1 GB and an hour.".into()
            )
        );
        let star = Item::Pipeline(PipelineStorageItem::StarIndex {
            folder: "/scratch/sandhill-references/human-50/star-2.7.11b-rnaseq-3.28.0".into(),
        });
        assert_eq!(
            remove_question(&star, 29_800_000_000, "lab-server", None).1,
            "29.8 GB on lab-server. The next full pipeline run on lab-server builds it again, in about an hour."
        );
        let gene = sandhill_proto::PipelineGeneFileEntry {
            folder: "/scratch/sandhill-references/human-50/signal-genes".into(),
            label: "GENCODE 50".into(),
            bytes: 10_500_000,
            built_on: "2026-12-08".into(),
            making: false,
            analyses: vec![analysis("GM12878 vs K562")],
        };
        assert_eq!(
            gene_file_note(&gene),
            "Genes the Signal tab draws · made 2026-12-08 · used by GM12878 vs K562"
        );
        let item = Item::Pipeline(PipelineStorageItem::GeneFile {
            folder: gene.folder.clone(),
        });
        assert_eq!(
            remove_question(&item, gene.bytes, "lab-server", None).1,
            "10.5 MB on lab-server. The next Signal tab that shows genes makes it again, in about ten seconds."
        );
        assert_eq!(gene_file_waiting(false, &[]), None);
        assert_eq!(
            gene_file_waiting(false, &["GM12878 vs K562".into()]).as_deref(),
            Some("GM12878 vs K562 has its Signal tab open. Remove it once the tab is closed.")
        );
        assert_eq!(
            gene_file_waiting(true, &["GM12878 vs K562".into()]).as_deref(),
            Some("Sandhill is making it now. Remove it once it is made.")
        );
        let work = Item::Pipeline(PipelineStorageItem::WorkFolder {
            folder: "/scratch/sandhill-work/Time course".into(),
        });
        assert_eq!(
            remove_question(&work, 388_000_000_000, "lab-server", None).1,
            "388 GB on lab-server. Continue Counting won’t be possible after."
        );
    }
}
