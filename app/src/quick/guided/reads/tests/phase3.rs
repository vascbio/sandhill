//! FASTQ phase 3 without a window (`docs/design/fastq-bulk-plan.md`,
//! section 4; not drawn): zebrafish and rat from Ensembl, your own
//! reference files and their check, Download on This Mac and Send, and the
//! reference on another disk.

use super::*;
use sandhill_proto::{
    GuidedAnalysis, ReadsAction, ReadsFailure, ReadsFailureKind, ReadsReferenceCheck,
    ReadsReferenceFetchPlan, ReadsReferenceFile, ReadsReferenceInput, ReadsReferenceOrigin,
    ReadsReferenceRole, ReadsReferenceSend, ReadsReferenceSendFile, ReadsReferenceSpecies,
    ReadsReferenceUsed,
};

use super::super::organisms::{self, OwnReference, Pick};
use super::super::send::{self, Review, Sending, Stage};

fn species() -> Vec<ReadsReferenceSpecies> {
    let gencode =
        |organism: ReadsOrganism, id: &str, name: &str, release: &str| ReadsReferenceSpecies {
            organism,
            species: id.into(),
            name: name.into(),
            scientific_name: String::new(),
            provider: "GENCODE".into(),
            release: release.into(),
            genome: String::new(),
        };
    let ensembl = |id: &str, name: &str, genome: &str| ReadsReferenceSpecies {
        organism: ReadsOrganism::Other,
        species: id.into(),
        name: name.into(),
        scientific_name: String::new(),
        provider: "Ensembl".into(),
        release: "116".into(),
        genome: genome.into(),
    };
    vec![
        gencode(ReadsOrganism::Human, "homo_sapiens", "Human", "50"),
        gencode(ReadsOrganism::Mouse, "mus_musculus", "Mouse", "M39"),
        ensembl("danio_rerio", "Zebrafish", "GRCz11"),
        ensembl("rattus_norvegicus", "Rat", "GRCr8"),
    ]
}

fn fish_reference(index: ReadsIndex) -> ReadsReferenceUsed {
    ReadsReferenceUsed {
        organism: ReadsOrganism::Other,
        release: "116".into(),
        genome: "GRCz11".into(),
        index,
        folder: "/scratch/sandhill-references/ensembl-danio_rerio-116/small-salmon-2.12.0".into(),
        salmon_version: "2.12.0".into(),
        origin: ReadsReferenceOrigin::Ensembl {
            species: "danio_rerio".into(),
            name: "Zebrafish".into(),
        },
    }
}

fn own_reference() -> ReadsReferenceUsed {
    ReadsReferenceUsed {
        organism: ReadsOrganism::Other,
        release: "SHA-256 0123456789ab".into(),
        genome: "User-supplied".into(),
        index: ReadsIndex::Small,
        folder: "/Users/someone/.sandhill/references/files-0123/small-salmon-2.12.0".into(),
        salmon_version: "2.12.0".into(),
        origin: ReadsReferenceOrigin::Files {
            name: "Tiny reference".into(),
            fingerprint: "0123456789abcdef".into(),
        },
    }
}

fn file(name: &str, role: ReadsReferenceRole, bytes: u64) -> ReadsReferenceFile {
    ReadsReferenceFile {
        name: name.into(),
        url: String::new(),
        md5: String::new(),
        bytes,
        ready: false,
        sha256: None,
        role: Some(role),
        input: None,
    }
}

/// The review for zebrafish on a server whose reference folder is on
/// another disk (/scratch), as the background program gives it.
fn fish_plan() -> ReadsPlan {
    let mut p = plan(128 * GIB, 32, ReadsIndex::Small);
    p.reference.reference = fish_reference(ReadsIndex::Small);
    p.reference.files = vec![
        file(
            "Danio_rerio.GRCz11.cdna.all.fa.gz",
            ReadsReferenceRole::Transcripts,
            32_883_050,
        ),
        file(
            "Danio_rerio.GRCz11.ncrna.fa.gz",
            ReadsReferenceRole::Transcripts,
            1_619_865,
        ),
        file(
            "Danio_rerio.GRCz11.116.chr_patch_hapl_scaff.gtf.gz",
            ReadsReferenceRole::Annotation,
            20_320_478,
        ),
    ];
    p.reference.download_bytes = 54_823_393;
    p.reference.build_bytes = 1_000_000_000;
    p.reference.build_seconds = 21;
    p.space = vec![
        ReadsSpace {
            path: "/data/projects".into(),
            purposes: vec![
                "Analysis and trimmed reads".into(),
                "Read-counting tools".into(),
            ],
            free_bytes: 2_100_000_000_000,
            reserve_bytes: 20_000_000_000,
            needed_bytes: 9_000_000_000,
            enough: true,
        },
        ReadsSpace {
            path: "/scratch".into(),
            purposes: vec!["Ensembl reference".into()],
            free_bytes: 1_600_000_000_000,
            reserve_bytes: 20_000_000_000,
            needed_bytes: 1_100_000_000,
            enough: true,
        },
    ];
    p
}

