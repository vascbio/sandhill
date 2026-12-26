//! The full pipeline's pages in each of their drawn states (the drawings'
//! screens 1 to 5 in `docs/design/ui/fastq-nfcore/screens-page.html`), drawn
//! without a window from the background program's values.

use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use sandhill_proto::{
    PipelineAction, PipelineContainer, PipelineContainerKind, PipelineContainers,
    PipelineDeleteKind, PipelineDeletePlan, PipelineFailureKind, PipelinePlan, PipelineRunState,
    PipelineSampleStage, PipelineStage, PipelineStarIndexState, ReadsReferenceRole,
};

use super::view::{self, PipelineActions, PipelinePage};
use super::words::tests::{
    done_state, failure, human, images_state, lab, last_state, ready_plan, running_state, sample,
    server_plan, stopped_state,
};
use super::{Asking, PipelineGuide};
use crate::quick::guided::reads::view::Act;

const LIMIT: Duration = Duration::from_secs(10);

pub(in crate::quick::guided::reads) fn actions() -> PipelineActions {
    let nothing: Act = Rc::new(|| {});
    PipelineActions {
        way: Rc::new(|_| {}),
        review: nothing.clone(),
        cancel_review: nothing.clone(),
        start: nothing.clone(),
        files: nothing.clone(),
        allow: Rc::new(|_| {}),
        change: nothing.clone(),
        apply: nothing.clone(),
        work_folder: nothing.clone(),
        reference_folder: nothing.clone(),
        space: nothing.clone(),
        stop_ask: nothing.clone(),
        stop_cancel: nothing.clone(),
        stop: nothing.clone(),
        resume: nothing.clone(),
        resume_without_tracks: nothing.clone(),
        resume_with_fragment: std::rc::Rc::new(|_| {}),
        by_sample_size: std::rc::Rc::new(|| {}),
        choose_control: nothing.clone(),
        start_again: nothing.clone(),
        log: nothing.clone(),
        step_log: Rc::new(|_| {}),
        map: None,
        ask_delete: Rc::new(|_| {}),
        cancel_ask: nothing.clone(),
        delete: nothing.clone(),
        pick_leave_out: nothing.clone(),
        leave_out: nothing.clone(),
        repair: nothing.clone(),
        organism: nothing.clone(),
        next: nothing.clone(),
        table: nothing,
        transfer: Rc::new(|_| {}),
    }
}

/// One drawing: a page and its footer under an id.
fn drawn(id: &str, body: View, footer: View) -> View {
    view().w(px(1000.0)).test_id(id).child(body).child(footer)
}

#[derive(Default)]
struct Shape {
    pills: Option<Option<String>>,
    way_line: bool,
    second: bool,
    finished: bool,
    star_built_here: bool,
}

fn drawing(id: &str, guide: &PipelineGuide, shape: Shape) -> View {
    let page = PipelinePage {
        device: lab(),
        organism: "human".into(),
        samples: 12,
        input_bytes: 0,
        groups_ready: true,
        guide,
        finished: shape.finished,
        cores: signal("16".to_string()),
        genes: Some(61_228),
        wide: false,
        pills: shape.pills,
        way_line: shape.way_line,
        second: shape.second,
        now: 1_000,
        library: Some((
            true,
            "Library type: paired-end, stranded (reverse), the same in every sample.".into(),
        )),
        release: ("nf-core/rnaseq".into(), "3.28.0".into()),
        reference: Some(human()),
        container: Some(PipelineContainerKind::Apptainer),
        star_built_here: shape.star_built_here,
        chip: None,
    };
    drawn(
        id,
        view::body(&page, &actions()),
        view::footer(&page, &actions()),
    )
}

fn before(plan: PipelinePlan) -> PipelineGuide {
    PipelineGuide {
        plan: Some(plan),
        ..Default::default()
    }
}

fn reviewing(plan: PipelinePlan) -> PipelineGuide {
    PipelineGuide {
        plan: Some(plan),
        reviewing: true,
        ..Default::default()
    }
}

fn config<C: Component>(height: f32) -> EngineConfig
where
    C::Props: Default,
{
    let mut config = EngineConfig::new(nsh_testing::windowed_root::<C>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(1100.0), px(height));
    config
}

fn headless<C: Component>(height: f32) -> Headless
where
    C::Props: Default,
{
    crate::quick::guided::fading_tables::start(config::<C>(height))
}

fn has(app: &Headless, query: &str) -> bool {
    app.screen().matches(query).unwrap()
}

