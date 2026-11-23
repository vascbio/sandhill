//! GEO over local HTTP (real NCBI excerpts), and opt-in real GEO.

mod common;

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use sandhill_proto::client::{Client, ClientError};
use sandhill_proto::{
    CANCELLED_ERROR, Call, GEO_SOURCE_NAME, GEO_SYMBOL_COLUMN, GEO_TITLE_GROUP, GeneIds,
    GeoAvailability, GeoProgress, GeoStage, GeoStudy, GuidedAnalysis, GuidedInput, GuidedInputRole,
    GuidedInputsStatus, GuidedKind, GuidedReportWritten, Known, QuickCard, QuickComparison,
    QuickCutoffs, QuickDeBatch, QuickDeContrast, QuickDeDesign, QuickDeMethod, QuickDeOutput,
    QuickDeSettings, QuickFactor, QuickRequest, QuickResult, QuickSettings, QuickTableKind,
    QuickValues, SessionInfo, TrustedFolder, geo_group_names,
};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::{Child, Command};
use tokio::sync::Notify;
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{sleep, timeout};

const ACCESSION: &str = "GSE159851";
const GENOME: &str = "GRCh38.p13";
const GROUP: &str = "tissue source";
const GBM: &str = "GBM IDH1 wt resection";
const CONTROL: &str = "autopsy";
const BRAIN_CONTROL: &str = "brain control";
const GLIOBLASTOMA: &str = "glioblastoma multiforme";
const METASTASIS: &str = "brain adenocarcinoma metastasis";
const BIOSAMPLE: &str = include_str!("fixtures/geo/GSE159851.biosample.xml");
const READY_BIOSAMPLE_IDS: &str = concat!(
    "SAMN16516688,SAMN16516689,SAMN16516690,SAMN16516691,SAMN16516692,",
    "SAMN16516694,SAMN16516695,SAMN16516696,SAMN16516697,",
    "SAMN16516713,SAMN16516714,SAMN16516718,SAMN16516719",
);
const KEPT_BIOSAMPLE_IDS: &str =
    "SAMN16516689,SAMN16516690,SAMN16516691,SAMN16516695,SAMN16516696,SAMN16516697";
const KEPT: [&str; 6] = [
    "GSM4848463",
    "GSM4848464",
    "GSM4848465",
    "GSM4848469",
    "GSM4848470",
    "GSM4848471",
];
const TITLES: [&str; 6] = [
    "GBM_3",
    "GBM_8",
    "GBM_9",
    "control_11",
    "control_12",
    "control_14",
];
const COUNTS: &str = include_str!("fixtures/geo/GSE159851.counts.tsv");
const ANNOTATION: &str = include_str!("fixtures/geo/Human.GRCh38.p13.annot.tsv");
const COUNTS_FILE: &str = "GSE159851_raw_counts_GRCh38.p13_NCBI.tsv.gz";
const COUNTS_URL: &str = "/geo/rnaseq_counts/GSE159nnn/GSE159851_raw_counts_GRCh38.p13_NCBI.tsv.gz";
const ANNOTATION_URL: &str = "/geo/rnaseq_counts/annot/Human.GRCh38.p13.annot.tsv.gz";
const MATRIX_URL: &str = "/geo/series/GSE159nnn/GSE159851/matrix/GSE159851_series_matrix.txt.gz";

const MOUSE_ACCESSION: &str = "GSE262128";
const MOUSE_GENOME: &str = "GRCm38.p6";
const MOUSE_COUNTS: &str = include_str!("fixtures/geo/GSE262128.counts.tsv");
const MOUSE_COUNTS_URL: &str =
    "/geo/rnaseq_counts/GSE262nnn/GSE262128_raw_counts_GRCm38.p6_NCBI.tsv.gz";
const MOUSE_ANNOTATION: &str = "Mouse.GRCm38.p6.annot.tsv.gz";
const MOUSE_ANNOTATION_URL: &str = "/geo/rnaseq_counts/annot/Mouse.GRCm38.p6.annot.tsv.gz";
const MOUSE_PACKAGE: &str = "org.Mm.eg.db";
const MOUSE_KEPT: [&str; 4] = ["GSM8157994", "GSM8157995", "GSM8157998", "GSM8157999"];
const MOUSE_TITLES: [&str; 4] = [
    "BMDM.treated.with.vehicle.1",
    "BMDM.treated.with.vehicle.2",
    "BMDM.treated.with.resting.platelets.1",
    "BMDM.treated.with.resting.platelets.2",
];

struct Study {
    accession: &'static str,
    dir: &'static str,
    html: &'static str,
    soft: &'static str,
    matrix: Vec<u8>,
}

fn gzip(source: &str) -> Vec<u8> {
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(source.as_bytes()).unwrap();
    gz.finish().unwrap()
}

fn study_fixtures() -> [Study; 4] {
    [
        Study {
            accession: ACCESSION,
            dir: "/geo/series/GSE159nnn/GSE159851/matrix/",
            html: include_str!("fixtures/geo/GSE159851.html"),
            soft: include_str!("fixtures/geo/GSE159851.soft"),
            matrix: gzip(include_str!("fixtures/geo/GSE159851.matrix.txt")),
        },
        Study {
            accession: "GSE2553",
            dir: "/geo/series/GSE2nnn/GSE2553/matrix/",
            html: include_str!("fixtures/geo/GSE2553.html"),
            soft: include_str!("fixtures/geo/GSE2553.soft"),
            matrix: gzip(include_str!("fixtures/geo/GSE2553.matrix.txt")),
        },
        Study {
            accession: "GSE10143",
            dir: "/geo/series/GSE10nnn/GSE10143/matrix/",
            html: include_str!("fixtures/geo/GSE10143.html"),
            soft: include_str!("fixtures/geo/GSE10143.soft"),
            matrix: gzip(include_str!("fixtures/geo/GSE10143.matrix.txt")),
        },
        Study {
            accession: MOUSE_ACCESSION,
            dir: "/geo/series/GSE262nnn/GSE262128/matrix/",
            html: include_str!("fixtures/geo/GSE262128.mock-listing.html"),
            soft: include_str!("fixtures/geo/GSE262128.soft"),
            matrix: gzip(include_str!("fixtures/geo/GSE262128.matrix.txt")),
        },
    ]
}

#[derive(Clone, Copy)]
enum AnnotationTransfer {
    Complete,
    Hold,
    Truncate,
}