fn fish_selection() -> ReadsSelection {
    let mut s = run42();
    s.samples.truncate(6);
    s.organism = ReadsOrganism::Other;
    s.reference = Some(ReadsReferenceInput::Ensembl {
        species: "danio_rerio".into(),
    });
    s
}

fn own_selection() -> ReadsSelection {
    let mut s = run42();
    s.organism = ReadsOrganism::Other;
    s.reference = Some(ReadsReferenceInput::Files {
        name: "Tiny reference".into(),
        genome: None,
        annotation: "/data/refs/annotation.gtf".into(),
        transcripts: Some("/data/refs/transcripts.fa".into()),
    });
    s
}

fn guide_with(species: Vec<ReadsReferenceSpecies>) -> ReadsGuide {
    ReadsGuide {
        species,
        ..Default::default()
    }
}

#[test]
fn the_organism_row_offers_the_published_species_and_your_own_files() {
    let list = species();
    let labels: Vec<String> = organisms::choices(&list)
        .into_iter()
        .map(|(_, label)| label)
        .collect();
    assert_eq!(
        labels,
        ["Human", "Mouse", "Zebrafish", "Rat", "Your Own Files"]
    );
    assert_eq!(
        organisms::organism_line(&list, false),
        "It picks the reference: GENCODE 50 for human, M39 for mouse, Ensembl 116 for zebrafish and rat."
    );
    // Before the list is read (or from an older background program): as drawn.
    assert_eq!(
        organisms::organism_line(&[], false),
        "It picks the reference: GENCODE 50 for human, M39 for mouse."
    );
    assert_eq!(
        organisms::picked(&fish_selection(), false),
        Pick::Ensembl("danio_rerio".into())
    );
    assert_eq!(organisms::picked(&own_selection(), false), Pick::Own);
    assert_eq!(organisms::picked(&run42(), true), Pick::Own);
    assert!(organisms::is_gtf("/x/a.GTF.gz") && !organisms::is_gtf("/x/a.gff3"));
    assert!(organisms::is_fasta("/x/genome.fna.gz") && organisms::is_fasta("/x/t.fa"));
    // Your own files need a name, an annotation and a genome or transcripts.
    let mut own = OwnReference::default();
    assert!(own.input("Tiny").is_none());
    own.annotation = Some("/x/a.gtf".into());
    assert!(own.input("Tiny").is_none());
    own.transcripts = Some("/x/t.fa".into());
    assert!(own.input("  ").is_none());
    assert!(own.input("Tiny").is_some());
}

#[component]
fn Organisms() -> impl IntoElement {
    let fish = fish_selection();
    let own = own_selection();
    let mut choosing = guide_with(species());
    choosing.own = Some(OwnReference {
        annotation: Some("/data/refs/annotation.gtf".into()),
        transcripts: Some("/data/refs/transcripts.fa".into()),
        check: Some(Ok(ReadsReferenceCheck {
            files: Vec::new(),
            transcripts: Some(12_345),
            genes: Some(2_345),
            problems: Vec::new(),
        })),
        ..Default::default()
    });
    let mut problems = guide_with(species());
    problems.own = Some(OwnReference {
        annotation: Some("/data/refs/annotation.gtf".into()),
        genome: Some("/data/refs/genome.fa".into()),
        check: Some(Ok(ReadsReferenceCheck {
            files: Vec::new(),
            transcripts: Some(12_345),
            genes: Some(2_345),
            problems: vec!["The genome's sequence names don't match the annotation's.".into()],
        })),
        ..Default::default()
    });
    let mut empty = guide_with(species());
    empty.own = Some(OwnReference::default());
    view()
        .child(reads_drawing("fish", &fish, &guide_with(species()), false))
        .child(reads_drawing("choosing", &run42(), &choosing, false))
        .child(reads_drawing("problems", &run42(), &problems, false))
        .child(reads_drawing("empty", &run42(), &empty, false))
        .child(reads_drawing("own", &own, &guide_with(species()), false))
}

