//! Start an Analysis → A study in GEO in Welcome (where Sandhill starts
//! again since stage 2 of `docs/design/done/welcome-back-plan.md`), on nsh's
//! headless driver, against a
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
    let Some(exe) = support::sandhilld() else {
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
    // Set-up of R and Python put off, as the other Start tests do: a first
    // start would otherwise open Welcome on that set-up once This Mac's R
    // and Python are read, and on a machine where none is found (the Mac
    // app's GitHub runner) it took Welcome before Start an Analysis showed.
    let app_dir = home.join(".sandhill/app");
    std::fs::create_dir_all(&app_dir).unwrap();
    std::fs::write(
        app_dir.join("gpui.json"),
        r#"{"environmentSetupDeferred":true}"#,
    )
    .unwrap();
    // R for the Guide's session: this Mac's R, when it has IRkernel, given
    // to the test home as a kernel (nothing is installed).
    let r = support::interpreter_probe(
        "Rscript",
        &[
            "--vanilla",
            "-e",
            "if (!requireNamespace('IRkernel', quietly = TRUE)) quit(status = 1); cat(file.path(R.home('bin'), 'R'))",
        ],
        &home,
    )
    .filter(|output| output.status.success())
    .map(|output| PathBuf::from(std::str::from_utf8(&output.stdout).unwrap().trim()));
    if let Some(r) = &r {
        assert!(r.is_file(), "R is missing at {}", r.display());
        let spec = home.join("jupyter/kernels/ir");
        std::fs::create_dir_all(&spec).unwrap();
        std::fs::write(
            spec.join("kernel.json"),
            serde_json::json!({
                "argv": [r, "--vanilla", "--slave", "-e", "IRkernel::main()", "--args", "{connection_file}"],
                "display_name": "R",
                "language": "R"
            })
            .to_string(),
        )
        .unwrap();
    }
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("JUPYTER_PATH", home.join("jupyter"))
            .env("SANDHILL_GEO_WEB", &origin)
            .env("SANDHILL_GEO_FTP", &origin)
            .env("SANDHILL_GEO_EUTILS", &origin)
            .envs(common::daemon_env(dir.path(), false))
            .stdin(Stdio::null())
            .stderr(Stdio::null()),
        &socket,
    );
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&dir, &exe, &state, false);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::remove_var("SANDHILL_APPEARANCE");
    }
    sandhill::init().unwrap();

    let config = support::app_config(1400.0, 1000.0);
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);

    // Welcome's Start an Analysis → A study in GEO.
    app.wait_for_within("id:welcome-sidebar", long).unwrap();
    app.press("id:page-analysis").unwrap();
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

    // The Guide opens on Your samples. The table needs the R kernel to read
    // the counts. If R is available, a missing table is a test failure.
    app.wait_for_within("text:Your samples", long).unwrap();
    if r.is_some() {
        // With a kernel to pick, the project's first opening asks which R
        // and Python it uses, in a card over the Guide: Not now, as
        // fastq_start.rs answers it. nsh 0.8.1's test driver pressed the
        // table through the card; 0.9.0's refuses, as a click would land
        // on the card.
        app.wait_for_within(
            "text:Which R and Python should GSE159851 Blood-brain barrier alterations in human brain use?",
            long,
        )
        .unwrap();
        app.press("id:settings-cancel").unwrap();
        app.wait_for_gone("id:settings-card", long).unwrap();
        app.wait_for_within("id:quick-keep-all-samples", long)
            .unwrap();
        // The groups in one line, or the summary when a warning takes
        // that line's place (Q1335).
        app.wait_for_within(
            "text:/^12 samples( in 3 groups: | · 3 conditions \\()/",
            long,
        )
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
    } else {
        eprintln!("skipping the Your samples table: Rscript cannot load IRkernel");
    }

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
