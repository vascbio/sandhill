//! FASTQ phase 2's states without a window, as drawn in
//! `docs/design/ui/fastq-bulk/screens-page.html`: the quick check while
//! it reads and when it asks (`c-quick`, `c-paused`, `f-pair`, `f-org`,
//! `r-checked`), each failure with its way forward (`f-mem` to `f-r`),
//! Clean Up asked in its row (`f-clean`) and 11 of 12 counted
//! (`c-done11`).

use super::*;
use sandhill_proto::{
    ReadsAction, ReadsCheckStage, ReadsCheckedSample, ReadsChecksumList, ReadsCleanupItem,
    ReadsCleanupPlan, ReadsFailure, ReadsFailureKind, ReadsQuickCheck,
};

fn failure(
    kind: ReadsFailureKind,
    sample: Option<&str>,
    message: &str,
    advice: &str,
    actions: &[ReadsAction],
) -> ReadsFailure {
    ReadsFailure {
        kind,
        sample: sample.map(str::to_owned),
        file: None,
        message: message.into(),
        advice: advice.into(),
        actions: actions.to_vec(),
    }
}

fn checked(name: &str, percent: f64) -> ReadsCheckedSample {
    ReadsCheckedSample {
        sample: name.into(),
        examined: 1_000_000,
        percent_counted: percent,
        library_type: Some("ISR".into()),
        kit: None,
    }
}

/// Twelve samples, none counted yet, the quick check at `stage`.
fn checking_state(stage: ReadsCheckStage) -> ReadsRunState {
    let mut state = counting(ReadsStage::CountingSamples);
    for s in &mut state.samples {
        *s = progress(&s.name.clone(), ReadsSampleStage::Waiting);
    }
    state.completed_samples = 0;
    state.estimated_remaining_seconds = None;
    state.quick_check.stage = stage;
    state
}

fn low_mapping() -> ReadsFailure {
    failure(
        ReadsFailureKind::LowMapping,
        Some("KO_2"),
        "Only 3% of sample KO_2's reads match the human reference. Is this mouse?",
        "Check the organism in Your reads, leave this sample out, or go on with the selected reference.",
        &[
            ReadsAction::ChangeOrganism,
            ReadsAction::LeaveOut,
            ReadsAction::GoOn,
        ],
    )
}

/// The check asked about KO_2: the drawings' `c-paused` and `r-checked`.
fn paused_state(problem: ReadsFailure) -> ReadsRunState {
    let mut state = checking_state(ReadsCheckStage::Paused);
    state.stage = ReadsStage::Stopped;
    state.message = Some(super::super::check::PAUSED.into());
    state.quick_check.samples = state
        .samples
        .iter()
        .map(|s| checked(&s.name, if s.name == "KO_2" { 3.0 } else { 93.0 }))
        .collect();
    state.quick_check.problems = vec![problem];
    state.quick_check.checksums = vec![ReadsChecksumList {
        file: "/data/run42/MD5.txt".into(),
        matched_files: 24,
        named_files: Some(24),
        selected_files: 24,
    }];
    state
}

