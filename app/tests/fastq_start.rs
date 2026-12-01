//! Start an Analysis from FASTQ files on the main window's Start page, on
//! nsh's headless driver, against a
//! test-owned sandhilld and a temporary home (Juanjose, 2026-11-27,
//! `docs/design/fastq-bulk-plan.md`): "What do you start from?", Your
//! reads finding the fixture's six samples, Name and place, then the Guide
//! with Your reads and Count the reads. It opens and cancels the review on
//! a device that can count, and checks the refusal on a smaller one.
//!
//! Skips when sandhilld or the test Python kernel is missing. A file of
//! its own, so its `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use nsh_core::geometry::{px, size};
use nsh_core::platform::Os;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use sandhill_proto::{Call, ReadsOptions, ReadsPlan, client::Client};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

/// A saved server that isn't connected: its automatic connection is off.
const SERVER: &str = "lab-gpu";

fn sandhilld() -> Option<PathBuf> {
    let path = std::env::var_os("SANDHILL_DAEMON")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/debug/sandhilld")
        });
    path.exists().then_some(path)
}

/// A text query that matches `s` exactly, slashes and dots included.
fn literal(s: &str) -> String {
    let mut out = String::from("/^");
    for c in s.chars() {
        if "\\.^$|?*+()[]{}/".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out.push_str("$/");
    out
}

fn count_plan(socket: &Path, project: &Path) -> ReadsPlan {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            tokio::time::timeout(Duration::from_secs(30), async {
                let client = Client::connect_unix(socket).await.unwrap();
                client
                    .call(Call::PlanReads {
                        project: project.to_string_lossy().into_owned(),
                        options: ReadsOptions::default(),
                    })
                    .await
                    .unwrap()
            })
            .await
            .expect("the test daemon did not review the count")
        })
}

fn expected_refusal(plan: &ReadsPlan) -> Option<String> {
    if let Some(bytes) = plan
        .memory_bytes
        .filter(|&bytes| bytes < plan.minimum_memory_bytes)
    {
        let gb = (bytes as f64 / (1_u64 << 30) as f64).round() as u64;
        let need = plan.minimum_memory_bytes / 1_000_000_000;
        return Some(format!(
            "text:{}",
            literal(&format!(
                "This Mac has {gb} GB of memory; counting human reads needs {need} GB."
            ))
        ));
    }
    if plan.space.iter().any(|disk| !disk.enough) {
        // A fresh test home keeps its tools, reference, and analysis on
        // the same disk. The Guide gives the measured space and reserve.
        return Some(
            "text:/^This Mac has .+ free; counting needs about .+, and Sandhill keeps .+ free\\.$/"
                .into(),
        );
    }
    if plan.device_cores < plan.minimum_cores {
        return Some(format!(
            "text:{}",
            literal(&format!(
                "This device has {} cores. Counting reads needs at least {}.",
                plan.device_cores, plan.minimum_cores,
            ))
        ));
    }
    None
}