struct MockData {
    studies: [Study; 4],
    counts: Vec<u8>,
    counts_refusals: AtomicUsize,
    mouse_counts: Vec<u8>,
    annotation: Vec<u8>,
    transfer: AnnotationTransfer,
    annotation_requested: AtomicBool,
    mouse_annotation_ftp_requested: AtomicBool,
    mouse_annotation_web_requested: AtomicBool,
    biosample_unavailable: AtomicBool,
    biosample_requests: Mutex<Vec<String>>,
    release: Notify,
}

struct MockGeo {
    origin: String,
    data: Arc<MockData>,
    task: JoinHandle<()>,
}

impl MockGeo {
    async fn start(transfer: AnnotationTransfer) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let data = Arc::new(MockData {
            studies: study_fixtures(),
            counts: gzip(COUNTS),
            counts_refusals: AtomicUsize::new(0),
            mouse_counts: gzip(MOUSE_COUNTS),
            annotation: gzip(ANNOTATION),
            transfer,
            annotation_requested: AtomicBool::new(false),
            mouse_annotation_ftp_requested: AtomicBool::new(false),
            mouse_annotation_web_requested: AtomicBool::new(false),
            biosample_unavailable: AtomicBool::new(false),
            biosample_requests: Mutex::new(Vec::new()),
            release: Notify::new(),
        });
        let routes = data.clone();
        let task = tokio::spawn(async move {
            let mut connections = JoinSet::new();
            loop {
                tokio::select! {
                    accepted = listener.accept() => {
                        let (stream, _) = accepted.unwrap();
                        let routes = routes.clone();
                        connections.spawn(async move { serve(stream, &routes).await });
                    }
                    completed = connections.join_next(), if !connections.is_empty() => {
                        // GEO only needs the first counts line during lookup, and can close
                        // the connection before the mock finishes sending the rest.
                        if let Some(Err(error)) = completed {
                            panic!("mock HTTP task failed: {error}");
                        }
                    }
                }
            }
        });
        Self { origin, data, task }
    }
}

impl Drop for MockGeo {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn serve(stream: TcpStream, data: &MockData) -> io::Result<()> {
    let mut reader = BufReader::new(stream);
    let mut request = String::new();
    reader.read_line(&mut request).await?;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).await? == 0 || header == "\r\n" {
            break;
        }
    }
    let mut stream = reader.into_inner();
    let mut fields = request.split_whitespace();
    if fields.next() != Some("GET") {
        return send(&mut stream, "405 Method Not Allowed", b"").await;
    }
    let target = fields.next().unwrap_or_default();
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let param = |key| {
        query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find_map(|(k, value)| (k == key).then_some(value))
    };
    let study = data
        .studies
        .iter()
        .find(|study| Some(study.accession) == param("acc"));
    match (path, study) {
        ("/entrez/eutils/efetch.fcgi", _)
            if param("db") == Some("biosample") && param("retmode") == Some("xml") =>
        {
            data.biosample_requests
                .lock()
                .unwrap()
                .push(param("id").unwrap_or_default().to_owned());
            return if data.biosample_unavailable.load(Ordering::Relaxed) {
                send(&mut stream, "503 Service Unavailable", b"").await
            } else {
                send(&mut stream, "200 OK", BIOSAMPLE.as_bytes()).await
            };
        }
        ("/geo/download/", Some(study)) if param("file").is_none() => {
            return send(&mut stream, "200 OK", study.html.as_bytes()).await;
        }
        ("/geo/download/", Some(study))
            if study.accession == ACCESSION
                && param("type") == Some("rnaseq_counts")
                && param("format") == Some("file")
                && param("file") == Some(COUNTS_FILE) =>
        {
            let headers = format!(
                "HTTP/1.1 302 Found\r\nLocation: {COUNTS_URL}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            return stream.write_all(headers.as_bytes()).await;
        }
        ("/geo/query/acc.cgi", Some(study))
            if param("targ") == Some("self")
                && param("form") == Some("text")
                && param("view") == Some("quick") =>
        {
            return send(&mut stream, "200 OK", study.soft.as_bytes()).await;
        }
        (COUNTS_URL, _) => {
            if data
                .counts_refusals
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
                .is_ok()
            {
                return send(&mut stream, "403 Forbidden", b"").await;
            }
            return send(&mut stream, "200 OK", &data.counts).await;
        }
        (MOUSE_COUNTS_URL, _) => return send(&mut stream, "200 OK", &data.mouse_counts).await,
        (MOUSE_ANNOTATION_URL, _) => {
            data.mouse_annotation_ftp_requested
                .store(true, Ordering::Relaxed);
            return send(&mut stream, "403 Forbidden", b"").await;
        }
        ("/geo/download/", _)
            if param("type") == Some("rnaseq_counts")
                && param("format") == Some("file")
                && param("file") == Some(MOUSE_ANNOTATION) =>
        {
            data.mouse_annotation_web_requested
                .store(true, Ordering::Relaxed);
            let body = b"<!doctype html><title>Checking your browser - reCAPTCHA</title>";
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(header.as_bytes()).await?;
            return stream.write_all(body).await;
        }
        (ANNOTATION_URL, _) => {
            data.annotation_requested.store(true, Ordering::Relaxed);
            let payload = &data.annotation;
            headers(&mut stream, "200 OK", payload.len()).await?;
            if matches!(data.transfer, AnnotationTransfer::Complete) {
                return stream.write_all(payload).await;
            }
            let (first, second) = payload.split_at(payload.len() / 2);
            stream.write_all(first).await?;
            if matches!(data.transfer, AnnotationTransfer::Truncate) {
                return stream.shutdown().await;
            }
            data.release.notified().await;
            return stream.write_all(second).await;
        }
        _ => {}
    }
    for study in &data.studies {
        if let Some(file) = path.strip_prefix(study.dir) {
            let matrix = format!("{}_series_matrix.txt.gz", study.accession);
            if file.is_empty() {
                let listing = format!("<a href=\"{matrix}\">{matrix}</a>\n");
                return send(&mut stream, "200 OK", listing.as_bytes()).await;
            }
            if file == matrix {
                return send(&mut stream, "200 OK", &study.matrix).await;
            }
        }
    }
    send(&mut stream, "404 Not Found", b"not in GEO fixtures").await
}