#[component]
fn QuickCheck() -> impl IntoElement {
    let mut quick = checking_state(ReadsCheckStage::Checking);
    quick.quick_check.samples = ["WT_1", "WT_2", "WT_3"]
        .iter()
        .map(|n| checked(n, 93.0))
        .collect();
    quick.quick_check.sample = Some("WT_4".into());
    let paused = paused_state(low_mapping());
    let pair = paused_state(failure(
        ReadsFailureKind::PairMismatch,
        Some("KO_2"),
        "KO_2's two files have different numbers of reads, so they aren't a pair.",
        "Choose the right files in Your reads.",
        &[ReadsAction::ChooseFiles, ReadsAction::LeaveOut],
    ));
    // Every sample barely matches: the organism is asked about once.
    let mut org = paused_state(low_mapping());
    org.samples.truncate(3);
    org.quick_check.samples = org.samples.iter().map(|s| checked(&s.name, 3.0)).collect();
    org.quick_check.problems = org
        .samples
        .iter()
        .map(|s| {
            let mut p = low_mapping();
            p.sample = Some(s.name.clone());
            p
        })
        .collect();
    let mut after = counting(ReadsStage::CountingSamples);
    after.quick_check.stage = ReadsCheckStage::Checked;
    after.quick_check.samples = after
        .samples
        .iter()
        .map(|s| checked(&s.name, 93.0))
        .collect();
    view()
        .child(count_drawing("quick", &with_state(quick), false, false))
        .child(count_drawing(
            "paused",
            &with_state(paused.clone()),
            false,
            false,
        ))
        .child(count_drawing("pair", &with_state(pair), false, false))
        .child(count_drawing("org", &with_state(org), false, false))
        .child(count_drawing("after", &with_state(after), false, false))
        .child(reads_drawing(
            "checked",
            &run42(),
            &with_state(paused),
            false,
        ))
        .child(reads_drawing(
            "left-out",
            &run42(),
            &left_out_guide(),
            false,
        ))
        .child(reads_drawing(
            "before-check",
            &run42(),
            &with_state(ReadsRunState {
                quick_check: ReadsQuickCheck {
                    checksums: vec![ReadsChecksumList {
                        file: "/data/run42/MD5.txt".into(),
                        matched_files: 0,
                        named_files: Some(24),
                        selected_files: 24,
                    }],
                    ..Default::default()
                },
                ..Default::default()
            }),
            false,
        ))
}

/// KO_2 left out with Don't Count: counting went on without it.
fn left_out_guide() -> ReadsGuide {
    let mut state = counting(ReadsStage::CountingSamples);
    state.samples.retain(|s| s.name != "KO_2");
    state.quick_check.stage = ReadsCheckStage::Checked;
    state.left_out = vec![sandhill_proto::GuidedLeftOut {
        sample: "KO_2".into(),
        reason: "Only 3% of sample KO_2's reads match the human reference. Is this mouse?".into(),
    }];
    with_state(state)
}

#[test]
fn the_quick_check_reads_first_then_asks_about_a_sample() {
    let mut app = headless::<QuickCheck>(12000.0);
    app.wait_for_within("id:quick >> text:Count the reads", LIMIT)
        .unwrap();
    for (id, words) in [
        ("quick", "Checking the first million reads: sample 4 of 12"),
        (
            "quick",
            "About a minute a sample. Before the long run, it catches pairs that don’t match, files cut short and the wrong organism.",
        ),
        (
            "quick",
            "Human reference GENCODE 50: ready, built today (full index).",
        ),
        ("quick", "Checked"),
        ("quick", "Checking"),
        ("quick", "Waiting"),
        (
            "paused",
            "Stopped after the quick check, before the long run.",
        ),
        (
            "paused",
            "Only 3% of sample KO_2’s reads match the human reference. Is this mouse?",
        ),
        ("paused", "Don’t Count KO_2"),
        ("paused", "Go On"),
        (
            "paused",
            "If every sample is mouse, choose Mouse in Your reads; Sandhill then gets the mouse reference.",
        ),
        ("paused", "Stopped after the quick check: KO_2 needs you."),
        (
            "pair",
            "KO_2’s two files have different numbers of reads, so they aren’t a pair.",
        ),
        ("pair", "Choose the Files in Your Reads"),
        ("org", "Only 3% of the reads match the human reference."),
        ("org", "Change the Organism…"),
        (
            "org",
            "Stopped after the quick check: the reads may not be human.",
        ),
        (
            "after",
            "Quick check: every sample looks right. The details are in Your reads.",
        ),
    ] {
        assert!(
            has(&app, &format!("id:{id} >> text:{words}")),
            "{id}: {words}"
        );
    }
    // The footer while the check reads says so too.
    assert!(has(
        &app,
        "id:quick >> id:guided-footer >> text:Checking the first million reads: sample 4 of 12"
    ));
    // A pause waits for an answer: no Continue Counting, and no Don't
    // Count for a pair (its files are chosen in Your reads).
    assert!(!has(&app, "id:paused >> id:reads-continue"));
    assert!(!has(&app, "id:pair >> text:Don’t Count KO_2"));
    assert!(!has(&app, "id:org >> text:Don’t Count KO_1"));
    // Your reads keeps what the check found.
    for words in [
        "All 24 files match the facility’s checksums (MD5.txt).",
        "Library type: paired-end, stranded (reverse), the same in every sample.",
        "Only 3% of sample KO_2’s reads match the human reference. Is this mouse?",
        "Don’t Count KO_2",
        "All 24 files match MD5.txt.",
        "Done: 11 of 12 samples look right. KO_2 needs you.",
    ] {
        assert!(has(&app, &format!("id:checked >> text:{words}")), "{words}");
    }
    // Left out with Don't Count: set aside, with why.
    assert!(has(
        &app,
        "id:left-out >> text:KO_2 · Only 3% of sample KO_2’s reads match the human reference. Is this mouse?"
    ));
    for words in [
        "MD5.txt is beside the reads: the quick check compares all 24 files with it.",
        "Runs first when you count, once the reference is ready: the first million reads of each sample, about a minute each.",
    ] {
        assert!(
            has(&app, &format!("id:before-check >> text:{words}")),
            "{words}"
        );
    }
}

