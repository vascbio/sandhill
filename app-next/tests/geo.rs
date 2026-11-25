//! Start an Analysis → A study in GEO on nsh's headless driver, against a
//! test-owned sandhilld whose GEO is a local stand-in serving saved copies
//! of NCBI's pages for GSE159851 (`crates/daemon/tests/fixtures/geo`), so
//! nothing is fetched from NCBI: the study is looked up, a sample unticked,
//! the groups named from BioSample, the folder placed in Documents and the
//! analysis created and opened.
//!
//! Skips (with a message) when sandhilld isn't built. A file of its own,
//! so its `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use nsh_core::geometry::{px, size};
use nsh_core::platform::Os;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

macro_rules! fixture {
    ($name:literal) => {
        include_str!(concat!("../../crates/daemon/tests/fixtures/geo/", $name))
    };
}

const COUNTS_FILE: &str = "GSE159851_raw_counts_GRCh38.p13_NCBI.tsv.gz";
const COUNTS_URL: &str = "/geo/rnaseq_counts/GSE159nnn/GSE159851_raw_counts_GRCh38.p13_NCBI.tsv.gz";
const ANNOTATION_URL: &str = "/geo/rnaseq_counts/annot/Human.GRCh38.p13.annot.tsv.gz";
const MATRIX_DIR: &str = "/geo/series/GSE159nnn/GSE159851/matrix/";
const MATRIX: &str = "GSE159851_series_matrix.txt.gz";

fn sandhilld() -> Option<PathBuf> {
    let path = std::env::var_os("SANDHILL_DAEMON")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/debug/sandhilld")
        });
    path.exists().then_some(path)
}

fn gzip(text: &str) -> Vec<u8> {
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(text.as_bytes()).unwrap();
    gz.finish().unwrap()
}

fn send(stream: &mut TcpStream, status: &str, extra: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
}

/// GEO's pages for GSE159851, as the daemon's own GEO tests serve them.
fn serve(mut stream: TcpStream, counts: &[u8], annotation: &[u8], matrix: &[u8]) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut request = String::new();
    if reader.read_line(&mut request).is_err() {
        return;
    }
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).unwrap_or(0) == 0 || header == "\r\n" {
            break;
        }
    }
    let target = request.split_whitespace().nth(1).unwrap_or_default();
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let param = |key: &str| {
        query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find_map(|(k, v)| (k == key).then_some(v))
    };
    let ours = param("acc") == Some("GSE159851");
    match path {
        "/entrez/eutils/efetch.fcgi" if param("db") == Some("biosample") => send(
            &mut stream,
            "200 OK",
            "",
            fixture!("GSE159851.biosample.xml").as_bytes(),
        ),
        "/geo/query/acc.cgi" if ours => send(
            &mut stream,
            "200 OK",
            "",
            fixture!("GSE159851.soft").as_bytes(),
        ),
        "/geo/download/" if ours && param("file") == Some(COUNTS_FILE) => send(
            &mut stream,
            "302 Found",
            &format!("Location: {COUNTS_URL}\r\n"),
            b"",
        ),
        "/geo/download/" if ours && param("file").is_none() => send(
            &mut stream,
            "200 OK",
            "",
            fixture!("GSE159851.html").as_bytes(),
        ),
        COUNTS_URL => send(&mut stream, "200 OK", "", counts),
        ANNOTATION_URL => send(&mut stream, "200 OK", "", annotation),
        MATRIX_DIR => send(
            &mut stream,
            "200 OK",
            "",
            format!("<a href=\"{MATRIX}\">{MATRIX}</a>\n").as_bytes(),
        ),
        p if p == format!("{MATRIX_DIR}{MATRIX}") => send(&mut stream, "200 OK", "", matrix),
        // The study's own files: GEO refuses to list most `suppl` folders.
        _ => send(&mut stream, "404 Not Found", "", b"not in GEO fixtures"),
    }
}