async fn headers(stream: &mut TcpStream, status: &str, len: usize) -> io::Result<()> {
    let header = format!("HTTP/1.1 {status}\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n");
    stream.write_all(header.as_bytes()).await
}

async fn send(stream: &mut TcpStream, status: &str, body: &[u8]) -> io::Result<()> {
    headers(stream, status, body.len()).await?;
    stream.write_all(body).await
}

fn home_command(program: impl AsRef<Path>, home: &Path) -> Command {
    let mut command = Command::new(program.as_ref());
    command
        .current_dir(home)
        .env("HOME", home)
        .env("R_USER", home)
        .env("R_PROFILE_USER", "/dev/null")
        .env("R_ENVIRON_USER", "/dev/null")
        .env("R_USER_CACHE_DIR", home.join("r-cache"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("JUPYTER_DATA_DIR", home.join("jupyter"))
        .env("JUPYTER_PATH", home.join("jupyter"))
        .env("JUPYTER_CONFIG_DIR", home.join("jupyter-config"))
        .env("JUPYTER_RUNTIME_DIR", home.join("jupyter-runtime"));
    command
}

struct TestPlace {
    root: common::TempDir,
    home: PathBuf,
    projects: PathBuf,
}

impl TestPlace {
    fn new() -> Self {
        let root = common::tempdir().unwrap();
        let home = root.path().join("home");
        let projects = root.path().join("projects");
        fs::create_dir(&home).unwrap();
        fs::create_dir(&projects).unwrap();
        Self {
            root,
            home,
            projects,
        }
    }

    async fn start(
        &self,
        mock: Option<&MockGeo>,
        user_libs: Option<&std::ffi::OsStr>,
    ) -> (Child, Client) {
        let state = self.root.path().join("s");
        let mut command = home_command(env!("CARGO_BIN_EXE_sandhilld"), &self.home);
        command.arg("--state-dir").arg(&state).arg("serve");
        if let Some(mock) = mock {
            command
                .env("SANDHILL_GEO_WEB", &mock.origin)
                .env("SANDHILL_GEO_FTP", &mock.origin)
                .env("SANDHILL_GEO_EUTILS", &mock.origin)
                .env("NO_PROXY", "127.0.0.1");
        } else {
            command
                .env_remove("SANDHILL_GEO_WEB")
                .env_remove("SANDHILL_GEO_FTP")
                .env_remove("SANDHILL_GEO_EUTILS");
        }
        if let Some(libs) = user_libs {
            command.env("R_LIBS_USER", libs);
        }
        let mut daemon = command
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let socket = state.join("sandhilld.sock");
        timeout(Duration::from_secs(10), async {
            loop {
                if let Ok(client) = Client::connect_unix(&socket).await {
                    return client;
                }
                assert!(daemon.try_wait().unwrap().is_none(), "sandhilld exited");
                sleep(Duration::from_millis(40)).await;
            }
        })
        .await
        .map(|client| (daemon, client))
        .expect("sandhilld did not start")
    }

    fn create(&self, name: &str, group: Option<&str>, task: &str) -> Call {
        Call::GuidedCreateGeo {
            accession: ACCESSION.into(),
            parent: self.projects.to_string_lossy().into_owned(),
            name: name.into(),
            samples: KEPT.map(str::to_owned).to_vec(),
            group: group.map(str::to_owned),
            task: task.into(),
        }
    }

    fn create_mouse(&self) -> Call {
        Call::GuidedCreateGeo {
            accession: MOUSE_ACCESSION.into(),
            parent: self.projects.to_string_lossy().into_owned(),
            name: "Mouse GEO".into(),
            samples: MOUSE_KEPT.map(str::to_owned).to_vec(),
            group: Some("treatment".into()),
            task: "mouse".into(),
        }
    }
}

async fn lookup(client: &Client, query: &str) -> GeoStudy {
    client
        .call(Call::GeoLookup {
            query: query.into(),
        })
        .await
        .unwrap()
}

async fn record(client: &Client, project: &str) -> GuidedAnalysis {
    client
        .call(Call::GuidedRead {
            project: project.into(),
        })
        .await
        .unwrap()
}

fn input(analysis: &GuidedAnalysis, role: GuidedInputRole) -> &GuidedInput {
    analysis
        .inputs
        .iter()
        .find(|item| item.role == role)
        .unwrap()
}

fn read_gzip(path: impl AsRef<Path>) -> String {
    let mut contents = String::new();
    GzDecoder::new(fs::File::open(path).unwrap())
        .read_to_string(&mut contents)
        .unwrap();
    contents
}

fn sha256(bytes: &[u8]) -> String {
    sandhill_proto::hex(&Sha256::digest(bytes))
}

fn check_download<'a>(
    item: &'a GuidedInput,
    project: &Path,
    source_path: &str,
    original: &[u8],
) -> &'a str {
    let downloaded = item.downloaded.as_ref().unwrap();
    assert_eq!(downloaded.accession, ACCESSION);
    assert_eq!(downloaded.genome, GENOME);
    assert!(item.source.ends_with(source_path), "{}", item.source);
    assert_eq!(downloaded.sha256, sha256(original));
    assert_eq!(
        item.sha256,
        sha256(&fs::read(project.join(&item.file)).unwrap())
    );
    let date = downloaded.date.as_bytes();
    assert_eq!(date.len(), 10, "{}", downloaded.date);
    assert!(date.iter().enumerate().all(|(i, c)| {
        if matches!(i, 4 | 7) {
            *c == b'-'
        } else {
            c.is_ascii_digit()
        }
    }));
    &downloaded.date
}