#[test]
fn the_rail_says_where_the_check_is() {
    let quick = checking_state(ReadsCheckStage::Checking);
    assert_eq!(
        words::rail_line(&quick).as_deref(),
        Some("Checking the reads")
    );
    let paused = paused_state(low_mapping());
    assert_eq!(
        words::rail_line(&paused).as_deref(),
        Some("Stopped after the quick check")
    );
    assert_eq!(
        super::super::check::rail_warning(&paused).as_deref(),
        Some("1 warning: Only 3% of sample KO_2’s reads match the human reference. Is this mouse?")
    );
    // Stop asks plainly while nothing is counted yet.
    assert_eq!(
        words::stop_question(&quick).1,
        "Nothing is counted yet; what was set up is kept."
    );
}

// ---- Failures ---------------------------------------------------------------

fn failed_state(stage: ReadsStage, done: usize, f: ReadsFailure) -> ReadsRunState {
    let mut state = counting(stage);
    let names: Vec<String> = state.samples.iter().map(|s| s.name.clone()).collect();
    for (ix, s) in state.samples.iter_mut().enumerate() {
        *s = progress(
            &names[ix],
            if ix < done {
                ReadsSampleStage::Done
            } else {
                ReadsSampleStage::Waiting
            },
        );
    }
    state.completed_samples = done;
    state.estimated_remaining_seconds = None;
    state.message = Some(f.message.clone());
    state.failures = vec![f];
    state.can_continue = true;
    state
}

fn cut_file() -> ReadsFailure {
    let mut f = failure(
        ReadsFailureKind::DamagedFastq,
        Some("KO_2"),
        "KO_2_S8_R2_001.fastq.gz ends in the middle of a read. It was probably not copied completely.",
        "Check the file against the facility's checksum and copy it again. Then continue counting, or leave this sample out.",
        &[
            ReadsAction::ReplaceFastq,
            ReadsAction::Continue,
            ReadsAction::LeaveOut,
        ],
    );
    f.file = Some("/data/run42/KO_2_S8_R2_001.fastq.gz".into());
    f
}

fn cleanup(asked: bool, state: ReadsRunState) -> ReadsGuide {
    let mut guide = with_state(state);
    guide.cleanup = Some(ReadsCleanupPlan {
        review: Some("clean".into()),
        items: vec![ReadsCleanupItem {
            sample: "KO_1".into(),
            path: "results/reads/work/KO_1".into(),
            bytes: 4_100_000_000,
        }],
        bytes: 4_100_000_000,
        keeps: Vec::new(),
    });
    guide.cleanup_asked = asked;
    guide
}