#[test]
fn your_reads_chooses_a_species_or_your_own_files() {
    let mut app = headless::<Organisms>(9000.0);
    app.wait_for_within("id:fish >> text:Your reads", LIMIT)
        .unwrap();
    for (id, words) in [
        ("fish", "Zebrafish"),
        ("fish", "Rat"),
        ("fish", "Your Own Files"),
        (
            "fish",
            "It picks the reference: GENCODE 50 for human, M39 for mouse, Ensembl 116 for zebrafish and rat.",
        ),
        ("choosing", "Your reference"),
        ("choosing", "Annotation (GTF)"),
        ("choosing", "annotation.gtf"),
        ("choosing", "Genome (FASTA)"),
        ("choosing", "None chosen"),
        ("choosing", "transcripts.fa"),
        ("choosing", "12,345 transcripts in 2,345 genes."),
        ("choosing", "Use These Files"),
        (
            "choosing",
            "It uses your own annotation and genome or transcripts.",
        ),
        (
            "problems",
            "The genome's sequence names don't match the annotation's.",
        ),
        (
            "own",
            "Your reference Tiny reference: annotation.gtf, transcripts.fa.",
        ),
        ("own", "Change Files…"),
    ] {
        assert!(
            has(&app, &format!("id:{id} >> text:{words}")),
            "{id}: {words}"
        );
    }
    assert!(has(&app, "id:fish >> id:reads-organism-danio_rerio"));
    assert!(has(&app, "id:choosing >> id:reads-own-card"));
    assert!(!has(&app, "id:fish >> id:reads-own-card"));
    assert!(has(&app, "id:own >> id:reads-own-summary"));
}

#[component]
fn EnsemblCount() -> impl IntoElement {
    let review = ReadsGuide {
        plan: Some(fish_plan()),
        reviewing: true,
        ..Default::default()
    };
    let before = ReadsGuide {
        plan: Some(fish_plan()),
        ..Default::default()
    };
    let mut download = counting(ReadsStage::DownloadingReference);
    download.transfer = Some(ReadsTransfer {
        file: "Danio_rerio.GRCz11.cdna.all.fa.gz".into(),
        bytes: 20_000_000,
        total_bytes: 54_823_393,
    });
    let downloading = ReadsGuide {
        plan: Some(fish_plan()),
        state: Some(download),
        ..Default::default()
    };
    let mut own_plan = plan(64 * GIB, 16, ReadsIndex::Small);
    own_plan.reference.reference = own_reference();
    own_plan.reference.files = vec![
        file("transcripts.fa", ReadsReferenceRole::Transcripts, 900_000),
        file("annotation.gtf", ReadsReferenceRole::Annotation, 300_000),
    ];
    own_plan.reference.download_bytes = 0;
    own_plan.reference.copy_bytes = 1_200_000;
    own_plan.reference.note = "A transcripts-only reference uses the smaller index. Give Sandhill a genome FASTA to use the full index.".into();
    own_plan.space[0].purposes = vec![
        "Analysis and trimmed reads".into(),
        "Read-counting tools".into(),
        "Reference files".into(),
    ];
    let own = ReadsGuide {
        plan: Some(own_plan),
        reviewing: true,
        ..Default::default()
    };
    view()
        .child(other_drawing("fish-review", &review))
        .child(other_drawing("fish-before", &before))
        .child(other_drawing("fish-download", &downloading))
        .child(other_drawing("own-review", &own))
}

fn other_drawing(id: &str, guide: &ReadsGuide) -> View {
    let cores = signal("16".to_string());
    let mut page = count_page(guide, false, false, cores);
    page.organism = ReadsOrganism::Other;
    drawn(
        id,
        view::count_body(&page, &count_actions()),
        view::count_footer(&page, &count_actions()),
    )
}