#[test]
fn start_from_fastq_files_and_review_the_count() {
    let Some(exe) = sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    if common::python_with_ipykernel().is_none() {
        return;
    }
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/fixtures/reads/fastq")
        .canonicalize()
        .unwrap();
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let home = root.join("home");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let lab = root.join("lab");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&lab).unwrap();
    // A saved server that isn't connected, for "Count on:"; set-up of R
    // and Python put off. The main window opens on its Start page, on Start
    // an Analysis.
    let app_dir = home.join(".sandhill/app");
    std::fs::create_dir_all(&app_dir).unwrap();
    std::fs::write(
        app_dir.join("gpui.json"),
        serde_json::json!({
            "environmentSetupDeferred": true,
            "serverAutoConnect": {SERVER: false},
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        app_dir.join("servers.json"),
        serde_json::json!([SERVER]).to_string(),
    )
    .unwrap();
    // `ssh` fails at once, so nothing here can reach a real server.
    let ssh = root.join("ssh");
    std::fs::write(
        &ssh,
        "#!/bin/sh\necho 'ssh: Could not resolve hostname (test stand-in)' >&2\nexit 255\n",
    )
    .unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut serve = std::process::Command::new(&exe)
        .arg("--state-dir")
        .arg(&state)
        .arg("serve")
        .env("HOME", &home)
        .envs(common::daemon_env(dir.path(), true))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    support::wait_for_daemon(&socket, &mut serve);
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&dir, &exe, true);
        std::env::set_var("SANDHILL_SOCKET", &socket);
        std::env::set_var("SANDHILL_STATE_DIR", &state);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::remove_var("SANDHILL_APPEARANCE");
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_SSH", &ssh);
    }
    sandhill::init().unwrap();

    let mut config = EngineConfig::new(nsh_core::element::Root::of::<sandhill::App>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(1400.0), px(1000.0));
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);

    app.wait_for_within("text:What do you have?", long).unwrap();
    app.press("id:analysis-own-data").unwrap();
    app.wait_for_within(
        "text:Gene expression across samples, from a count table or from the sequencer’s FASTQ files.",
        long,
    )
    .unwrap();
    app.press("id:analysis-bulk").unwrap();
    app.wait_for_within("text:What do you start from?", long)
        .unwrap();
    app.press("id:analysis-from-fastq").unwrap();
    app.wait_for_within("text:Your reads", long).unwrap();
    // "Count on:" offers this Mac and the saved server; a server that
    // isn't connected says so, with Connect, as GEO's row does.
    app.wait_for_within("text:Count on:", long).unwrap();
    app.wait_for_within(&format!("id:analysis-count-on-{SERVER}"), long)
        .unwrap();
    app.press(&format!("id:analysis-count-on-{SERVER}"))
        .unwrap();
    app.wait_for_within(&format!("text:{SERVER} isn't connected."), long)
        .unwrap();
    app.wait_for_within("text:Connect", long).unwrap();
    app.press(&format!("id:analysis-count-on-{}", sandhill_link::LOCAL))
        .unwrap();
    app.wait_for_gone(&format!("text:{SERVER} isn't connected."), long)
        .unwrap();
    // This Mac, while Sandhill's link to it is still being made as the
    // main window opens, says so too, as GEO's row does.
    app.wait_for_gone("text:This Mac isn't connected.", long)
        .unwrap();
    assert!(app.screen().matches("id:analysis-reads-continue").unwrap());

    // An empty folder: nothing found, said with the endings looked for.
    let empty = lab.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    app.on_pick_paths(vec![empty.clone()]).unwrap();
    app.press("id:analysis-choose-reads").unwrap();
    app.wait_for_within(
        "text:/Sandhill looks for .fastq.gz, .fq.gz, .fastq and .fq.$/",
        long,
    )
    .unwrap();

    // The fixture: six samples, one of them single-end, two lanes in one.
    app.on_pick_paths(vec![fixture.clone()]).unwrap();
    app.press("id:analysis-choose-reads").unwrap();
    app.wait_for_within("text:/^6 samples, single-end and paired-end, /", long)
        .unwrap();
    app.wait_for_within("text:13 FASTQ files.", long).unwrap();

    // Name and place: put it in the test's own folder, not beside the
    // repository's fixture.
    app.press("id:analysis-reads-continue").unwrap();
    app.wait_for_within("text:Name and place", long).unwrap();
    app.on_pick_paths(vec![lab.clone()]).unwrap();
    app.press("id:analysis-change-parent").unwrap();
    app.wait_for_within(&format!("text:{}", literal(&lab.to_string_lossy())), long)
        .unwrap();
    app.press("id:analysis-create").unwrap();
    let made = lab.join("fastq analysis");
    for _ in 0..400 {
        if made.join(".sandhill/analysis.json").exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let record: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(made.join(".sandhill/analysis.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        record["reads"]["selection"]["samples"]
            .as_array()
            .unwrap()
            .len(),
        6
    );
    assert_eq!(record["reads"]["selection"]["organism"], "human");
    assert!(made.join("data/reads.csv").is_file());

    // The Guide: Your reads, Count the reads and Read quality, then the
    // steps that need the counts.
    app.wait_for_within("text:Which R and Python should fastq analysis use?", long)
        .unwrap();
    app.press("id:settings-cancel").unwrap();
    app.wait_for_within("id:guide-header", long).unwrap();
    app.wait_for_within("text:Bulk RNA-seq · human, GENCODE 50 · 6 samples", long)
        .unwrap();
    app.wait_for_within("text:fastq · 13 FASTQ files", long)
        .unwrap();
    app.wait_for_within("text:1 Your reads", long).unwrap();
    app.wait_for_within("text:2 Count the reads", long).unwrap();
    app.wait_for_within("text:3 Read quality", long).unwrap();
    app.wait_for_within("text:4 Your samples", long).unwrap();
    // A new analysis opens on Your reads, where the organism is chosen.
    app.wait_for_within("id:reads-page", long).unwrap();
    app.wait_for_within(
        "text:Some samples have a read 1 and a read 2, and some one file: single-end reads.",
        long,
    )
    .unwrap();
    app.wait_for_within("text:None. You name the groups in Your samples.", long)
        .unwrap();

    // Count the reads: what will happen on this test home, then the
    // review, which only reads; Cancel closes it.
    app.press("id:guided-continue").unwrap();
    app.wait_for_within("id:reads-count-page", long).unwrap();
    app.wait_for_within(
        "text:First, once on this Mac: the tools (sandhill-rnaseq) and the human reference (GENCODE 50), asked before anything installs or downloads.",
        long,
    )
    .unwrap();
    let plan = count_plan(&socket, &made);
    if let Some(refusal) = expected_refusal(&plan) {
        assert!(plan.review.is_none(), "{plan:?}");
        app.wait_for_within(&refusal, long).unwrap();
        assert!(!app.screen().enabled("id:reads-set-up").unwrap());
        assert!(!app.screen().matches("id:reads-review").unwrap());
    } else {
        assert!(plan.review.is_some(), "{:?}", plan.problems);
        app.wait_for_within("text:Run this step to continue.", long)
            .unwrap();
        app.wait_until("Set Up and Count is available", long, |screen| {
            screen.enabled("id:reads-set-up").unwrap_or(false)
        })
        .unwrap();
        app.press("id:reads-set-up").unwrap();
        app.wait_for_within("id:reads-review", long).unwrap();
        app.wait_for_within(
            "text:Count 6 samples on this Mac, after setting up what counting needs.",
            long,
        )
        .unwrap();
        app.wait_for_within(
            "text:/^sandhill-rnaseq, made by Sandhill’s micromamba/",
            long,
        )
        .unwrap();
        app.press("id:reads-review-cancel").unwrap();
        app.wait_for_gone("id:reads-review", long).unwrap();
    }
    // Read quality waits for the counts. Your samples already lets people name groups.
    app.press("id:guided-step-3").unwrap();
    app.wait_for_within("text:Read quality shows once the reads are counted.", long)
        .unwrap();
    app.wait_for_within("text:Finish the earlier steps first.", long)
        .unwrap();
    app.press("id:guided-step-4").unwrap();
    app.wait_for_within(
        "text:Its checks on the counts wait for the counts. You can name the groups now.",
        long,
    )
    .unwrap();
    app.wait_for_within("text:Waiting for the counts.", long)
        .unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
