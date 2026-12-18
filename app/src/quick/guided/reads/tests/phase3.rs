//! FASTQ phase 3 without a window (`docs/design/fastq-bulk-plan.md`,
//! section 4): the quick count shares single-cell's phase 3 screens.
//! Other… opens zebrafish and rat from Ensembl and Use Your Own Files…,
//! which for the quick count also takes a transcript FASTA. Download on
//! This Mac and Send is single-cell's transfer. The reference can sit on
//! another disk.

use super::*;
use sandhill_proto::{
    GuidedAnalysis, ReadsAction, ReadsFailure, ReadsFailureKind, ReadsReferenceFetchPlan,
    ReadsReferenceFile, ReadsReferenceInput, ReadsReferenceOrigin, ReadsReferenceRole,
    ReadsReferenceSend, ReadsReferenceSendFile, ReadsReferenceSpecies, ReadsReferenceUsed,
};

use super::super::reference_send::{MacFailed, SendReview, Sender, Transfer, outdated};
use super::super::references::{BULK_FILES, Custom, Picker, ReferenceFile};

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
        scientific_name: {
            let mut words = id.replace('_', " ");
            words[..1].make_ascii_uppercase();
            words
        },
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

fn picking(custom: Option<Custom>, single_cell: bool) -> ReadsGuide {
    ReadsGuide {
        single_cell,
        reference_picker: Some(Picker {
            catalog: Some(Ok(species())),
            custom,
        }),
        ..Default::default()
    }
}

fn transcripts_only() -> Custom {
    Custom {
        annotation: Some("/data/refs/annotation.gtf".into()),
        transcripts: Some("/data/refs/transcripts.fa".into()),
        genome: None,
    }
}

#[test]
fn your_own_files_need_an_annotation_and_a_genome_or_for_bulk_transcripts() {
    let mut files = Custom::default();
    assert!(!files.complete(false) && !files.complete(true));
    files.annotation = Some("/x/a.gtf".into());
    assert!(!files.complete(false));
    files.transcripts = Some("/x/t.fa".into());
    // The quick count takes a transcript FASTA alone; single-cell counting
    // needs the genome to count introns.
    assert!(files.complete(false) && !files.complete(true));
    files.genome = Some("/x/g.fa".into());
    assert!(files.complete(false) && files.complete(true));
    let gtf = ReferenceFile::Annotation.accepts();
    assert!(gtf("/x/a.GTF.gz") && !gtf("/x/a.gff3"));
    let fasta = ReferenceFile::Transcripts.accepts();
    assert!(fasta("/x/genome.fna.gz") && fasta("/x/t.fa") && !fasta("/x/a.gtf"));
}

#[component]
fn Organisms() -> impl IntoElement {
    let mut checking = picking(Some(transcripts_only()), false);
    checking.saving = true;
    view()
        .child(reads_drawing(
            "plain",
            &run42(),
            &ReadsGuide::default(),
            false,
        ))
        .child(reads_drawing(
            "list",
            &run42(),
            &picking(None, false),
            false,
        ))
        .child(reads_drawing(
            "own-files",
            &run42(),
            &picking(Some(transcripts_only()), false),
            false,
        ))
        .child(reads_drawing("checking", &run42(), &checking, false))
        .child(reads_drawing(
            "cell-files",
            &run42(),
            &picking(Some(Custom::default()), true),
            false,
        ))
        .child(reads_drawing(
            "fish",
            &fish_selection(),
            &ReadsGuide::default(),
            false,
        ))
        .child(reads_drawing(
            "own",
            &own_selection(),
            &ReadsGuide::default(),
            false,
        ))
}