#[test]
fn counting_names_the_ensembl_species_or_your_reference() {
    let mut app = headless::<EnsemblCount>(9000.0);
    app.wait_for_within("id:fish-review >> text:Count the reads", LIMIT)
        .unwrap();
    for (id, words) in [
        (
            "fish-review",
            "Zebrafish, Ensembl 116 (GRCz11): the transcripts and the annotation, 54.8 MB from Ensembl (ftp.ensembl.org), checked against Sandhill’s pinned checksums.",
        ),
        (
            "fish-review",
            "The smaller index (transcripts only): about 1.0 GB, built once in about a minute.",
        ),
        // The reference folder on another disk: its own line and folder.
        (
            "fish-review",
            "1.6 TB free on /scratch: the reference needs about 1.1 GB.",
        ),
        (
            "fish-review",
            "2.1 TB free on /data/projects, where the analysis is: counting needs about 9.0 GB.",
        ),
        ("fish-review", r"/^\/scratch\/sandhill-references$/"),
        (
            "fish-before",
            "fastp trims each sample’s reads and measures them, Salmon counts them against the zebrafish transcripts, and tximport in R adds the transcripts up to genes. Your FASTQ files are only read, never changed.",
        ),
        (
            "fish-before",
            "First, once on lab-server: the tools (sandhill-rnaseq) and the zebrafish reference (Ensembl 116), asked before anything installs or downloads.",
        ),
        (
            "fish-download",
            "Downloading the zebrafish reference: 20.0 MB of 54.8 MB",
        ),
        (
            "fish-download",
            "From Ensembl (ftp.ensembl.org) into /scratch/sandhill-references on lab-server, then checked against Sandhill’s pinned checksums.",
        ),
        (
            "own-review",
            "Your reference Tiny reference: Sandhill copies the transcripts and the annotation, 1.2 MB, into its reference folder and checks them.",
        ),
        (
            "own-review",
            "A transcripts-only reference uses the smaller index. Give Sandhill a genome FASTA to use the full index.",
        ),
    ] {
        assert!(
            has(&app, &format!("id:{id} >> text:{words}")),
            "{id}: {words}"
        );
    }
    // Memory didn't choose the smaller index for transcripts alone.
    assert!(!has(
        &app,
        "id:own-review >> text:/so Sandhill uses the smaller index/"
    ));
}

#[test]
fn the_header_and_lines_name_every_reference() {
    let used = fish_reference(ReadsIndex::Small);
    assert_eq!(words::release_name(&used), "Ensembl 116");
    assert_eq!(
        words::reference_title(&used),
        "Zebrafish, Ensembl 116 (GRCz11)"
    );
    assert_eq!(
        words::reference_ready(&used, Some("2026-11-28"), "2026-11-28"),
        "Zebrafish reference Ensembl 116: ready, built today (smaller index)."
    );
    let own = own_reference();
    assert_eq!(
        words::reference_ready(&own, None, "2026-11-28"),
        "Tiny reference reference SHA-256 0123456789ab: ready (smaller index)."
    );
    let mut analysis = GuidedAnalysis {
        version: 1,
        kind: sandhill_proto::GuidedKind::BulkRnaseq,
        language: sandhill_proto::GuidedLanguage::R,
        name: "Fish".into(),
        inputs: Vec::new(),
        reads: Some(sandhill_proto::GuidedReads {
            selection: fish_selection(),
            reference: None,
            tools: Vec::new(),
            counts: None,
            pipeline: None,
            compare_in_report: false,
        }),
        geo_symbol_package: None,
        steps: Vec::new(),
        report_file: None,
        report_sha256: None,
    };
    assert_eq!(
        super::super::header_facts(&analysis, &species()).as_deref(),
        Some("zebrafish, Ensembl 116 · 6 samples")
    );
    analysis.reads.as_mut().unwrap().selection = own_selection();
    assert_eq!(
        super::super::header_facts(&analysis, &species()).as_deref(),
        Some("Tiny reference, your files · 12 samples")
    );
}

// ---- Download on This Mac and Send ----------------------------------------------