#[test]
fn a_geo_study_becomes_a_guided_analysis() {
    let Some(exe) = sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let counts = gzip(fixture!("GSE159851.counts.tsv"));
        let annotation = gzip(fixture!("Human.GRCh38.p13.annot.tsv"));
        let matrix = gzip(fixture!("GSE159851.matrix.txt"));
        for stream in listener.incoming().flatten() {
            serve(stream, &counts, &annotation, &matrix);
        }
    });

    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let home = root.join("home");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let documents = home.join("Documents");
    std::fs::create_dir_all(&documents).unwrap();
    // R for the Guide's session: this Mac's R, when it has IRkernel, given
    // to the test home as a kernel (nothing is installed).
    let r_has_kernel = std::process::Command::new("Rscript")
        .args([
            "-e",
            "quit(status = !requireNamespace('IRkernel', quietly = TRUE))",
        ])
        .status()
        .is_ok_and(|s| s.success());
    if r_has_kernel {
        let spec = home.join("Library/Jupyter/kernels/ir");
        std::fs::create_dir_all(&spec).unwrap();
        std::fs::write(
            spec.join("kernel.json"),
            r#"{"argv": ["R", "--slave", "-e", "IRkernel::main()", "--args", "{connection_file}"],
  "display_name": "R", "language": "R"}"#,
        )
        .unwrap();
    }
    let mut serve = std::process::Command::new(&exe)
        .arg("--state-dir")
        .arg(&state)
        .arg("serve")
        .env("HOME", &home)
        .env("SANDHILL_GEO_WEB", &origin)
        .env("SANDHILL_GEO_FTP", &origin)
        .env("SANDHILL_GEO_EUTILS", &origin)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    support::wait_for_daemon(&socket, &mut serve);
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        std::env::set_var("SANDHILL_DAEMON", &exe);
        // Today's Sandhill.app open on this Mac must not cover the test's
        // window with "Sandhill is open too" (other_app.rs).
        std::env::set_var("SANDHILL_OTHER_BUNDLE", "dev.sandhill.test.never-running");
        std::env::set_var("SANDHILL_SOCKET", &socket);
        std::env::set_var("SANDHILL_STATE_DIR", &state);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::remove_var("SANDHILL_APPEARANCE");
        std::env::set_var("SANDHILL_MAIN_NORMAL", "1");
    }
    sandhill_next::init().unwrap();

    let mut config = EngineConfig::new(nsh_core::element::Root::of::<sandhill_next::WelcomeApp>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(1400.0), px(1000.0));
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);

    // Start an Analysis → A study in GEO.
    app.wait_for_within("text:This Mac", long).unwrap();
    app.press("text:Start an Analysis").unwrap();
    app.wait_for_within("text:A study in GEO", long).unwrap();
    app.press("text:A study in GEO").unwrap();
    app.wait_for_within("text:Find the study", long).unwrap();
    app.wait_for_gone("text:This Mac isn't connected.", long)
        .unwrap();

    // The number, then Look Up: the study and GEO's ready counts.
    app.type_text("id:geo-query", "gse159851").unwrap();
    app.wait_for_within("id:geo-look-up", long).unwrap();
    app.press("id:geo-look-up").unwrap();
    app.wait_for_within("text:/^Ready counts from GEO: 13 samples/", long)
        .unwrap();
    app.wait_for_within("text:Analyse as single-cell", long)
        .unwrap();
    app.press("id:geo-choose-samples").unwrap();

    // Choose samples: every one kept, the groups named from BioSample with
    // the brain control as the reference.
    app.wait_for_within("text:13 of 13 samples kept for GSE159851.", long)
        .unwrap();
    app.wait_for_within("text:/with brain control \\(reference, /", long)
        .unwrap();
    app.wait_for_within(
        "text:/^Find changed genes compares glioblastoma multiforme/",
        long,
    )
    .unwrap();
    app.press("id:geo-keep-GSM4848463").unwrap();
    app.wait_for_within("text:12 of 13 samples kept for GSE159851.", long)
        .unwrap();
    // Compare's menu lists None and Combine Labels….
    app.press("id:geo-group").unwrap();
    app.wait_for_within("id:geo-group-combine", long).unwrap();
    app.press("id:geo-group-combine").unwrap();
    app.wait_for_within("text:Tick at least two labels to combine.", long)
        .unwrap();
    app.press("id:geo-group").unwrap();
    app.wait_for_within("id:geo-group-source name", long)
        .unwrap();
    app.press("id:geo-group-source name").unwrap();
    app.wait_for_within("text:/with brain control \\(reference, /", long)
        .unwrap();

    // Name and place: Documents at first.
    app.press("id:geo-name-and-place").unwrap();
    app.wait_for_within("text:Name and place", long).unwrap();
    let place = documents.to_string_lossy().into_owned();
    app.wait_for_within("id:geo-parent", long).unwrap();
    assert!(
        app.screen().texts().contains(&place.as_str()),
        "the analysis goes in Documents"
    );
    app.press("id:geo-create").unwrap();

    // Created, with the counts and the sample sheet in data/, and opened.
    let project = documents.join("GSE159851 Blood-brain barrier alterations in human brain");
    let counts = project.join("data/GSE159851_raw_counts.tsv.gz");
    let sheet = project.join("data/GSE159851_samples.tsv");
    for _ in 0..600 {
        if counts.exists() && sheet.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(
        counts.exists(),
        "{} was not written; Documents has {:?}; on screen: {:?}",
        counts.display(),
        std::process::Command::new("find")
            .arg(&documents)
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default(),
        app.screen().texts()
    );
    let sheet = std::fs::read_to_string(&sheet).unwrap();
    assert!(
        !sheet.contains("GSM4848463"),
        "the unticked sample stays out"
    );
    assert!(sheet.contains("GSM4848464"));
    app.wait_for_within(
        "id:project-capsule-GSE159851 Blood-brain barrier alterations in human brain",
        long,
    )
    .unwrap();

    // The Guide opens on Your samples once R has read the counts; with no
    // R kernel reachable from the test home, the rest is skipped.
    app.wait_for_within("text:Your samples", long).unwrap();
    std::thread::sleep(Duration::from_secs(3));
    let no_kernel = app
        .screen()
        .texts()
        .iter()
        .any(|t| t.contains("has no IRkernel") || t.contains("none installed"));
    if no_kernel
        || app
            .wait_for_within("id:quick-keep-all-samples", long)
            .is_err()
    {
        eprintln!(
            "skipping Your samples: no R session ({:?})",
            app.screen().texts()
        );
    } else {
        app.wait_for_within("text:/^12 samples · 3 conditions \\(/", long)
            .unwrap();
        // Levels… from the factor's menu: the reference, then a level moved.
        app.press("id:quick-factor-menu-source name").unwrap();
        app.choose_menu_item("Levels…").unwrap();
        app.wait_for_within("text:Levels of source name", long)
            .unwrap();
        app.wait_for_within("text:Reference", long).unwrap();
        app.press("id:quick-level-reference-1").unwrap();
        app.wait_for_within("id:quick-level-↑-1", long).unwrap();
        app.press("id:quick-sample-panel-done").unwrap();
        app.wait_for_gone("text:Levels of source name", long)
            .unwrap();
        // Keep: unticking a sample asks why, and the summary counts it.
        app.press("id:quick-keep-control_11").unwrap();
        app.wait_for_within("text:Leave out control_11", long)
            .unwrap();
        app.wait_for_within("text:/samples kept$/", long).unwrap();
        app.press("id:quick-sample-panel-done").unwrap();
        // Combine Factors… from + Factor.
        app.press("id:quick-add-factor").unwrap();
        app.choose_menu_item("Combine Factors…").unwrap();
        app.wait_for_within("text:Combine factors", long).unwrap();
        app.press("id:quick-sample-panel-done").unwrap();
    }

    drop(app);
    support::stop_app_daemons(&state);
    let _ = serve.kill();
    let _ = serve.wait();
}