/// A text query; one starting with a slash is written as a regex.
fn text_query(words: &str) -> String {
    if !words.starts_with('/') {
        return format!("text:{words}");
    }
    let mut escaped = String::new();
    for c in words.chars() {
        if "\\.+*?()|[]{}^$/".contains(c) {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    format!("text:/^{escaped}$/")
}

fn all(app: &Headless, id: &str, lines: &[&str]) {
    for words in lines {
        assert!(
            has(app, &format!("id:{id} >> {}", text_query(words))),
            "{id}: {words}"
        );
    }
}

// ---- Choosing, and the review -------------------------------------------------

#[component]
fn Choosing() -> impl IntoElement {
    let change = PipelineGuide {
        plan: Some(server_plan()),
        choices: true,
        ..Default::default()
    };
    let mut files = reviewing(server_plan());
    files.show_files = true;
    let second = before(server_plan());
    view()
        .child(drawing(
            "full",
            &before(server_plan()),
            Shape {
                way_line: true,
                ..Default::default()
            },
        ))
        .child(drawing("change", &change, Shape::default()))
        .child(drawing(
            "first",
            &reviewing(server_plan()),
            Shape::default(),
        ))
        .child(drawing("files", &files, Shape::default()))
        .child(drawing(
            "second",
            &second,
            Shape {
                pills: Some(Some("The quick count is done; its table is in use.".into())),
                second: true,
                ..Default::default()
            },
        ))
}

#[test]
fn the_full_pipelines_page_its_choices_and_the_review() {
    let mut app = headless::<Choosing>(9000.0);
    app.wait_for_within("id:full >> text:Count the reads", LIMIT)
        .unwrap();
    all(
        &app,
        "full",
        &[
            "nf-core/rnaseq 3.28.0 with nf-core’s default settings: Trim Galore trims each sample’s reads, STAR aligns them to the human genome, and Salmon counts them from the alignments. It keeps the alignments and measures each library along the genome. Your FASTQ files are only read, never changed.",
            "On lab-server, at low priority, with 16 of its 32 cores. You can close Sandhill or this Mac: the pipeline goes on.",
            "First, once on lab-server: Nextflow and Java (sandhill-nextflow), the pipeline and its tools’ images, asked before anything installs or downloads.",
            "Then about 14 hours for the 12 samples, an hour of it building the STAR index, once on lab-server.",
            "Counted with the full pipeline, which keeps the alignments. Only need the counts?",
            "Use the Quick Count",
            "What this step makes",
            "Gene counts",
            "Alignments",
            "A BAM file per sample with its index, and coverage files, to open in a genome browser such as IGV.",
            "MultiQC report",
            "nf-core’s report: every measurement the pipeline made, in one page.",
            "Run this step to continue.",
            "Change…",
            "Set Up and Count",
        ],
    );
    assert!(has(&app, "id:full >> id:pipeline-way"));
    assert!(!has(&app, "id:full >> id:pipeline-review"));
    all(
        &app,
        "change",
        &[
            "Cores to use",
            "of 32 on lab-server; the pipeline runs at low priority.",
            "Where the work folder goes",
            "/data/projects/KO vs WT/pipeline/work",
            " · 2.1 TB free",
            "Nextflow’s working files: about 20 to 40 GB a sample, kept until you delete them. A folder on another disk, such as a scratch disk, is remembered for lab-server.",
            "Apply",
            "Hide Choices",
        ],
    );
    assert!(has(&app, "id:change >> id:pipeline-work-folder-change"));
    // The first time on lab-server: everything new.
    all(
        &app,
        "first",
        &[
            "Count 12 samples with the full pipeline on lab-server, after setting up what it needs.",
            "Intel/AMD Linux, 32 cores: uses 16, at low priority.",
            "128 GB of memory: the pipeline may use 121 GB; STAR needs about 38 GB for the human genome.",
            "2.1 TB free on /data, where the analysis is: the work folder and the results need about 480 GB.",
            "1.6 TB free on /scratch, the reference folder: the STAR index and the tools’ images need about 39 GB.",
            "212 GB free on /home: Nextflow, Java and the pipeline need about 1 GB.",
            "Apptainer 1.4.5 runs each tool in its container, as you.",
            "Nextflow",
            "sandhill-nextflow, made by Sandhill’s micromamba in ~/.sandhill/environment; about 604 MB once installed:",
            "Nextflow 26.10.7",
            "bioconda",
            "Pipeline",
            "nf-core/rnaseq 3.28.0, with nf-core’s default settings: from GitHub with its two plugins, kept in ~/.sandhill/nextflow.",
            "The tools’ images, one sealed bundle per tool, fetched by Nextflow the first time each tool runs: about 7 GB, kept in /scratch/sandhill-references/images.",
            "Reference",
            "Human, GENCODE 50 (GRCh38.p14): the genome and the annotation are ready, in /scratch/sandhill-references.",
            "STAR index: built by this run, then kept. About 32 GB, an hour and 38 GB of memory, once on lab-server.",
            "Work folder",
            "Nextflow’s working files, about 20 to 40 GB a sample. They stay until you delete them, so Continue Counting can reuse finished steps.",
            "In all",
            "About 7.6 GB to download · 2.1 TB free · about 14 hours, the STAR index included",
            "Downloads come from GitHub, Nextflow’s plugin index, conda-forge, bioconda, the registries the pipeline names. Nothing here needs an administrator’s password.",
            "Sizes and times are estimates until a run on lab-server measures them.",
            "The files: samplesheet.csv, params.yaml, sandhill.config and run-pipeline.sh, which runs the pipeline without Sandhill too.",
            "Show the Files",
        ],
    );
    assert!(has(
        &app,
        "id:first >> id:pipeline-review-run >> text:Set Up and Count"
    ));
    assert!(!has(&app, "id:first >> id:pipeline-files"));
    // Show the Files: the four files, the sheet's first two samples.
    assert!(has(&app, "id:files >> id:pipeline-files"));
    all(
        &app,
        "files",
        &[
            "samplesheet.csv",
            "params.yaml",
            "sandhill.config",
            "run-pipeline.sh",
            "and 2 more samples",
            "Hide the Files",
        ],
    );
    // A second count beside a quick count: the pills, and the footer's line.
    assert!(has(&app, "id:second >> id:counts-pills"));
    all(
        &app,
        "second",
        &[
            "Counts",
            "Quick count",
            "Full pipeline",
            "The quick count is done; its table is in use.",
            "Count the same reads again, with the full pipeline.",
        ],
    );
    assert!(!has(&app, "id:second >> id:pipeline-way"));
}

#[component]
fn Reviews() -> impl IntoElement {
    let mut genome = server_plan();
    for f in &mut genome.reference.files {
        f.ready = false;
    }
    genome.reference.download_bytes = 905_600_000;
    genome.reference.folder = "/home/someone/.sandhill/references/human-50".into();
    genome.space = vec![
        genome.space[0].clone(),
        sandhill_proto::ReadsSpace {
            path: "/home".into(),
            purposes: vec![
                super::words::REFERENCE.into(),
                super::words::IMAGES.into(),
                super::words::NEXTFLOW.into(),
            ],
            free_bytes: 212_000_000_000,
            reserve_bytes: 20_000_000_000,
            needed_bytes: 42_000_000_000,
            enough: true,
        },
    ];
    assert!(genome.reference.files[0].role == Some(ReadsReferenceRole::Genome));
    let mut docker = server_plan();
    let engine = PipelineContainer {
        kind: PipelineContainerKind::Docker,
        version: Some("28.5".into()),
        path: "/usr/bin/docker".into(),
        usable: true,
        note: None,
    };
    docker.containers = PipelineContainers {
        chosen: Some(engine.clone()),
        found: vec![engine],
        problem: None,
    };
    docker.pipeline.images_folder = None;
    docker.pipeline.image_download_bytes = 0;
    let mut none = server_plan();
    none.review = None;
    none.containers = PipelineContainers {
        chosen: None,
        found: vec![PipelineContainer {
            kind: PipelineContainerKind::Podman,
            version: None,
            path: "/usr/bin/podman".into(),
            usable: false,
            note: None,
        }],
        problem: None,
    };
    let mut small = server_plan();
    small.review = None;
    small.device_cores = 8;
    small.memory_bytes = Some(32 << 30);
    let mut disk = server_plan();
    disk.review = None;
    disk.space[0].free_bytes = 310_000_000_000;
    disk.space[0].enough = false;
    let mut login = server_plan();
    login.scheduler = Some("sbatch".into());
    let mut wait = ready_plan();
    wait.reference.star_index.state = PipelineStarIndexState::BuildingElsewhere;
    view()
        .child(drawing("genome", &reviewing(genome), Shape::default()))
        .child(drawing("ready", &reviewing(ready_plan()), Shape::default()))
        .child(drawing("docker", &reviewing(docker), Shape::default()))
        .child(drawing("none", &reviewing(none), Shape::default()))
        .child(drawing("small", &reviewing(small), Shape::default()))
        .child(drawing("disk", &reviewing(disk), Shape::default()))
        .child(drawing("login", &reviewing(login), Shape::default()))
        .child(drawing("wait", &reviewing(wait), Shape::default()))
}

#[test]
fn the_reviews_other_servers() {
    let mut app = headless::<Reviews>(12000.0);
    app.wait_for_within("id:genome >> text:Count the reads", LIMIT)
        .unwrap();
    all(
        &app,
        "genome",
        &[
            "212 GB free on /home: the reference, the STAR index, the tools’ images, Nextflow and the pipeline need about 42 GB.",
            "Human, GENCODE 50 (GRCh38.p14): the genome (846 MB) and the annotation, from GENCODE (ftp.ebi.ac.uk), checked against GENCODE’s checksums.",
            "/home/someone/.sandhill/references",
            "Downloads come from GitHub, Nextflow’s plugin index, conda-forge, bioconda, the registries the pipeline names and GENCODE. Nothing here needs an administrator’s password.",
        ],
    );
    assert!(has(&app, "id:genome >> id:pipeline-reference-change"));
    all(
        &app,
        "ready",
        &[
            "Count 12 samples with the full pipeline on lab-server.",
            "sandhill-nextflow: ready (Nextflow 26.10.7, Java 21).",
            "nf-core/rnaseq 3.28.0, with nf-core’s default settings: ready, with its tools’ images (7.4 GB).",
            "Human, GENCODE 50 (GRCh38.p14), with its STAR index (29.8 GB, built 2026-12-14): ready, in /scratch/sandhill-references.",
            "Nothing to download · 2.1 TB free · about 13 hours",
            "Count the Reads",
        ],
    );
    assert!(has(
        &app,
        "id:ready >> id:pipeline-review-run >> text:Count"
    ));
    assert!(!has(
        &app,
        "id:ready >> text:Sizes and times are estimates until a run on lab-server measures them."
    ));
    all(
        &app,
        "docker",
        &[
            "Docker 28.5, which this account may already use: the tools run under Docker’s service.",
            "The tools’ images, fetched by Docker the first time each tool runs: about 7 GB in Docker’s own store, which Sandhill leaves alone.",
        ],
    );
    all(
        &app,
        "none",
        &[
            "No Apptainer, Singularity or Docker for this account. Podman is here, but the full pipeline doesn’t use it.",
            "The full pipeline needs Apptainer, Singularity or Docker on this server. Its administrator can install one.",
            "Use the Quick Count",
        ],
    );
    assert!(!has(&app, "id:none >> id:pipeline-review-run"));
    assert!(has(
        &app,
        "id:none >> id:guided-footer >> text:The full pipeline needs Apptainer, Singularity or Docker on this server. Its administrator can install one."
    ));
    all(
        &app,
        "small",
        &[
            "Intel/AMD Linux, 8 cores.",
            "32 GB of memory.",
            "lab-server has 8 cores; the full pipeline needs 16.",
            "lab-server has 32 GB of memory; the full pipeline needs 64 GB.",
        ],
    );
    all(
        &app,
        "disk",
        &[
            "310 GB free on /data, where the analysis is: the work folder and the results need about 480 GB.",
            "lab-server has 310 GB free on /data; the work folder and the results need about 480 GB, and Sandhill keeps 20 GB free. Change… can put the work folder on another disk, such as /scratch (1.6 TB free).",
            "Free Up Space",
            "Use the Quick Count",
        ],
    );
    assert!(has(&app, "id:disk >> id:pipeline-work-folder-change"));
    all(
        &app,
        "login",
        &[
            "This looks like a cluster’s login node. Most clusters don’t allow heavy work here. Sandhill can’t hand work to the scheduler yet.",
            "I’m allowed to run this here",
        ],
    );
    all(
        &app,
        "wait",
        &[
            "STAR index: another analysis’s run is building it now. This run waits for it, then uses it.",
            "Nothing to download · 2.1 TB free · about 13 hours, once the STAR index is kept",
        ],
    );
}

// ---- While it runs -------------------------------------------------------------

fn with_state(state: PipelineRunState) -> PipelineGuide {
    PipelineGuide {
        plan: Some(server_plan()),
        state: Some(state),
        ..Default::default()
    }
}

#[component]
fn Running() -> impl IntoElement {
    let mut setup = running_state();
    setup.stage = PipelineStage::InstallingNextflow;
    let mut ask = with_state(running_state());
    ask.stop_asked = true;
    let mut continued = with_state(running_state());
    continued.continued = true;
    continued.state.as_mut().unwrap().reused_steps = 38;
    continued.state.as_mut().unwrap().elapsed_seconds = 12 * 60 + 40;
    let mut waiting = running_state();
    waiting.stage = PipelineStage::WaitingForStarIndex;
    waiting.elapsed_seconds = 12 * 60 + 30;
    for (ix, s) in waiting.samples.iter_mut().enumerate() {
        *s = sample(ix, PipelineSampleStage::Waiting);
    }
    waiting.completed_samples = 0;
    view()
        .child(drawing("setup", &with_state(setup), Shape::default()))
        .child(drawing(
            "images",
            &with_state(images_state()),
            Shape::default(),
        ))
        .child(drawing(
            "running",
            &with_state(running_state()),
            Shape::default(),
        ))
        .child(drawing("ask", &ask, Shape::default()))
        .child(drawing("continued", &continued, Shape::default()))
        .child(drawing("waiting", &with_state(waiting), Shape::default()))
        .child(drawing("last", &with_state(last_state()), Shape::default()))
        .child(drawing(
            "beside",
            &with_state(running_state()),
            Shape {
                pills: Some(Some("The quick count’s table stays in use; Read quality compares the two once the pipeline is done.".into())),
                ..Default::default()
            },
        ))
}

#[test]
fn running_shows_words_and_a_row_per_sample() {
    let mut app = headless::<Running>(10000.0);
    app.wait_for_within("id:running >> text:Count the reads", LIMIT)
        .unwrap();
    all(
        &app,
        "setup",
        &[
            "Setting up: making sandhill-nextflow",
            "Then the pipeline, its tools’ images and, once on lab-server, the STAR index.",
        ],
    );
    assert!(!has(&app, "id:setup >> id:pipeline-rows"));
    all(
        &app,
        "images",
        &[
            "0 of 12 samples done · 4 trimming · 38m 20s so far",
            "sandhill-nextflow: made.",
            "nf-core/rnaseq 3.28.0: fetched, with its two plugins.",
            "Getting the tools’ images: 3.1 GB of about 7 GB",
            "Building the STAR index, once on lab-server",
            "Trimming",
            "Checking the reads",
            "Full pipeline running · 38m 20s so far",
        ],
    );
    all(
        &app,
        "running",
        &[
            "4 of 12 samples done · 3 aligning · 5h 20m so far · about 9h 10m left",
            "Human reference GENCODE 50: STAR index built today, and kept for later runs.",
            "Read pairs",
            "Aligned",
            "31.2 M",
            "92%",
            "Measuring quality",
            "Counting",
            "Aligning",
            "Trying again with more memory",
            "The study",
            "Adding up the counts",
            "Comparing the samples",
            "Making the report",
            "Waiting",
            "Full pipeline running · 5h 20m so far",
            "Show Log",
            "Stop",
        ],
    );
    // No bar: words and rows, as the quick count.
    assert!(has(&app, "id:running >> id:pipeline-rows"));
    assert!(!has(&app, "id:running >> id:pipeline-setup"));
    all(
        &app,
        "ask",
        &["Stop the pipeline?", "Finished steps are kept."],
    );
    assert!(has(&app, "id:ask >> id:pipeline-stop-confirm >> text:Stop"));
    assert!(has(
        &app,
        "id:ask >> id:pipeline-stop-cancel >> text:Cancel"
    ));
    all(
        &app,
        "continued",
        &[
            "4 of 12 samples done · 3 aligning · 12m 40s so far · about 9h 10m left",
            "Continued: 38 finished steps were reused.",
        ],
    );
    all(
        &app,
        "waiting",
        &[
            "Waiting for the STAR index · 12m 30s so far",
            "Another analysis’s run is building it, once on lab-server. This run starts as soon as it is kept.",
            "Full pipeline: waiting for the STAR index",
        ],
    );
    all(
        &app,
        "last",
        &[
            "12 of 12 samples done · adding up the counts · 15h 50m so far",
            "Running",
            "Full pipeline: adding up the counts",
        ],
    );
    all(
        &app,
        "beside",
        &[
            "Quick count",
            "Full pipeline",
            "The quick count’s table stays in use; Read quality compares the two once the pipeline is done.",
        ],
    );
}

// ---- Stopped and failed --------------------------------------------------------

fn failed_with(
    kind: PipelineFailureKind,
    sample: Option<&str>,
    tool: Option<&str>,
    message: &str,
    advice: &str,
    actions: &[PipelineAction],
) -> PipelineGuide {
    let mut state = stopped_state();
    state.stage = PipelineStage::Failed;
    state.completed_samples = 7;
    let mut f = failure(kind, sample, tool, message, advice, actions);
    if matches!(
        kind,
        PipelineFailureKind::StepFailed
            | PipelineFailureKind::DamagedFastq
            | PipelineFailureKind::Memory
    ) {
        f.step_log = Some("/data/projects/KO vs WT/pipeline/work/ab/12/.command.log".into());
    }
    if let Some(name) = sample
        && let Some(s) = state.samples.iter_mut().find(|s| s.name == name)
    {
        s.stage = PipelineSampleStage::Failed;
    }
    state.failures = vec![f];
    with_state(state)
}

#[component]
fn Stopped() -> impl IntoElement {
    let mut stopped = with_state(stopped_state());
    stopped.stopped_by_you = true;
    let mut stopdel = stopped.clone();
    stopdel.asking = Some(Asking::Delete(PipelineDeleteKind::WorkFolder));
    let memory = failed_with(
        PipelineFailureKind::Memory,
        Some("KO_2"),
        Some("STAR"),
        "STAR ran out of memory aligning KO_2. The server has 64 GB; the pipeline could use 56 GB.",
        "nf-core already tried again with more memory.",
        &[PipelineAction::UseQuickCount, PipelineAction::OtherServer],
    );
    let disk = failed_with(
        PipelineFailureKind::Disk,
        None,
        None,
        "Stopped: the disk with the work folder has 20 GB left.",
        "Free some space on the disk with /data, then Continue Counting.",
        &[PipelineAction::FreeSpace, PipelineAction::Continue],
    );
    // As the background program names a damaged file (FASTQ phase 4b).
    let file = failed_with(
        PipelineFailureKind::DamagedFastq,
        Some("KO_2"),
        Some("fq"),
        "KO_2_R2.fastq.gz ends in the middle of a read. It was probably not copied completely.",
        "Copy it again and check it against the facility's checksum, then Continue Counting: finished steps are reused. Or leave KO_2 out.",
        &[
            PipelineAction::ReplaceFastq,
            PipelineAction::LeaveOut,
            PipelineAction::ShowStepLog,
        ],
    );
    let step = failed_with(
        PipelineFailureKind::StepFailed,
        Some("KO_3"),
        Some("Qualimap"),
        "Qualimap failed for KO_3.",
        "nf-core let the running steps finish, then stopped.",
        &[
            PipelineAction::LeaveOut,
            PipelineAction::Continue,
            PipelineAction::ShowStepLog,
        ],
    );
    let mut leave = step.clone();
    leave.asking = Some(Asking::LeaveOut("KO_3".into()));
    let mut container = failed_with(
        PipelineFailureKind::Containers,
        None,
        None,
        "Apptainer wouldn't start the pipeline's tools for this account.",
        "Show Log has its words.",
        &[
            PipelineAction::ShowLog,
            PipelineAction::AskAdministrator,
            PipelineAction::UseQuickCount,
        ],
    );
    {
        let state = container.state.as_mut().unwrap();
        for (ix, s) in state.samples.iter_mut().enumerate() {
            *s = sample(ix, PipelineSampleStage::Waiting);
        }
        state.completed_samples = 0;
        state.work_folder = None;
    }
    let network = failed_with(
        PipelineFailureKind::Network,
        None,
        None,
        "The pipeline, a plugin or a tool's image couldn't be fetched.",
        "Check this server's connection.",
        &[PipelineAction::TryAgain, PipelineAction::ShowLog],
    );
    // A tool's image, named with why (FASTQ phase 4b).
    let mut fetch = failed_with(
        PipelineFailureKind::Network,
        None,
        Some("Qualimap"),
        "This server couldn't fetch the image for Qualimap: the registry stopped answering.",
        "Check this server's connection to the image registries, then Try Again.",
        &[PipelineAction::TryAgain, PipelineAction::ShowLog],
    );
    if let Some(f) = fetch.state.as_mut().and_then(|s| s.failures.first_mut()) {
        f.image = Some("https://depot.galaxyproject.org/singularity/qualimap:2.3".into());
        f.reason = Some(sandhill_proto::PipelineFailureReason::RegistryTimeout);
    }
    let java = failed_with(
        PipelineFailureKind::Tools,
        None,
        None,
        "Nextflow couldn't start its Java.",
        "Check and repair sandhill-nextflow, then Continue Counting.",
        &[PipelineAction::RepairTools, PipelineAction::Continue],
    );
    let restart = failed_with(
        PipelineFailureKind::Restarted,
        None,
        None,
        "The full pipeline stopped when the server restarted. 7 of 12 samples are done.",
        "Continue Counting reuses the finished steps.",
        &[PipelineAction::Continue],
    );
    view()
        .child(drawing("stopped", &stopped, Shape::default()))
        .child(drawing("stopdel", &stopdel, Shape::default()))
        .child(drawing("memory", &memory, Shape::default()))
        .child(drawing("disk", &disk, Shape::default()))
        .child(drawing("file", &file, Shape::default()))
        .child(drawing("step", &step, Shape::default()))
        .child(drawing("leave", &leave, Shape::default()))
        .child(drawing("container", &container, Shape::default()))
        .child(drawing("fetch", &fetch, Shape::default()))
        .child(drawing("network", &network, Shape::default()))
        .child(drawing("java", &java, Shape::default()))
        .child(drawing("restart", &restart, Shape::default()))
}

#[test]
fn stopping_and_failures_each_have_a_way_forward() {
    let mut app = headless::<Stopped>(14000.0);
    app.wait_for_within("id:stopped >> text:Count the reads", LIMIT)
        .unwrap();
    all(
        &app,
        "stopped",
        &[
            "Stopped. 4 of 12 samples are done.",
            "You stopped the pipeline. Finished steps are kept; Continue Counting reuses them.",
            "The work folder keeps the finished steps: 186 GB in /data/projects/KO vs WT/pipeline/work.",
            "Delete the Work Folder (186 GB)…",
            "Stopped",
            "The pipeline stopped: 4 of 12 samples are done.",
            "Continue Counting",
        ],
    );
    assert!(has(&app, "id:stopped >> id:pipeline-continue"));
    assert!(!has(&app, "id:stopped >> id:pipeline-stop"));
    all(
        &app,
        "stopdel",
        &[
            "Delete the work folder?",
            "186 GB in /data/projects/KO vs WT/pipeline/work are deleted. The next start begins from the start.",
        ],
    );
    assert!(has(
        &app,
        "id:stopdel >> id:pipeline-ask-confirm >> text:Delete"
    ));
    assert!(has(
        &app,
        "id:stopdel >> id:pipeline-ask-cancel >> text:Cancel"
    ));
    all(
        &app,
        "memory",
        &[
            "The pipeline stopped. 7 of 12 samples are done.",
            "STAR ran out of memory aligning KO_2. The server has 64 GB; the pipeline could use 56 GB.",
            "nf-core already tried again with all the memory there is. The quick count needs far less; or count on a server with more memory.",
            "Use the Quick Count",
            "Show the Step’s Log",
            "Failed · out of memory",
            "STAR ran out of memory aligning KO_2.",
        ],
    );
    assert!(!has(&app, "id:memory >> id:pipeline-continue"));
    all(
        &app,
        "disk",
        &[
            "Stopped: the disk with the work folder has 20 GB left. Free some space, then Continue Counting.",
            "7 of 12 samples are done. Sandhill stopped the run before the disk filled, so nothing is damaged.",
            "Free Up Space",
            "Stopped: the disk with the work folder has 20 GB left.",
        ],
    );
    assert!(has(&app, "id:disk >> id:pipeline-continue"));
    all(
        &app,
        "file",
        &[
            "KO_2_R2.fastq.gz ends in the middle of a read. It was probably not copied completely.",
            "Copy it again and check it against the facility’s checksum, then Continue Counting: finished steps are reused. Or leave KO_2 out.",
            "Leave Out a Sample…",
            "Show the Step’s Log",
        ],
    );
    all(
        &app,
        "step",
        &[
            "Qualimap failed on KO_3. The pipeline let the steps that were running finish, then stopped.",
            "Leave KO_3 out, then Continue Counting: finished steps are reused. The step’s own log says what went wrong.",
            "Failed · Qualimap stopped",
            "Qualimap failed on KO_3.",
        ],
    );
    all(
        &app,
        "leave",
        &[
            "Leave out KO_3?",
            "Continue Counting counts the other 11 samples; KO_3’s files stay where they are.",
            "Leave Out",
        ],
    );
    all(
        &app,
        "container",
        &[
            "The pipeline stopped before its first step.",
            "Apptainer couldn’t start the pipeline’s tools for this account.",
            "Ask lab-server’s administrator whether Apptainer may run containers for your account; Show Log has Apptainer’s own words to send them. The quick count needs no containers.",
            "Use the Quick Count",
            "Apptainer couldn’t start the pipeline’s tools.",
        ],
    );
    assert!(!has(&app, "id:container >> id:pipeline-delete-work"));
    assert!(!has(&app, "id:container >> id:pipeline-continue"));
    all(
        &app,
        "fetch",
        &[
            "lab-server couldn’t fetch the image for Qualimap: the registry stopped answering.",
            "lab-server couldn’t fetch the image for Qualimap.",
            "Try Again",
        ],
    );
    all(
        &app,
        "network",
        &[
            "The pipeline, a plugin or a tool’s image couldn’t be fetched.",
            "Try Again",
        ],
    );
    all(
        &app,
        "java",
        &["Nextflow couldn’t start its Java.", "Check and Repair"],
    );
    assert!(has(&app, "id:java >> id:pipeline-continue"));
    all(
        &app,
        "restart",
        &[
            "The pipeline stopped when the server restarted. 7 of 12 samples are done.",
            "Continue Counting reuses the finished steps.",
            "The pipeline stopped when the server restarted.",
        ],
    );
}

// ---- When it ends ----------------------------------------------------------------

fn done_with(f: impl FnOnce(&mut PipelineGuide)) -> PipelineGuide {
    let mut g = with_state(done_state());
    f(&mut g);
    g
}

#[component]
fn Done() -> impl IntoElement {
    let done = done_with(|_| {});
    let askbam = done_with(|g| {
        g.asking = Some(Asking::Delete(PipelineDeleteKind::Alignments));
        g.delete_plan = Some(PipelineDeletePlan {
            review: Some("d1".into()),
            kind: PipelineDeleteKind::Alignments,
            paths: Vec::new(),
            bytes: 52_000_000_000,
            consequence: String::new(),
        });
    });
    let askwork = done_with(|g| g.asking = Some(Asking::Delete(PipelineDeleteKind::WorkFolder)));
    let deleting = done_with(|g| {
        g.state
            .as_mut()
            .unwrap()
            .work_folder
            .as_mut()
            .unwrap()
            .deleting = true;
        g.deleting_since = Some(900);
    });
    let deleted = done_with(|g| {
        g.freed = vec![(PipelineDeleteKind::WorkFolder, 412_000_000_000)];
        g.work_disk = Some("/data".into());
    });
    let eleven = done_with(|g| {
        let state = g.state.as_mut().unwrap();
        state.missing_samples = vec!["KO_2".into()];
        state.samples[7].percent_aligned = Some(3.0);
        state.failures = vec![failure(
            PipelineFailureKind::LowMapping,
            Some("KO_2"),
            Some("STAR"),
            "Only 3.0% of KO_2's reads aligned to the human genome, so nf-core left it out of the counts.",
            "Check the organism in Your reads, or go on without this sample.",
            &[PipelineAction::ChangeOrganism, PipelineAction::GoOn],
        )];
    });
    let built = Shape {
        finished: true,
        star_built_here: true,
        ..Default::default()
    };
    let shape = || Shape {
        finished: true,
        star_built_here: true,
        ..Default::default()
    };
    view()
        .child(drawing("done", &done, built))
        .child(drawing("askbam", &askbam, shape()))
        .child(drawing("askwork", &askwork, shape()))
        .child(drawing("deleting", &deleting, shape()))
        .child(drawing("deleted", &deleted, shape()))
        .child(drawing("eleven", &eleven, shape()))
}

#[test]
fn done_hands_the_counts_on_and_keeps_the_files() {
    let mut app = headless::<Done>(7000.0);
    app.wait_for_within("id:done >> text:Count the reads", LIMIT)
        .unwrap();
    all(
        &app,
        "done",
        &[
            "Counted 12 of 12 samples with the full pipeline in 16h 42m: 28.1 to 34.2 million read pairs each, 84% to 93% of them aligned.",
            "12",
            "61,228",
            "16h 42m",
            "Gene counts",
            "Library type: paired-end, stranded (reverse), the same in every sample.",
            "The counts are Salmon’s estimates from STAR’s alignments, added up to genes and rounded to whole numbers; the report says so.",
            "STAR index: kept in /scratch/sandhill-references, so the next run on lab-server starts about an hour sooner.",
            "What to look at",
            "Read quality, the next step: how well each sample’s reads were trimmed and aligned, and where they fell on the genome.",
            "Files the run kept",
            "Alignments",
            "A BAM file per sample with its index, and coverage files, in results/pipeline/star_salmon. They open in a genome browser such as IGV.",
            "Delete the Alignments (52.0 GB)…",
            "Work folder",
            "Nextflow’s working files, in /data/projects/KO vs WT/pipeline/work. The counts don’t need them; only Continue Counting would.",
            "Delete the Work Folder (412 GB)…",
            "Ready to continue",
            "Continue",
        ],
    );
    assert!(has(&app, "id:done >> id:pipeline-kept"));
    assert!(!has(
        &app,
        "id:done >> text:nf-core/rnaseq 3.28.0 with nf-core’s default settings: Trim Galore trims each sample’s reads, STAR aligns them to the human genome, and Salmon counts them from the alignments. It keeps the alignments and measures each library along the genome. Your FASTQ files are only read, never changed."
    ));
    all(
        &app,
        "askbam",
        &[
            "Delete the alignments?",
            "52.0 GB in results/pipeline/star_salmon are deleted. Making them again means running the pipeline again.",
        ],
    );
    assert!(has(
        &app,
        "id:askbam >> id:pipeline-ask-confirm >> text:Delete"
    ));
    all(
        &app,
        "askwork",
        &[
            "Delete the work folder?",
            "412 GB in /data/projects/KO vs WT/pipeline/work are deleted. Continue Counting won’t be possible after.",
        ],
    );
    all(
        &app,
        "deleting",
        &[
            "Deleting the work folder · 1m 40s so far",
            "412 GB in /data/projects/KO vs WT/pipeline/work. It runs as a job: you can go on meanwhile.",
        ],
    );
    all(
        &app,
        "deleted",
        &["Work folder deleted", "412 GB freed on /data."],
    );
    all(
        &app,
        "eleven",
        &[
            "Counted 11 of 12 samples with the full pipeline in 16h 42m. KO_2 is left out.",
            "KO_2 isn’t in the count table: only 3% of its reads aligned to the human genome, and nf-core leaves out samples under 5%. Is KO_2 from another organism?",
            "Change the Organism…",
            "Or go on without it: Continue uses the other 11.",
            "11 of 12 samples counted: KO_2 left out.",
        ],
    );
}

#[test]
fn which_way_count_the_reads_shows() {
    use super::{Way, showing};
    use crate::quick::guided::reads::ReadsGuide;
    use sandhill_proto::{
        GuidedAnalysis, GuidedInput, GuidedInputRole, GuidedKind, GuidedLanguage, GuidedReads,
        READS_COUNTS, ReadsOrganism, ReadsSelection,
    };
    let mut analysis = GuidedAnalysis {
        figure_colours: None,
        version: 1,
        kind: GuidedKind::BulkRnaseq,
        language: GuidedLanguage::R,
        name: "KO vs WT".into(),
        inputs: Vec::new(),
        reads: Some(GuidedReads {
            selection: ReadsSelection {
                organism: ReadsOrganism::Human,
                samples: Vec::new(),
                sample_sheet: None,
                reference: None,
            },
            reference: None,
            tools: Vec::new(),
            counts: None,
            pipeline: None,
            compare_in_report: false,
            fastq_checksum_issues: Default::default(),
            atac: None,
            counted_in: None,
            made: Vec::new(),
        }),
        imaging: None,
        qpcr: None,
        blots: None,
        geo_symbol_package: None,
        steps: Vec::new(),
        report_file: None,
        report_sha256: None,
        design: None,
    };
    let mut guide = ReadsGuide::default();
    // Nothing counted: the quick count, the full pipeline once picked on a
    // server, never on a Mac.
    assert_eq!(showing(&analysis, &guide, true).way, Way::Quick);
    guide.way = Some(Way::Pipeline);
    assert_eq!(showing(&analysis, &guide, true).way, Way::Pipeline);
    assert!(!showing(&analysis, &guide, true).two);
    assert_eq!(showing(&analysis, &guide, false).way, Way::Quick);
    // After a quick count, Also Run the Full Pipeline… shows both.
    analysis.inputs.push(GuidedInput {
        role: GuidedInputRole::Counts,
        file: READS_COUNTS.into(),
        source: READS_COUNTS.into(),
        bytes: Some(1),
        sha256: String::new(),
        downloaded: None,
        sample: None,
    });
    let shown = showing(&analysis, &guide, true);
    assert_eq!((shown.way, shown.two), (Way::Pipeline, true));
    guide.way = None;
    let shown = showing(&analysis, &guide, true);
    assert_eq!((shown.way, shown.two), (Way::Quick, false));
    // The full pipeline running beside: both, the running one first.
    guide.pipeline.state = Some(running_state());
    let shown = showing(&analysis, &guide, true);
    assert_eq!((shown.way, shown.two), (Way::Quick, true));
    guide.way = Some(Way::Pipeline);
    assert_eq!(showing(&analysis, &guide, true).way, Way::Pipeline);
    assert_eq!(super::header_way(&analysis), None);
}

#[component]
fn CountingCard() -> impl IntoElement {
    let guide = PipelineGuide {
        state: Some(stopped_state()),
        reference_transfer: Some(crate::quick::guided::reads::reference_send::Transfer::Ready),
        ..Default::default()
    };
    drawing("rna-sent", &guide, Shape::default())
}

#[test]
fn the_rna_seq_pipelines_card_continues_counting() {
    let mut app = headless::<CountingCard>(1600.);
    app.wait_for_within("id:rna-sent >> id:reads-reference-transfer", LIMIT)
        .unwrap();
    for words in [
        "text:Count the reads",
        "text:lab-server checked the files against their pinned checksums. Continue Counting uses them.",
        "text:Continue Counting",
    ] {
        assert!(has(&app, &format!("id:rna-sent >> {words}")), "{words}");
    }
    assert!(!has(&app, "id:rna-sent >> id:pipeline-continue"));
}

mod atac;
mod chip;
mod cut;

/// The run's rows in each Guide, with long names.
#[component]
fn LongRows() -> impl IntoElement {
    use crate::quick::guided::whole_tables::LONG;
    let named = |mut state: PipelineRunState| {
        state.samples.truncate(2);
        for (row, name) in state.samples.iter_mut().zip(LONG) {
            row.name = name.into();
            if let Some(row) = &mut row.atac {
                row.sample.assignment.group = "LNCaP shTP53 R1881".into();
                row.sample.assignment.control = Some(format!("{name}_input"));
            }
        }
        state.samples[1].stage = PipelineSampleStage::FindingPeaks;
        state
    };
    let done = [PipelineSampleStage::Done; 8];
    let peaks = named(atac::state(&done[..4], PipelineStage::Running));
    let mut controls = named(chip::chip_state(&done));
    controls.study = peaks.study.clone();
    let at = |id: &str, state: PipelineRunState, peaks: bool| {
        view().test_id(id).child(view::rows(&state, false, peaks))
    };
    view()
        .child(at("rna", named(last_state()), false))
        .child(at("atac", peaks, true))
        .child(at("chip", controls, true))
}

#[test]
fn the_runs_rows_cut_nothing_at_any_size() {
    crate::quick::guided::whole_tables::nothing_cut(
        &[
            "id:rna >> id:pipeline-rows",
            "id:rna >> id:pipeline-study",
            "id:atac >> id:pipeline-rows",
            "id:atac >> id:pipeline-study",
            "id:chip >> id:pipeline-rows",
            "id:chip >> id:pipeline-study",
        ],
        || config::<LongRows>(3000.0),
    );
}