#[tokio::test]
async fn looks_up_and_creates_a_geo_analysis_with_selected_samples() {
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;

    let study = lookup(
        &client,
        "https://www.ncbi.nlm.nih.gov/geo/query/acc.cgi?acc=GSE159851",
    )
    .await;
    assert_eq!(study.accession, ACCESSION);
    assert!(study.url.contains("acc=GSE159851"), "{}", study.url);
    assert!(study.title.starts_with("Blood-brain barrier alterations"));
    assert_eq!(study.organism, "Homo sapiens");
    assert!(study.summary.starts_with("Brain tumors"));
    assert_eq!(
        study.availability,
        GeoAvailability::Ready {
            genome: GENOME.into()
        }
    );
    let header = COUNTS.lines().next().unwrap();
    assert_eq!(
        study
            .samples
            .iter()
            .map(|s| s.gsm.as_str())
            .collect::<Vec<_>>(),
        header.split('\t').skip(1).collect::<Vec<_>>()
    );
    assert_eq!(study.samples[0].title, "GBM_3");
    assert_eq!(study.samples[0].characteristics[GROUP], GBM);
    assert!(study.labels.iter().any(|label| label == GROUP));
    assert_eq!(study.samples[0].characteristics["Sex"], "male");
    assert_eq!(study.samples[3].characteristics["Sex"], "female");
    assert!(!study.biosample_unavailable);
    assert_suggested_names(&study);
    assert_eq!(
        *mock.data.biosample_requests.lock().unwrap(),
        [READY_BIOSAMPLE_IDS]
    );

    let none = lookup(&client, "gse2553").await;
    assert_eq!(none.accession, "GSE2553");
    assert_eq!(none.title, "NHGRI_Sarcoma_Baird");
    assert_eq!(none.availability, GeoAvailability::NoCounts);
    let superseries = lookup(&client, "GSE10143").await;
    assert_eq!(
        superseries.availability,
        GeoAvailability::SuperSeries {
            parts: ["GSE10140", "GSE10141", "GSE10142"]
                .map(str::to_owned)
                .to_vec(),
        }
    );
    let invalid = client
        .call::<GeoStudy>(Call::GeoLookup {
            query: "GSM4848463".into(),
        })
        .await;
    assert!(
        matches!(&invalid, Err(ClientError::Remote(message)) if message.contains("isn't a GEO study number")),
        "{invalid:?}"
    );
    let missing = client
        .call::<GeoStudy>(Call::GeoLookup {
            query: "GSE999999999".into(),
        })
        .await;
    assert!(
        matches!(missing, Err(ClientError::Remote(_))),
        "{missing:?}"
    );

    let folder: String = client
        .call(place.create("Selected samples", Some(GROUP), "selected"))
        .await
        .unwrap();
    assert_eq!(
        *mock.data.biosample_requests.lock().unwrap(),
        [READY_BIOSAMPLE_IDS, KEPT_BIOSAMPLE_IDS]
    );
    let project = Path::new(&folder);
    assert_eq!(
        project,
        fs::canonicalize(place.projects.join("Selected samples")).unwrap()
    );
    let trusted: Vec<TrustedFolder> = client.call(Call::ListTrustedFolders).await.unwrap();
    assert!(trusted.iter().any(|item| Path::new(&item.path) == project));
    let analysis = record(&client, &folder).await;
    assert_eq!(analysis.kind, GuidedKind::BulkRnaseq);
    assert_eq!(analysis.inputs.len(), 4);
    for item in &analysis.inputs {
        assert!(
            fs::symlink_metadata(project.join(&item.file))
                .unwrap()
                .is_file(),
            "{}",
            item.file
        );
    }
    let status: GuidedInputsStatus = client
        .call(Call::GuidedInputs {
            project: folder.clone(),
        })
        .await
        .unwrap();
    assert!(!status.linked && status.missing.is_empty(), "{status:?}");
    let counts = input(&analysis, GuidedInputRole::Counts);
    let sheet = input(&analysis, GuidedInputRole::SampleSheet);
    let matrix = input(&analysis, GuidedInputRole::SeriesMatrix);
    let annotation = input(&analysis, GuidedInputRole::GeneAnnotation);
    assert_eq!(counts.file, "data/GSE159851_raw_counts.tsv.gz");
    assert_eq!(sheet.file, "data/GSE159851_samples.tsv");
    assert_eq!(matrix.file, "data/GSE159851_series_matrix.txt.gz");
    assert_eq!(annotation.file, "data/Human.GRCh38.p13.annot.tsv.gz");
    assert!(sheet.downloaded.is_none());
    let date = check_download(counts, project, COUNTS_URL, &mock.data.counts);
    assert_ne!(counts.sha256, counts.downloaded.as_ref().unwrap().sha256);
    assert_eq!(
        date,
        check_download(matrix, project, MATRIX_URL, &mock.data.studies[0].matrix)
    );
    assert_eq!(
        date,
        check_download(annotation, project, ANNOTATION_URL, &mock.data.annotation)
    );
    assert_eq!(matrix.sha256, matrix.downloaded.as_ref().unwrap().sha256);
    assert_eq!(
        annotation.sha256,
        annotation.downloaded.as_ref().unwrap().sha256
    );

    let local = read_gzip(project.join(&counts.file));
    let mut rows = local.lines();
    assert_eq!(
        rows.next().unwrap().split('\t').collect::<Vec<_>>(),
        [&["GeneID"][..], &TITLES].concat()
    );
    let columns = KEPT.map(|gsm| header.split('\t').position(|name| name == gsm).unwrap());
    let rows = rows.collect::<Vec<_>>();
    assert_eq!(rows.len(), COUNTS.lines().count() - 1);
    for (output, original) in rows.into_iter().zip(COUNTS.lines().skip(1)) {
        let source = original.split('\t').collect::<Vec<_>>();
        let expected = [
            vec![source[0]],
            columns.map(|column| source[column]).to_vec(),
        ]
        .concat();
        assert_eq!(output.split('\t').collect::<Vec<_>>(), expected);
    }

    let sheet = fs::read_to_string(project.join(&sheet.file)).unwrap();
    let mut lines = sheet.lines();
    let names = lines.next().unwrap().split('\t').collect::<Vec<_>>();
    let gsm = names
        .iter()
        .position(|field| field.eq_ignore_ascii_case("gsm"))
        .unwrap();
    let tissue = names.iter().position(|field| *field == GROUP).unwrap();
    let samples = lines
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .collect::<Vec<_>>();
    assert_eq!(samples.len(), TITLES.len());
    for (i, row) in samples.iter().enumerate() {
        assert_eq!(row[0], TITLES[i]);
        assert_eq!(row[gsm], KEPT[i]);
        assert_eq!(row[tissue], if i < 3 { GBM } else { CONTROL });
    }
    let card: QuickCard = client
        .call(Call::QuickCard {
            project: folder.clone(),
        })
        .await
        .unwrap();
    let assignments = TITLES
        .into_iter()
        .enumerate()
        .map(|(i, name)| {
            (
                name.to_owned(),
                if i < 3 { GBM } else { CONTROL }.to_owned(),
            )
        })
        .collect();
    assert_eq!(
        card.factors,
        Some(Known::told(vec![QuickFactor::from_pairs(
            GROUP.into(),
            assignments
        )]))
    );

    let title_grouped: String = client
        .call(place.create("Grouped by title", Some(GEO_TITLE_GROUP), "title-grouped"))
        .await
        .unwrap();
    let title_analysis = record(&client, &title_grouped).await;
    let title_sheet = fs::read_to_string(
        Path::new(&title_grouped).join(&input(&title_analysis, GuidedInputRole::SampleSheet).file),
    )
    .unwrap();
    assert!(
        title_sheet
            .lines()
            .next()
            .unwrap()
            .ends_with(GEO_TITLE_GROUP)
    );
    assert!(title_sheet.lines().nth(1).unwrap().ends_with("\tGBM"));
    let card: QuickCard = client
        .call(Call::QuickCard {
            project: title_grouped,
        })
        .await
        .unwrap();
    let factor = &card.factors.unwrap().value[0];
    assert_eq!(factor.name, GEO_TITLE_GROUP);
    assert_eq!(factor.levels, ["control", "GBM"]);

    let report: GuidedReportWritten = client
        .call(Call::GuidedReport {
            project: folder.clone(),
            render: false,
        })
        .await
        .unwrap();
    let report = fs::read_to_string(project.join(report.file)).unwrap();
    assert!(report.contains(&format!("Raw counts were downloaded from NCBI GEO ({ACCESSION}, NCBI-generated RNA-seq counts, {GENOME}) on {date}.")), "{report}");
    assert!(report.contains("Gene symbols came from GEO's gene annotation for GRCh38.p13."));
    assert!(analysis.geo_symbol_package.is_none());

    let ungrouped: String = client
        .call(place.create("Ungrouped samples", None, "ungrouped"))
        .await
        .unwrap();
    let card: QuickCard = client
        .call(Call::QuickCard { project: ungrouped })
        .await
        .unwrap();
    assert_eq!(card.factors, Some(Known::told(vec![])));
}