#[component]
fn Failures() -> impl IntoElement {
    let mem = failed_state(
        ReadsStage::Failed,
        0,
        failure(
            ReadsFailureKind::Memory,
            None,
            "The server ran out of memory while building the index. It has 32 GB; this needs about 30 GB.",
            "Use the smaller index or count on another device.",
            &[ReadsAction::SmallerIndex, ReadsAction::OtherDevice],
        ),
    );
    let mut mem_review = with_state(mem.clone());
    mem_review.reviewing = true;
    mem_review.smaller_index = true;
    mem_review.plan = Some(plan(32 * GIB, 32, ReadsIndex::Small));
    let disk = failed_state(
        ReadsStage::Failed,
        7,
        failure(
            ReadsFailureKind::Disk,
            Some("KO_2"),
            "The disk holding the analysis is full: 2 GB free, the next sample needs about 6 GB.",
            "Free up space, then continue counting.",
            &[ReadsAction::FreeSpace, ReadsAction::Continue],
        ),
    );
    // As the background program gives it: the full disk names the sample
    // it stopped before (`read_progress`'s `space` event).
    let mut cut = failed_state(ReadsStage::CountingSamples, 7, cut_file());
    cut.samples[7].stage = ReadsSampleStage::Failed;
    cut.samples[8].stage = ReadsSampleStage::Counting;
    cut.can_continue = false;
    cut.can_leave_out = true;
    cut.message = None;
    let mut live_leave = with_state(cut.clone());
    live_leave.leave_out_asked = Some("WT_5".into());
    let mut unexplained = counting(ReadsStage::CountingSamples);
    unexplained.samples[7] = progress("KO_2", ReadsSampleStage::Failed);
    unexplained.samples[7].message =
        Some("A compressed FASTQ file ends early or is damaged.".into());
    unexplained.samples[4].stage = ReadsSampleStage::Done;
    unexplained.samples[8].stage = ReadsSampleStage::Counting;
    let tool = failed_state(
        ReadsStage::Failed,
        3,
        failure(
            ReadsFailureKind::MissingTool,
            None,
            "Salmon isn’t where Sandhill installed it.",
            "Check and repair sandhill-rnaseq, then continue counting.",
            &[ReadsAction::RepairTools, ReadsAction::Continue],
        ),
    );
    let net = failed_state(
        ReadsStage::Failed,
        0,
        failure(
            ReadsFailureKind::Network,
            None,
            "This device couldn't reach GENCODE (ftp.ebi.ac.uk).",
            "Check its network connection, or download on this Mac and send the files.",
            &[ReadsAction::TryAgain, ReadsAction::DownloadAndSend],
        ),
    );
    let sum = failed_state(
        ReadsStage::Failed,
        0,
        failure(
            ReadsFailureKind::Checksum,
            None,
            "The download was damaged on the way and was thrown away.",
            "Try the download again.",
            &[ReadsAction::TryAgain],
        ),
    );
    let refdir = failed_state(
        ReadsStage::Failed,
        0,
        failure(
            ReadsFailureKind::ReferenceFolder,
            None,
            "Sandhill can’t write the reference to /home/someone/.sandhill/references on this server: 4.2 GB free; it needs about 20 GB.",
            "Choose a writable reference folder with enough free space and review the count again.",
            &[ReadsAction::ChangeReferenceFolder],
        ),
    );
    let mut restart = failed_state(
        ReadsStage::Stopped,
        7,
        failure(
            ReadsFailureKind::Restarted,
            None,
            "Counting stopped when the server restarted. 7 of 12 samples are done.",
            "Continue counting to pick up where it stopped.",
            &[ReadsAction::Continue],
        ),
    );
    restart.temporary_bytes = 4_100_000_000;
    let mut r = failed_state(
        ReadsStage::Failed,
        12,
        failure(
            ReadsFailureKind::RStopped,
            None,
            "R stopped before this step finished. Nothing already saved was changed.",
            "Run the step again to start R and finish it.",
            &[ReadsAction::Run],
        ),
    );
    r.completed_samples = 12;
    // Eleven of twelve counted: KO_2's file was cut short.
    let mut eleven = failed_state(ReadsStage::Failed, 12, cut_file());
    eleven.samples[7] = progress("KO_2", ReadsSampleStage::Failed);
    eleven.completed_samples = 11;
    eleven.partial = true;
    eleven.elapsed_seconds = 2 * 3600 + 37 * 60;
    eleven.counts = Some("results/reads/gene_counts.tsv".into());
    let mut leave = with_state(eleven.clone());
    leave.leave_out_asked = Some("KO_2".into());
    view()
        .child(count_drawing("mem", &with_state(mem), false, false))
        .child(count_drawing("mem-review", &mem_review, false, false))
        .child(count_drawing("disk", &with_state(disk), false, false))
        .child(count_drawing("cut", &with_state(cut), false, false))
        .child(count_drawing("live-leave", &live_leave, false, false))
        .child(count_drawing(
            "unexplained",
            &with_state(unexplained),
            false,
            false,
        ))
        .child(count_drawing("tool", &with_state(tool), false, false))
        .child(count_drawing("net", &with_state(net.clone()), false, false))
        .child(count_drawing("net-mac", &with_state(net), true, false))
        .child(count_drawing("sum", &with_state(sum), false, false))
        .child(count_drawing("refdir", &with_state(refdir), false, false))
        .child(count_drawing(
            "restart",
            &cleanup(false, restart.clone()),
            false,
            false,
        ))
        .child(count_drawing(
            "clean",
            &cleanup(true, restart),
            false,
            false,
        ))
        .child(count_drawing("r", &with_state(r), false, false))
        .child(count_drawing("eleven", &with_state(eleven), false, true))
        .child(count_drawing("leave", &leave, false, true))
}