#[test]
fn other_opens_the_published_species_and_your_own_files() {
    let mut app = headless::<Organisms>(9000.0);
    app.wait_for_within("id:plain >> text:Your reads", LIMIT)
        .unwrap();
    // The quick count's Organism row is single-cell's: Human, Mouse, Other….
    assert!(has(&app, "id:plain >> id:reads-organism-other"));
    assert!(!has(&app, "id:plain >> id:reads-reference-picker"));
    for (id, words) in [
        ("plain", "Other…"),
        (
            "plain",
            "It picks the reference: GENCODE 50 for human, M39 for mouse.",
        ),
        ("list", "Choose a reference"),
        ("list", "Zebrafish"),
        ("list", "Danio rerio · Ensembl 116 (GRCz11)"),
        ("list", "Rat"),
        ("list", "Rattus norvegicus · Ensembl 116 (GRCr8)"),
        ("list", "Use Your Own Files…"),
        ("own-files", "Your own reference"),
        ("own-files", BULK_FILES),
        ("own-files", "Choose Genome FASTA…"),
        ("own-files", "Choose Transcript FASTA…"),
        ("own-files", "transcripts.fa"),
        ("own-files", "Choose GTF Annotation…"),
        ("own-files", "annotation.gtf"),
        ("own-files", "Use These Files"),
        ("checking", "Checking the files…"),
        (
            "cell-files",
            "Single-cell counting needs a genome FASTA and a GTF annotation so it can count introns.",
        ),
        ("fish", "Reference · Danio rerio"),
        ("own", "Reference · Tiny reference"),
    ] {
        assert!(
            has(&app, &format!("id:{id} >> text:{words}")),
            "{id}: {words}"
        );
    }
    // Human and mouse stay pills, not rows in the list.
    assert!(!has(&app, "id:list >> text:/· GENCODE/"));
    // Single-cell's form is as before: no transcript FASTA.
    assert!(!has(&app, "id:cell-files >> text:Choose Transcript FASTA…"));
    assert!(!has(&app, &format!("id:cell-files >> text:{BULK_FILES}")));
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
            "Tiny reference · Your files: Sandhill copies the transcripts and the annotation, 1.2 MB, into its reference folder and checks them.",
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
fn the_header_and_lines_name_every_reference_as_single_cell_does() {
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
    assert_eq!(words::reference_title(&own), "Tiny reference · Your files");
    assert_eq!(
        words::reference_ready(&own, None, "2026-11-28"),
        "Your reference Tiny reference: ready (smaller index)."
    );
    assert_eq!(
        words::reference_fetched(&own),
        "Your reference Tiny reference: copied and checked."
    );
    // Single-cell's own files read the same way.
    let mut cells = own_reference();
    cells.index = ReadsIndex::SingleCell;
    assert_eq!(
        words::reference_ready(&cells, None, "2026-11-28"),
        "Your reference Tiny reference: ready (single-cell index)."
    );
    let mut analysis = GuidedAnalysis {
        figure_colours: None,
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
    let facts = |a: &GuidedAnalysis| super::super::header_facts(a);
    assert_eq!(facts(&analysis).as_deref(), Some("Danio rerio · 6 samples"));
    analysis.reads.as_mut().unwrap().reference = Some(used);
    assert_eq!(
        facts(&analysis).as_deref(),
        Some("Zebrafish, Ensembl 116 · 6 samples")
    );
    let reads = analysis.reads.as_mut().unwrap();
    reads.selection = own_selection();
    reads.reference = None;
    assert_eq!(
        facts(&analysis).as_deref(),
        Some("Tiny reference · 12 samples")
    );
    analysis.reads.as_mut().unwrap().reference = Some(own);
    assert_eq!(
        facts(&analysis).as_deref(),
        Some("Tiny reference, SHA-256 0123456789ab · 12 samples")
    );
}

// ---- Download on This Mac and Send: single-cell's transfer -----------------------

fn send_review(received: u64) -> SendReview {
    let mut gencode = plan(128 * GIB, 32, ReadsIndex::Full).reference.reference;
    gencode.folder = "/home/someone/.sandhill/references/human-50/full-salmon-2.12.0".into();
    let mut local = gencode.clone();
    local.folder = "/Users/someone/.sandhill/references/human-50/full-salmon-2.12.0".into();
    let genome = "GRCh38.primary_assembly.genome.fa.gz";
    SendReview {
        server: ReadsReferenceSend {
            reference: gencode,
            barcode_kits: Vec::new(),
            files: vec![ReadsReferenceSendFile {
                name: genome.into(),
                bytes: 1_157_912_228,
                received,
                ready: false,
            }],
            space: ReadsSpace {
                path: "/home".into(),
                purposes: Vec::new(),
                free_bytes: 400_000_000_000,
                reserve_bytes: 20_000_000_000,
                needed_bytes: 1_157_912_228 - received,
                enough: true,
            },
            pipeline: false,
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
        sources: vec![genome.into()],
    }
}

/// A server that couldn't reach GENCODE, as the background program says.
fn offline() -> ReadsRunState {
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
}

fn sending(transfer: Transfer) -> ReadsGuide {
    ReadsGuide {
        reference_transfer: Some(transfer),
        ..with_state(offline())
    }
}

#[component]
fn Send() -> impl IntoElement {
    let mut short = send_review(0);
    short.server.space.enough = false;
    let mut have = send_review(0);
    have.mac.download_bytes = 0;
    view()
        .child(count_drawing(
            "offline",
            &with_state(offline()),
            false,
            false,
        ))
        .child(count_drawing(
            "send-review",
            &sending(Transfer::Review(Box::new(send_review(400_000_000)))),
            false,
            false,
        ))
        .child(count_drawing(
            "send-short",
            &sending(Transfer::Review(Box::new(short))),
            false,
            false,
        ))
        .child(count_drawing(
            "sending",
            &sending(Transfer::Sending {
                received: 640_000_000,
                bytes: 1_157_912_228,
                stopping: false,
            }),
            false,
            false,
        ))
        .child(count_drawing(
            "sent",
            &sending(Transfer::Ready),
            false,
            false,
        ))
        .child(count_drawing(
            "send-stopped",
            &sending(Transfer::Stopped(
                "Sending stopped. You can pick up from the last part the server received.",
            )),
            false,
            false,
        ))
        .child(count_drawing(
            "send-have",
            &sending(Transfer::Review(Box::new(have))),
            false,
            false,
        ))
        .child(count_drawing(
            "mac-failed",
            &sending(Transfer::MacFailed(Box::new(mac_refused()))),
            false,
            false,
        ))
}

/// This Mac's download refused too, as its job ends.
fn mac_refused() -> MacFailed {
    let mut mac = send_review(0).mac;
    mac.files = vec![sandhill_proto::ReadsReferenceFile {
        name: "GRCh38.primary_assembly.genome.fa.gz".into(),
        url: "https://ftp.ebi.ac.uk/pub/databases/gencode/Gencode_human/release_50/GRCh38.primary_assembly.genome.fa.gz".into(),
        md5: "0".repeat(32),
        bytes: 845_635_028,
        ready: false,
        sha256: None,
        role: None,
        input: None,
    }];
    let output = "Checking the published reference files.\n\
        Couldn't download GRCh38.primary_assembly.genome.fa.gz from GENCODE\n\n\
        Caused by:\n    0: Sandhill couldn't connect to ftp.ebi.ac.uk after 3 tries\n    \
        1: io: Connection refused (os error 61)\n\
        Error: Sandhill couldn't connect to ftp.ebi.ac.uk after 3 tries while downloading GRCh38.primary_assembly.genome.fa.gz. The connection was refused.\n";
    MacFailed::new(output, &mac, "/Users/someone")
}

#[test]
fn a_failed_mac_download_names_its_sentence_the_site_and_the_folder() {
    let failed = mac_refused();
    assert_eq!(
        failed.sentence,
        "Sandhill couldn't connect to ftp.ebi.ac.uk after 3 tries while downloading GRCh38.primary_assembly.genome.fa.gz. The connection was refused."
    );
    assert_eq!(failed.host, "ftp.ebi.ac.uk");
    assert_eq!(
        failed.folder,
        "/Users/someone/.sandhill/references/human-50/sources"
    );
    assert_eq!(failed.shown, "~/.sandhill/references/human-50/sources");
    // The site comes from the files' addresses, whatever the error says.
    let mut mac = send_review(0).mac;
    mac.files = mac_refused_files("https://ftp.ensembl.org/pub/release-116/x.gtf.gz");
    let other = MacFailed::new("Error: Couldn't reach proxy.example\n", &mac, "/home/x");
    assert_eq!(other.host, "ftp.ensembl.org");
    assert_eq!(other.sentence, "Couldn't reach proxy.example");
    assert_eq!(
        other.shown,
        "/Users/someone/.sandhill/references/human-50/sources"
    );
}

fn mac_refused_files(url: &str) -> Vec<sandhill_proto::ReadsReferenceFile> {
    vec![sandhill_proto::ReadsReferenceFile {
        name: "x.gtf.gz".into(),
        url: url.into(),
        md5: String::new(),
        bytes: 1,
        ready: false,
        sha256: None,
        role: None,
        input: None,
    }]
}

#[test]
fn download_on_this_mac_and_send_is_single_cells_transfer() {
    let mut app = headless::<Send>(6000.0);
    app.wait_for_within("id:offline >> text:Count the reads", LIMIT)
        .unwrap();
    // The failure offers it on a server; it opens the transfer in place.
    assert!(has(&app, "id:offline >> id:reads-send"));
    assert!(!has(&app, "id:offline >> id:reads-reference-transfer"));
    for id in [
        "send-review",
        "send-short",
        "sending",
        "sent",
        "send-stopped",
        "send-have",
        "mac-failed",
    ] {
        assert!(has(
            &app,
            &format!("id:{id} >> id:reads-reference-transfer")
        ));
    }
    for (id, words) in [
        ("offline", "Download on This Mac and Send"),
        ("send-review", "This Mac · 1.2 GB to download · 412 GB free"),
        (
            "send-review",
            "lab-server · 758 MB left to send · 400 GB free",
        ),
        (
            "send-review",
            "GRCh38.primary_assembly.genome.fa.gz · 1.2 GB",
        ),
        ("send-review", "Download and Send"),
        (
            "send-short",
            "lab-server needs more free space to receive the files.",
        ),
        ("send-short", "Choose Another Folder…"),
        ("sending", "Sending to lab-server · 640 MB of 1.2 GB"),
        ("sending", "Stop Sending"),
        (
            "sent",
            "lab-server checked the files against their pinned checksums. Continue Counting uses them.",
        ),
        ("sent", "Continue Counting"),
        ("send-have", "This Mac has the checked files · 412 GB free"),
        ("send-have", "Send Files"),
        (
            "send-stopped",
            "Sending stopped. You can pick up from the last part the server received.",
        ),
        ("mac-failed", "This Mac couldn’t download the files."),
        (
            "mac-failed",
            "Sandhill couldn't connect to ftp.ebi.ac.uk after 3 tries while downloading GRCh38.primary_assembly.genome.fa.gz. The connection was refused.",
        ),
        (
            "mac-failed",
            "When neither device can reach ftp.ebi.ac.uk, the site may be turning connections away for now. Try again later or from another network, or download the files another way and put them in this Mac’s reference folder (~/.sandhill/references/human-50/sources): Sandhill reuses files whose sizes and checksums match.",
        ),
        ("mac-failed", "Try Again"),
    ] {
        assert!(
            has(&app, &format!("id:{id} >> text:{words}")),
            "{id}: {words}"
        );
    }
    // After a stop, Send Again picks up; Try Again stays the failure's.
    assert!(has(&app, "id:send-stopped >> id:reads-send-again"));
    assert!(!has(&app, "id:send-stopped >> text:Try Again"));
    assert!(has(&app, "id:mac-failed >> id:reads-send-reveal"));
    assert!(has(&app, "id:mac-failed >> text:Show in Finder"));
}

#[test]
fn an_older_server_asks_for_an_update_before_sending_for_the_pipeline() {
    let words = "Update Sandhill on lab-server to send the reference for the full pipeline.";
    let mut review = send_review(0).server;
    // RNA-seq with a quick count: the reply is the quick count's, without
    // the switch said back.
    let quick = Ok(review.clone());
    assert_eq!(
        outdated(Sender::Pipeline, &quick, "lab-server").as_deref(),
        Some(words)
    );
    assert_eq!(outdated(Sender::Count, &quick, "lab-server"), None);
    // ATAC-seq has no quick count: the older server refuses as for one.
    let refused = Err("Review and start the count before sending its reference.".to_owned());
    assert_eq!(
        outdated(Sender::Pipeline, &refused, "lab-server").as_deref(),
        Some(words)
    );
    assert_eq!(outdated(Sender::Count, &refused, "lab-server"), None);
    review.pipeline = true;
    assert_eq!(outdated(Sender::Pipeline, &Ok(review), "lab-server"), None);
    let other =
        Err("Stop the pipeline on this server before sending its reference files.".to_owned());
    assert_eq!(outdated(Sender::Pipeline, &other, "lab-server"), None);
}