fn assert_suggested_names(study: &GeoStudy) {
    assert_eq!(study.suggested_group.as_deref(), Some(GEO_SOURCE_NAME));
    let names = geo_group_names(&study.samples, GEO_SOURCE_NAME);
    assert_eq!(names.len(), 3);
    assert_eq!(names["human glioblastoma multiforme"], GLIOBLASTOMA);
    assert_eq!(names["human brain control"], BRAIN_CONTROL);
    assert_eq!(names["human brain adenocarcinoma metastasis"], METASTASIS);
}

#[tokio::test]
async fn uses_geo_source_names_when_biosample_is_unavailable() {
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    mock.data
        .biosample_unavailable
        .store(true, Ordering::Relaxed);
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;
    let study = lookup(&client, ACCESSION).await;
    assert!(study.biosample_unavailable);
    assert_eq!(study.samples[0].characteristics["Sex"], "M");
    assert_suggested_names(&study);

    let mut create = place.create(
        "Without BioSample",
        study.suggested_group.as_deref(),
        "fallback",
    );
    let Call::GuidedCreateGeo { samples, .. } = &mut create else {
        unreachable!()
    };
    *samples = study
        .samples
        .iter()
        .map(|sample| sample.gsm.clone())
        .collect();
    let folder: String = client.call(create).await.unwrap();
    let card: QuickCard = client
        .call(Call::QuickCard { project: folder })
        .await
        .unwrap();
    let factor = &card.factors.unwrap().value[0];
    assert_eq!(factor.name, GEO_SOURCE_NAME);
    assert_eq!(factor.levels, [BRAIN_CONTROL, GLIOBLASTOMA, METASTASIS]);
    assert_eq!(
        *mock.data.biosample_requests.lock().unwrap(),
        [READY_BIOSAMPLE_IDS; 2]
    );
}

#[tokio::test]
async fn mouse_geo_creates_an_analysis_when_annotation_is_unavailable() {
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;

    let study = lookup(&client, MOUSE_ACCESSION).await;
    assert_eq!(study.accession, MOUSE_ACCESSION);
    assert_eq!(study.organism, "Mus musculus");
    assert_eq!(
        study.availability,
        GeoAvailability::Ready {
            genome: MOUSE_GENOME.into(),
        }
    );
    assert_eq!(study.suggested_group.as_deref(), Some("treatment"));
    assert!(!study.biosample_unavailable);
    assert!(mock.data.biosample_requests.lock().unwrap().is_empty());
    assert_eq!(
        study
            .samples
            .iter()
            .map(|sample| sample.gsm.as_str())
            .collect::<Vec<_>>(),
        MOUSE_COUNTS
            .lines()
            .next()
            .unwrap()
            .split('\t')
            .skip(1)
            .collect::<Vec<_>>()
    );

    let folder: String = client.call(place.create_mouse()).await.unwrap();
    assert!(
        mock.data
            .mouse_annotation_ftp_requested
            .load(Ordering::Relaxed)
    );
    assert!(
        mock.data
            .mouse_annotation_web_requested
            .load(Ordering::Relaxed)
    );
    let analysis = record(&client, &folder).await;
    assert_eq!(analysis.kind, GuidedKind::BulkRnaseq);
    assert!(analysis.geo_symbol_package.is_none());
    assert_eq!(analysis.inputs.len(), 3);
    assert!(
        !analysis
            .inputs
            .iter()
            .any(|item| item.role == GuidedInputRole::GeneAnnotation)
    );
    let project = Path::new(&folder);
    assert!(!project.join("data").join(MOUSE_ANNOTATION).exists());
    let counts = input(&analysis, GuidedInputRole::Counts);
    let downloaded = counts.downloaded.as_ref().unwrap();
    assert_eq!(downloaded.accession, MOUSE_ACCESSION);
    assert_eq!(downloaded.genome, MOUSE_GENOME);
    assert!(counts.source.ends_with(MOUSE_COUNTS_URL));
    let local = read_gzip(project.join(&counts.file));
    assert_eq!(
        local
            .lines()
            .next()
            .unwrap()
            .split('\t')
            .collect::<Vec<_>>(),
        [&["GeneID"][..], &MOUSE_TITLES].concat()
    );
    assert!(local.lines().any(|row| row == "20671\t1\t4\t1\t6"));
    for role in [GuidedInputRole::SeriesMatrix, GuidedInputRole::SampleSheet] {
        assert!(project.join(&input(&analysis, role).file).is_file());
    }
    let card: QuickCard = client
        .call(Call::QuickCard { project: folder })
        .await
        .unwrap();
    assert_eq!(card.organism.unwrap().value, "mouse");
    assert_eq!(card.factors.unwrap().value[0].name, "treatment");
}