#[test]
fn changed_salmon_offers_review_count() {
    use super::super::failures::{Remedy, Resume, run_failure};

    let f = failure(
        ReadsFailureKind::Other,
        None,
        "This count was set up for Salmon 2.12.0. Sandhill now uses Salmon 1.12.1.",
        "Choose Review Count to set up the tools and rebuild the index.",
        &[ReadsAction::Run],
    );
    let state = failed_state(ReadsStage::Failed, 0, f.clone());
    let device = Device {
        label: "This Mac",
        mac: true,
    };
    let failed = run_failure(&f, &state, &device);
    assert_eq!(failed.buttons, [Remedy::Review]);
    assert_eq!(failed.buttons[0].label(), "Review Count");
    assert_eq!(failed.resume, Resume::None);
}

#[test]
fn each_failure_says_what_happened_and_one_way_forward() {
    let mut app = headless::<Failures>(16000.0);
    app.wait_for_within("id:mem >> text:Count the reads", LIMIT)
        .unwrap();
    for (id, words) in [
        ("mem", "Building the index stopped."),
        (
            "mem",
            "The server ran out of memory while building the index. It has 32 GB; this needs about 30 GB.",
        ),
        ("mem", "Use the Smaller Index"),
        (
            "mem",
            "The server ran out of memory while building the index.",
        ),
        ("mem-review", "Set Up and Count"),
        (
            "mem-review",
            "The smaller index (transcripts only): about 4.7 GB, built once in about a minute.",
        ),
        ("disk", "Counting stopped: 7 of 12 samples are done."),
        (
            "disk",
            "The disk holding the analysis is full: 2 GB free, the next sample needs about 6 GB.",
        ),
        ("disk", "Free Up Space"),
        ("disk", "The disk holding the analysis is full."),
        ("disk", "Continue Counting"),
        (
            "cut",
            "KO_2_S8_R2_001.fastq.gz ends in the middle of a read. It was probably not copied completely.",
        ),
        (
            "cut",
            "Check it against the facility’s checksum and copy it again; then Continue Counting counts KO_2 alone.",
        ),
        ("cut", "Leave Out a Sample…"),
        ("live-leave", "Leave out WT_5?"),
        (
            "live-leave",
            "Counting goes on for the other samples. WT_5’s files stay where they are.",
        ),
        ("cut", "Counting the reads · 1h 12m so far · KO_2 failed"),
        ("cut", "Failed"),
        (
            "unexplained",
            "KO_2: A compressed FASTQ file ends early or is damaged.",
        ),
        (
            "unexplained",
            "Counting the reads · 1h 12m so far · KO_2 failed",
        ),
        ("tool", "Counting stopped: 3 of 12 samples are done."),
        ("tool", "Check and Repair"),
        ("tool", "Salmon isn’t where Sandhill installed it."),
        ("net", "Setting up stopped."),
        ("net", "This server couldn’t reach GENCODE (ftp.ebi.ac.uk)."),
        ("net", "Try Again"),
        ("net", "Download on This Mac and Send"),
        ("net", "This server couldn’t reach GENCODE."),
        (
            "net-mac",
            "This Mac couldn’t reach GENCODE (ftp.ebi.ac.uk).",
        ),
        ("sum", "Setting up stopped."),
        (
            "sum",
            "The download was damaged on the way and was thrown away.",
        ),
        ("sum", "The reference download was damaged and thrown away."),
        ("refdir", "Change…"),
        ("refdir", "The reference folder is too small."),
        (
            "restart",
            "Counting stopped when the server restarted. 7 of 12 samples are done.",
        ),
        ("restart", "KO_1 left 4.1 GB of trimmed reads behind."),
        ("restart", "Clean Up"),
        ("restart", "Counting stopped when the server restarted."),
        ("restart", "Continue Counting"),
        ("clean", "Clean up KO_1’s leftovers?"),
        (
            "clean",
            "4.1 GB of trimmed reads in results/reads/work/KO_1 are deleted; your FASTQ files aren’t touched.",
        ),
        (
            "r",
            "R stopped before this step finished. Nothing already saved was changed. Run the step again to start R and finish it.",
        ),
        (
            "r",
            "All 12 samples are counted; running again only adds the transcripts up to genes.",
        ),
        ("r", "R stopped, so this step didn’t finish."),
        ("r", "Count the Reads"),
        (
            "eleven",
            "Counted 11 of 12 samples in 2h 37m. KO_2 failed: one of its files ends in the middle of a read.",
        ),
        (
            "eleven",
            "Check it against the facility’s checksum and copy it again; then Continue Counting counts KO_2 alone. Or leave KO_2 out: the other 11 go on.",
        ),
        ("eleven", "11 of 12 samples counted: KO_2 failed."),
        ("leave", "Leave out KO_2?"),
        (
            "leave",
            "The other 11 samples’ counts are kept; KO_2’s files stay where they are.",
        ),
    ] {
        assert!(
            has(&app, &format!("id:{id} >> text:{words}")),
            "{id}: {words}"
        );
    }
    // The full disk stops the run: no sample block, its way forward.
    assert!(!has(&app, "id:disk >> id:reads-sample-failure"));
    assert!(has(&app, "id:disk >> id:reads-failure-space"));
    // One way forward each, and Continue Counting only where it helps.
    assert!(!has(&app, "id:mem >> id:reads-continue"));
    assert!(!has(&app, "id:net >> id:reads-continue"));
    assert!(!has(&app, "id:net-mac >> id:reads-send"));
    assert!(has(&app, "id:tool >> id:reads-continue"));
    // Clean Up asked in its row: Cancel before the red Clean Up.
    assert!(has(
        &app,
        "id:clean >> id:reads-clean-cancel >> text:Cancel"
    ));
    assert!(has(
        &app,
        "id:clean >> id:reads-clean-confirm >> text:Clean Up"
    ));
    assert!(!has(&app, "id:clean >> id:reads-clean-up"));
    assert!(has(
        &app,
        "id:live-leave >> id:reads-leave-out-ask-confirm >> text:Leave Out"
    ));
    assert!(has(&app, "id:eleven >> id:reads-continue-failed"));
    assert!(has(
        &app,
        "id:leave >> id:reads-leave-out-ask-confirm >> text:Leave Out"
    ));
}