fn send_review(received: u64) -> Review {
    let mut gencode = plan(128 * GIB, 32, ReadsIndex::Full).reference.reference;
    gencode.folder = "/home/someone/.sandhill/references/human-50/full-salmon-2.12.0".into();
    let mut local = gencode.clone();
    local.folder = "/Users/someone/.sandhill/references/human-50/full-salmon-2.12.0".into();
    Review {
        server: ReadsReferenceSend {
            reference: gencode,
            barcode_kits: Vec::new(),
            files: vec![ReadsReferenceSendFile {
                name: "GRCh38.primary_assembly.genome.fa.gz".into(),
                bytes: 1_157_912_228,
                received,
                ready: false,
            }],
            space: ReadsSpace {
                path: "/home".into(),
                purposes: Vec::new(),
                free_bytes: 400_000_000_000,
                reserve_bytes: 20_000_000_000,
                needed_bytes: 23_000_000_000,
                enough: true,
            },
        },
        mac: ReadsReferenceFetchPlan {
            reference: local,
            barcode_kits: Vec::new(),
            files: Vec::new(),
            download_bytes: 1_157_912_228,
            space: ReadsSpace {
                path: "/".into(),
                purposes: Vec::new(),
                free_bytes: 412_000_000_000,
                reserve_bytes: 20_000_000_000,
                needed_bytes: 1_157_912_228,
                enough: true,
            },
            problems: Vec::new(),
        },
    }
}

fn sending(stage: Stage, review: Review) -> Sending {
    Sending {
        stage,
        review: Some(review),
        error: None,
        job: None,
        sent: 640_000_000,
        total: 1_157_912_228,
        stopper: Default::default(),
    }
}

#[component]
fn Send() -> impl IntoElement {
    let failed = || {
        let mut state = counting(ReadsStage::Failed);
        state.completed_samples = 0;
        state.failures = vec![ReadsFailure {
            kind: ReadsFailureKind::Network,
            sample: None,
            file: None,
            message: "This device couldn't reach GENCODE (ftp.ebi.ac.uk).".into(),
            advice: String::new(),
            actions: vec![ReadsAction::TryAgain, ReadsAction::DownloadAndSend],
        }];
        state.can_continue = true;
        state
    };
    let mut review = with_state(failed());
    review.send = Some(sending(Stage::Review, send_review(400_000_000)));
    let mut sent = with_state(failed());
    sent.send = Some(sending(Stage::Sending, send_review(0)));
    let mut wrong = with_state(failed());
    let mut refused = sending(Stage::Review, send_review(0));
    refused.review.as_mut().unwrap().mac.space.enough = false;
    refused.review.as_mut().unwrap().mac.space.free_bytes = 21_000_000_000;
    refused.error = Some(
        "The server needs more free space at /home. Change its reference folder or free some space."
            .into(),
    );
    wrong.send = Some(refused);
    view()
        .child(count_drawing("send-review", &review, false, false))
        .child(count_drawing("sending", &sent, false, false))
        .child(count_drawing("send-refused", &wrong, false, false))
}

#[test]
fn download_on_this_mac_and_send_is_reviewed_then_sent() {
    let mut app = headless::<Send>(6000.0);
    app.wait_for_within("id:send-review >> text:Count the reads", LIMIT)
        .unwrap();
    for (id, words) in [
        (
            "send-review",
            "Download the human reference (GENCODE 50) on this Mac, then send it to lab-server.",
        ),
        (
            "send-review",
            "1.2 GB from GENCODE (ftp.ebi.ac.uk) into /Users/someone/.sandhill/references, checked against GENCODE’s checksums.",
        ),
        ("send-review", "412 GB free on /: this needs about 1.2 GB."),
        (
            "send-review",
            "1.2 GB sent over the open connection into /home/someone/.sandhill/references. lab-server checks the files, then builds its own index when counting goes on. 400 MB are there already; sending picks up from there.",
        ),
        ("send-review", "Download and Send"),
        (
            "sending",
            "Sending the human reference to lab-server: 640 MB of 1.2 GB",
        ),
        ("sending", "Stop"),
        (
            "send-refused",
            "This Mac has 21.0 GB free on /; this needs about 1.2 GB, and Sandhill keeps 20.0 GB free.",
        ),
        (
            "send-refused",
            "The server needs more free space at /home. Change its reference folder or free some space.",
        ),
    ] {
        assert!(
            has(&app, &format!("id:{id} >> text:{words}")),
            "{id}: {words}"
        );
    }
    assert!(has(&app, "id:send-review >> id:reads-send-run"));
    assert!(has(&app, "id:send-review >> id:reads-send"));
    assert_eq!(send::verb(&send_review(0)), "Download and Send");
}