async fn assert_idle_and_clean(client: &Client, place: &TestPlace, task: &str) {
    let progress: Option<GeoProgress> = client
        .call(Call::GeoProgress { task: task.into() })
        .await
        .unwrap();
    assert!(progress.is_none());
    let remnants: Vec<_> = fs::read_dir(&place.projects)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert!(
        remnants.is_empty(),
        "unfinished GEO project files: {remnants:?}"
    );
    let trusted: Vec<TrustedFolder> = client.call(Call::ListTrustedFolders).await.unwrap();
    assert!(trusted.is_empty(), "{trusted:?}");
}

#[tokio::test]
async fn retries_a_refused_download_once_and_names_the_file_if_it_fails() {
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    mock.data.counts_refusals.store(3, Ordering::Relaxed);
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;

    let refused = client
        .call::<String>(place.create("Refused", None, "refused"))
        .await;
    let expected = format!(
        "Sandhill couldn't download {COUNTS_FILE} from GEO (the server answered 403). Try again in a minute."
    );
    assert!(
        matches!(&refused, Err(ClientError::Remote(message)) if message == &expected),
        "{refused:?}"
    );
    assert_eq!(mock.data.counts_refusals.load(Ordering::Relaxed), 1);
    assert_idle_and_clean(&client, &place, "refused").await;

    let folder: String = client
        .call(place.create("Retried", None, "retried"))
        .await
        .unwrap();
    assert_eq!(mock.data.counts_refusals.load(Ordering::Relaxed), 0);
    let analysis = record(&client, &folder).await;
    check_download(
        input(&analysis, GuidedInputRole::Counts),
        Path::new(&folder),
        COUNTS_URL,
        &mock.data.counts,
    );
}

#[tokio::test]
async fn reports_download_bytes_and_cancels_without_leaving_a_project() {
    let mock = MockGeo::start(AnnotationTransfer::Hold).await;
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;
    let task = "cancel";
    let cancel = async {
        loop {
            let progress: Option<GeoProgress> = client
                .call(Call::GeoProgress { task: task.into() })
                .await
                .unwrap();
            if let Some(progress) = progress
                && progress.stage == GeoStage::Annotation
                && progress.done > 0
            {
                let total = mock.data.annotation.len() as u64;
                assert_eq!(progress.total, Some(total));
                assert!(progress.done <= total / 2, "{progress:?}");
                let stopped: bool = client
                    .call(Call::CancelGeo { task: task.into() })
                    .await
                    .unwrap();
                assert!(stopped);
                mock.data.release.notify_one();
                break;
            }
            sleep(Duration::from_millis(20)).await;
        }
    };
    let (result, ()) = timeout(Duration::from_secs(15), async {
        tokio::join!(
            client.call::<String>(place.create("Cancelled", Some(GROUP), task)),
            cancel
        )
    })
    .await
    .expect("never saw partial annotation progress or cancellation did not finish");
    assert!(
        matches!(&result, Err(ClientError::Remote(message)) if message.starts_with(CANCELLED_ERROR)),
        "{result:?}"
    );
    assert_idle_and_clean(&client, &place, task).await;
}

#[tokio::test]
async fn a_truncated_download_fails_and_cleans_up() {
    let mock = MockGeo::start(AnnotationTransfer::Truncate).await;
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;
    let task = "truncated";
    let result = timeout(
        Duration::from_secs(15),
        client.call::<String>(place.create("Truncated", None, task)),
    )
    .await
    .unwrap();
    assert!(mock.data.annotation_requested.load(Ordering::Relaxed));
    assert!(
        matches!(&result, Err(ClientError::Remote(message)) if !message.starts_with(CANCELLED_ERROR)),
        "{result:?}"
    );
    assert_idle_and_clean(&client, &place, task).await;
}

struct RKernel {
    libraries: std::ffi::OsString,
    has_deseq2: bool,
    has_mouse_symbols: bool,
}

/// Reads installed libraries without giving R the real home for profiles,
/// caches or state. Installs nothing and skips if the R runtime is missing.
async fn r_kernel(home: &Path) -> Option<RKernel> {
    let rscript = std::env::var_os("SANDHILL_TEST_RSCRIPT").map_or_else(
        || {
            let brew = PathBuf::from("/opt/homebrew/bin/Rscript");
            if brew.is_file() {
                brew
            } else {
                PathBuf::from("Rscript")
            }
        },
        PathBuf::from,
    );
    let details = home_command(&rscript, home)
        .args([
            "--vanilla",
            "-e",
            "writeLines(c(file.path(R.home('bin'), 'R'), Sys.getenv('R_LIBS_USER')))",
        ])
        .output()
        .await;
    let details = match details {
        Ok(output) => output,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            eprintln!(
                "skipping the GEO R analysis: cannot find {}",
                rscript.display()
            );
            return None;
        }
        Err(error) => panic!("cannot run {}: {error}", rscript.display()),
    };
    assert!(
        details.status.success(),
        "{}",
        String::from_utf8_lossy(&details.stderr)
    );
    let stdout = String::from_utf8(details.stdout).unwrap();
    let mut lines = stdout.lines();
    let r = lines.next().unwrap();
    let real_home = std::env::var_os("HOME").map(PathBuf::from);
    let libraries = std::env::join_paths(std::env::split_paths(lines.next().unwrap_or("")).map(
        |path| {
            if let (Some(real), Ok(relative)) = (&real_home, path.strip_prefix(home)) {
                real.join(relative)
            } else {
                path
            }
        },
    ))
    .unwrap();
    let missing = home_command(&rscript, home)
        .env("R_LIBS_USER", &libraries)
        .args([
            "--vanilla",
            "-e",
            r"cat(Filter(function(p) !requireNamespace(p, quietly = TRUE), commandArgs(trailingOnly = TRUE)), sep = '\n')",
            "IRkernel",
            "jsonlite",
            "DESeq2",
            "AnnotationDbi",
            MOUSE_PACKAGE,
        ])
        .output()
        .await
        .unwrap();
    assert!(
        missing.status.success(),
        "{}",
        String::from_utf8_lossy(&missing.stderr)
    );
    let absent = String::from_utf8(missing.stdout).unwrap();
    let missing_core: Vec<_> = absent
        .lines()
        .filter(|name| matches!(*name, "IRkernel" | "jsonlite"))
        .collect();
    if !missing_core.is_empty() {
        eprintln!(
            "skipping the GEO R analysis: R lacks {}",
            missing_core.join(", ")
        );
        return None;
    }
    let spec = home.join("jupyter/kernels/ir");
    fs::create_dir_all(&spec).unwrap();
    fs::write(spec.join("kernel.json"), serde_json::json!({
        "argv": [r, "--vanilla", "--slave", "-e", "IRkernel::main()", "--args", "{connection_file}"],
        "display_name": "R",
        "language": "R",
    }).to_string()).unwrap();
    Some(RKernel {
        libraries,
        has_deseq2: !absent.lines().any(|name| name == "DESeq2"),
        has_mouse_symbols: !absent
            .lines()
            .any(|name| name == "AnnotationDbi" || name == MOUSE_PACKAGE),
    })
}