#[test]
fn a_sample_left_out_after_failing_is_no_longer_a_failure() {
    let mut left = failed_state(ReadsStage::Done, 12, cut_file());
    left.samples.remove(7);
    left.completed_samples = 11;
    left.left_out = vec![sandhill_proto::GuidedLeftOut {
        sample: "KO_2".into(),
        reason: "KO_2_S8_R2_001.fastq.gz ends in the middle of a read.".into(),
    }];
    assert!(super::super::failures::of_samples(&left).is_empty());
    assert!(super::super::failures::rail_warning(&left).is_none());
}

#[test]
fn counting_footer_leaves_out_a_failed_sample_even_when_its_row_remains() {
    let mut state = counting(ReadsStage::CountingSamples);
    state.samples[7] = progress("TP53", ReadsSampleStage::Failed);
    state.samples[8] = progress("GAPDH", ReadsSampleStage::Failed);
    state.failures = vec![failure(
        ReadsFailureKind::DamagedFastq,
        Some("TP53"),
        "The file ends in the middle of a read.",
        "",
        &[ReadsAction::LeaveOut],
    )];
    state.left_out = vec![sandhill_proto::GuidedLeftOut {
        sample: "TP53".into(),
        reason: "Damaged file.".into(),
    }];
    assert_eq!(
        super::super::failures::running_footer(&state, "Counting the reads".into()),
        "Counting the reads · GAPDH failed"
    );
}