#[tokio::test]
async fn geo_counts_go_through_quality_and_changed_genes_with_ncbi_symbols() {
    let place = TestPlace::new();
    let Some(r) = r_kernel(&place.home).await else {
        return;
    };
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    mock.data.counts_refusals.store(1, Ordering::Relaxed);
    let (_daemon, client) = place.start(Some(&mock), Some(&r.libraries)).await;
    let folder: String = client
        .call(place.create("GEO in R", Some(GEO_TITLE_GROUP), "geo-r"))
        .await
        .unwrap();
    check_r_steps(&client, &folder, &r).await;
}

#[tokio::test]
async fn mouse_geo_counts_use_installed_entrez_symbols_and_report_the_package() {
    let place = TestPlace::new();
    let Some(r) = r_kernel(&place.home).await else {
        return;
    };
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    let (_daemon, client) = place.start(Some(&mock), Some(&r.libraries)).await;
    let folder: String = client.call(place.create_mouse()).await.unwrap();
    let analysis = record(&client, &folder).await;
    let counts = input(&analysis, GuidedInputRole::Counts);
    let session: SessionInfo = client
        .call(Call::StartSession {
            kernel: "ir".into(),
            cwd: Some(folder.clone()),
            project: Some(folder.clone()),
        })
        .await
        .unwrap();
    let run = |request| {
        client.call::<QuickResult>(Call::QuickRun {
            session: session.id.clone(),
            project: folder.clone(),
            request,
            guided_step: None,
        })
    };
    let load = |organism: Option<&str>| {
        run(QuickRequest::LoadGeoCounts {
            file: counts.file.clone(),
            annotation: None,
            name: "counts".into(),
            fallback_organism: organism.map(str::to_owned),
        })
    };
    let plain = load(None).await.unwrap();
    assert!(plain.facts["column"].is_null());
    assert!(plain.facts["package"].is_null());
    let table = plain.table.unwrap();
    assert_eq!(table.recognition.kind, QuickTableKind::Counts);
    assert_eq!(table.recognition.gene.as_deref(), Some("GeneID"));
    assert_eq!(table.recognition.gene_ids, Some(GeneIds::Entrez));
    assert_eq!(table.recognition.samples, MOUSE_TITLES);
    assert_eq!(table.columns.len(), MOUSE_TITLES.len() + 1);
    assert!(record(&client, &folder).await.geo_symbol_package.is_none());

    let loaded = load(Some("mouse")).await.unwrap();
    let with_symbols = loaded.table.unwrap();
    let source = record(&client, &folder).await.geo_symbol_package;
    if !r.has_mouse_symbols {
        assert_eq!(with_symbols, table);
        assert!(loaded.facts["column"].is_null());
        assert!(loaded.facts["package"].is_null());
        assert!(source.is_none());
        eprintln!("skipping mouse GEO symbol mapping: R lacks AnnotationDbi or {MOUSE_PACKAGE}");
        return;
    }

    assert_eq!(loaded.facts["column"], GEO_SYMBOL_COLUMN);
    assert_eq!(loaded.facts["package"], MOUSE_PACKAGE);
    assert_eq!(with_symbols.recognition, table.recognition);
    assert_eq!(with_symbols.rows, table.rows);
    assert_eq!(with_symbols.columns[0].name, GEO_SYMBOL_COLUMN);
    assert_eq!(with_symbols.columns[1].name, "GeneID");
    let pairs = run(QuickRequest::Pairs {
        table: "counts".into(),
        key: "GeneID".into(),
        value: GEO_SYMBOL_COLUMN.into(),
    })
    .await
    .unwrap();
    assert!(
        pairs
            .pairs
            .iter()
            .any(|(id, symbol)| id == "20671" && symbol == "Sox17"),
        "the mouse Entrez ID 20671 should map to Sox17"
    );
    assert_eq!(source.as_deref(), Some(MOUSE_PACKAGE));

    let report: GuidedReportWritten = client
        .call(Call::GuidedReport {
            project: folder.clone(),
            render: false,
        })
        .await
        .unwrap();
    let report = fs::read_to_string(Path::new(&folder).join(report.file)).unwrap();
    assert!(report.contains(&format!(
        "Gene symbols were mapped from NCBI Gene IDs using the Bioconductor package `{MOUSE_PACKAGE}`."
    )));
    assert!(!report.contains("Gene symbols came from GEO's gene annotation"));
}