#[test]
fn a_failed_sample_is_the_count_steps_warning_in_the_rail() {
    let mut eleven = failed_state(ReadsStage::Failed, 12, cut_file());
    eleven.samples[7] = progress("KO_2", ReadsSampleStage::Failed);
    eleven.completed_samples = 11;
    eleven.counts = Some("results/reads/gene_counts.tsv".into());
    let (_, count) = view::rail_summary(&run42(), "/data/run42", Some(&eleven), true);
    assert_eq!(
        count,
        "1 warning: KO_2_S8_R2_001.fastq.gz ends in the middle of a read. It was probably not copied completely"
    );
}

#[test]
fn your_samples_names_the_groups_while_the_reads_are_counted() {
    let running = counting(ReadsStage::CountingSamples);
    assert_eq!(
        words::samples_wait(Some(&running)),
        "Its checks on the counts wait for the counts: Count the reads is on sample 5 of 12. You can name the groups now."
    );
    assert_eq!(
        words::samples_wait(None),
        "Its checks on the counts wait for the counts. You can name the groups now."
    );
    assert_eq!(
        words::symbols_wait(&run42()),
        "They come with the counts, from GENCODE’s annotation: nothing to add."
    );
    let mut fish = run42();
    fish.organism = ReadsOrganism::Other;
    fish.reference = Some(sandhill_proto::ReadsReferenceInput::Ensembl {
        species: "danio_rerio".into(),
    });
    assert_eq!(
        words::symbols_wait(&fish),
        "They come with the counts, from Ensembl’s annotation: nothing to add."
    );
    assert_eq!(words::SAMPLES_WAITING, "Waiting for the counts.");
}

mod every_mix {
    use super::super::super::failures;
    use super::*;
    use proptest::prelude::*;

    const NAMES: [&str; 6] = [
        "TP53_KO_1",
        "TP53_KO_2",
        "GAPDH_WT_1",
        "GAPDH_WT_2",
        "ACTB_1",
        "ACTB_2",
    ];

    fn stage() -> impl Strategy<Value = ReadsSampleStage> {
        prop::sample::select(vec![
            ReadsSampleStage::Waiting,
            ReadsSampleStage::Counting,
            ReadsSampleStage::Done,
            ReadsSampleStage::Failed,
        ])
    }

    fn a_failure() -> impl Strategy<Value = ReadsFailure> {
        (
            prop::sample::select(vec![
                ReadsFailureKind::Disk,
                ReadsFailureKind::DamagedFastq,
                ReadsFailureKind::PairMismatch,
                ReadsFailureKind::Memory,
                ReadsFailureKind::Network,
            ]),
            prop::option::of(prop::sample::select(NAMES.to_vec())),
        )
            .prop_map(|(kind, sample)| {
                failure(
                    kind,
                    sample,
                    "Something went wrong.",
                    "",
                    &[ReadsAction::LeaveOut],
                )
            })
    }

    proptest! {
        /// For every mix of sample states, a sample left out is never shown
        /// as failed (63c72693), and a full disk or a failure shows on the
        /// page at once (d0c4f931): a disk or whole-count failure as the
        /// count's own, a sample's in the footer.
        #[test]
        fn a_left_out_sample_never_shows_as_failed_and_a_failure_shows_at_once(
            stages in prop::collection::vec(stage(), NAMES.len()),
            failures in prop::collection::vec(a_failure(), 0..5),
            left_out in prop::collection::vec(any::<bool>(), NAMES.len()),
            stage in prop::sample::select(vec![ReadsStage::CountingSamples, ReadsStage::Failed]),
        ) {
            let mut state = counting(stage);
            state.samples = NAMES.iter().zip(&stages).map(|(n, s)| progress(n, *s)).collect();
            state.failures = failures.clone();
            let left: Vec<&str> = NAMES
                .iter()
                .zip(&left_out)
                .filter(|(_, l)| **l)
                .map(|(n, _)| *n)
                .collect();
            state.left_out = left
                .iter()
                .map(|n| sandhill_proto::GuidedLeftOut {
                    sample: (*n).into(),
                    reason: "Damaged file.".into(),
                })
                .collect();
            let named = failures::failed_names(&state);
            let footer = failures::running_footer(&state, "Counting the reads".into());

            for name in &left {
                prop_assert!(!named.iter().any(|n| n == name), "{name} named as failed");
            }
            let mut unique = named.clone();
            unique.sort();
            unique.dedup();
            prop_assert_eq!(unique.len(), named.len(), "{:?}", named);

            let done = |name: &str| {
                NAMES.iter().zip(&stages).any(|(n, s)| *n == name && *s == ReadsSampleStage::Done)
            };
            // A sample's failure shows at once, unless it was left out or
            // has counted since.
            let mut shown = false;
            for f in &failures {
                match f.sample.as_deref() {
                    Some(name) if f.kind != ReadsFailureKind::Disk => {
                        if !left.contains(&name) && !done(name) {
                            prop_assert!(named.iter().any(|n| n == name), "{name} hidden");
                            prop_assert!(footer.contains(name), "{name} not in {footer:?}");
                            shown = true;
                        }
                    }
                    // A full disk, or a failure of the whole count, is the
                    // count's own.
                    _ => prop_assert!(failures::of_run(&state).is_some()),
                }
            }
            // So does a row marked failed before its reason comes.
            for (name, s) in NAMES.iter().zip(&stages) {
                if *s == ReadsSampleStage::Failed && !left.contains(name) {
                    prop_assert!(named.iter().any(|n| n == name), "{name} hidden");
                }
            }
            prop_assert_eq!(failures::rail_warning(&state).is_some(), shown);
        }
    }
}