async fn check_r_steps(client: &Client, folder: &str, r: &RKernel) {
    let analysis = record(client, folder).await;
    let session: SessionInfo = client
        .call(Call::StartSession {
            kernel: "ir".into(),
            cwd: Some(folder.to_owned()),
            project: Some(folder.to_owned()),
        })
        .await
        .unwrap();
    let run = |request| {
        client.call::<QuickResult>(Call::QuickRun {
            session: session.id.clone(),
            project: folder.to_owned(),
            request,
            guided_step: None,
        })
    };
    let loaded = run(QuickRequest::LoadGeoCounts {
        file: input(&analysis, GuidedInputRole::Counts).file.clone(),
        annotation: Some(
            input(&analysis, GuidedInputRole::GeneAnnotation)
                .file
                .clone(),
        ),
        name: "counts".into(),
        fallback_organism: None,
    })
    .await
    .unwrap()
    .table
    .unwrap();
    assert_eq!(loaded.recognition.kind, QuickTableKind::Counts);
    assert_eq!(loaded.recognition.samples, TITLES);
    assert_eq!(loaded.columns[0].name, GEO_SYMBOL_COLUMN);
    assert_eq!(loaded.columns[1].name, "GeneID");

    let card: QuickCard = client
        .call(Call::QuickCard {
            project: folder.to_owned(),
        })
        .await
        .unwrap();
    let geo_factors = card.factors.unwrap().value;
    let [tissue] = geo_factors.as_slice() else {
        panic!("{geo_factors:?}")
    };
    let samples = loaded.recognition.samples;
    let quality = run(QuickRequest::Quality {
        table: "counts".into(),
        settings: Box::new(QuickSettings {
            samples: samples.clone(),
            values: Some(QuickValues::Counts),
            groups: tissue.assignments.clone(),
            group_levels: tissue.levels.clone(),
            group_name: Some(tissue.name.clone()),
            ..QuickSettings::default()
        }),
    })
    .await
    .unwrap();
    let libraries = quality.facts["libraries"].as_array().unwrap();
    assert_eq!(libraries.len(), TITLES.len());
    for (readout, sample) in libraries.iter().zip(TITLES) {
        assert_eq!(readout["sample"], sample);
        assert!(readout["millions"].as_f64().unwrap() > 0.0);
    }
    if !r.has_deseq2 {
        eprintln!("skipping GEO changed genes: R lacks DESeq2");
        return;
    }

    let (higher, lower) = match tissue.name.as_str() {
        GEO_TITLE_GROUP => {
            assert_eq!(tissue.levels, ["control", "GBM"]);
            ("GBM", "control")
        }
        GEO_SOURCE_NAME => {
            assert_eq!(tissue.levels, [BRAIN_CONTROL, GLIOBLASTOMA]);
            (GLIOBLASTOMA, BRAIN_CONTROL)
        }
        _ => (GBM, CONTROL),
    };
    let diff = run(QuickRequest::Differential {
        table: "counts".into(),
        settings: Box::new(QuickDeSettings {
            method: QuickDeMethod::Deseq2,
            design: QuickDeDesign {
                formula: format!("~ `{}`", tissue.name),
                factors: vec![tissue.clone()],
                numeric: None,
                combined: None,
            },
            reduced: None,
            batch: QuickDeBatch::None,
            shrink: false,
            quality_weights: false,
            gene: "GeneID".into(),
            label: Some(GEO_SYMBOL_COLUMN.into()),
            samples,
            cutoffs: QuickCutoffs::default(),
            outputs: vec![QuickDeOutput {
                name: "gbm_vs_control".into(),
                comparison: QuickComparison {
                    higher: higher.into(),
                    lower: lower.into(),
                },
                contrast: QuickDeContrast::Levels {
                    factor: tissue.name.clone(),
                    higher: higher.into(),
                    lower: lower.into(),
                    at: vec![],
                },
            }],
            normalized: "normalized".into(),
            directory: "results".into(),
        }),
    })
    .await
    .unwrap();
    let result = diff
        .differential
        .iter()
        .find(|result| result.table.name == "gbm_vs_control")
        .expect("the differential results table");
    assert_eq!(result.label.as_deref(), Some(GEO_SYMBOL_COLUMN));
    assert!(result.table.rows > 0);
    let csv = fs::read_to_string(Path::new(folder).join(&result.table.file)).unwrap();
    assert!(
        csv.lines()
            .any(|row| row.contains("653635") && row.contains("WASH7P")),
        "NCBI's WASH7P symbol was not in the results"
    );
}

#[tokio::test]
async fn live_geo_lookup_and_download() {
    if std::env::var("SANDHILL_GEO_LIVE").as_deref() != Ok("1") {
        eprintln!("skipping live GEO: set SANDHILL_GEO_LIVE=1 to download from NCBI");
        return;
    }
    let place = TestPlace::new();
    let r = r_kernel(&place.home).await;
    let (_daemon, client) = place
        .start(None, r.as_ref().map(|r| r.libraries.as_os_str()))
        .await;
    let study = lookup(&client, ACCESSION).await;
    assert_eq!(
        study.availability,
        GeoAvailability::Ready {
            genome: GENOME.into()
        }
    );
    assert!(!study.biosample_unavailable);
    assert_suggested_names(&study);
    assert!(
        KEPT.iter()
            .all(|gsm| study.samples.iter().any(|sample| sample.gsm == *gsm))
    );
    assert_eq!(
        lookup(&client, "GSE2553").await.availability,
        GeoAvailability::NoCounts
    );
    assert!(matches!(
        lookup(&client, "GSE10143").await.availability,
        GeoAvailability::SuperSeries { .. }
    ));
    let folder: String = client
        .call(place.create("Live GEO", study.suggested_group.as_deref(), "live"))
        .await
        .unwrap();
    let record = record(&client, &folder).await;
    let item = input(&record, GuidedInputRole::Counts);
    assert!(
        item.source.starts_with("https://ftp.ncbi.nlm.nih.gov/"),
        "{}",
        item.source
    );
    let counts = read_gzip(Path::new(&folder).join(&item.file));
    assert_eq!(
        counts.lines().next().unwrap().split('\t').count(),
        KEPT.len() + 1
    );
    assert!(counts.lines().count() > COUNTS.lines().count());
    for role in [
        GuidedInputRole::SeriesMatrix,
        GuidedInputRole::GeneAnnotation,
    ] {
        let downloaded = input(&record, role);
        assert!(
            fs::metadata(Path::new(&folder).join(&downloaded.file))
                .unwrap()
                .len()
                > 0
        );
        assert_eq!(downloaded.downloaded.as_ref().unwrap().genome, GENOME);
    }
    let card: QuickCard = client
        .call(Call::QuickCard {
            project: folder.clone(),
        })
        .await
        .unwrap();
    let factor = &card.factors.as_ref().unwrap().value[0];
    assert_eq!(factor.name, GEO_SOURCE_NAME);
    assert_eq!(factor.levels, [BRAIN_CONTROL, GLIOBLASTOMA]);
    if let Some(r) = r {
        check_r_steps(&client, &folder, &r).await;
    }
}
