use super::*;
use crate::quick::test_common::tempdir;
use sandhill_proto::skips;
use std::io::BufReader;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

pub(in crate::quick::reads) const FIXTURE: &str =
    concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/reads");

#[test]
fn full_salmon_index_has_one_fasta_and_uses_genome_names_for_decoys() {
    let folder = tempdir().unwrap();
    let transcripts = folder.path().join("transcripts.fa");
    let genome = folder.path().join("genome.fa.gz");
    let fasta = folder.path().join("combined.fa");
    let decoys = folder.path().join("decoys.txt");
    fs::write(&transcripts, b">target\nAACCGG").unwrap();
    let mut gzip =
        flate2::write::GzEncoder::new(File::create(&genome).unwrap(), Default::default());
    gzip.write_all(b">chr1 first contig\nACTG\n>chr2\nTGCA")
        .unwrap();
    gzip.finish().unwrap();

    write_decoy_reference(&transcripts, &genome, &fasta, &decoys, &|| Ok(())).unwrap();

    assert_eq!(
        fs::read(fasta).unwrap(),
        b">target\nAACCGG\n>chr1 first contig\nACTG\n>chr2\nTGCA"
    );
    assert_eq!(fs::read(decoys).unwrap(), b"chr1\nchr2\n");
}

pub(super) fn serve(
    requests: usize,
    mut send: impl FnMut(usize, &str, &mut TcpStream) + Send + 'static,
) -> (String, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    listener.set_nonblocking(true).unwrap();
    let thread = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut request = 0;
        while request < requests {
            assert!(
                Instant::now() < deadline,
                "The reference request did not arrive"
            );
            let mut client = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(error)
                        if error.kind() == io::ErrorKind::WouldBlock
                            && Instant::now() < deadline =>
                    {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(error) => {
                        panic!("the expected reference request did not arrive: {error}")
                    }
                }
            };
            client.set_nonblocking(false).unwrap();
            client
                .set_read_timeout(Some(Duration::from_millis(250)))
                .unwrap();
            client
                .set_write_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(&client);
            let mut path = String::new();
            match reader.read_line(&mut path) {
                Ok(0) => continue,
                Ok(_) => {}
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    continue;
                }
                Err(error) => panic!("Could not read reference request: {error}"),
            }
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
            }
            send(
                request,
                path.split_whitespace().nth(1).unwrap(),
                &mut client,
            );
            request += 1;
        }
    });
    (url, thread)
}

fn header(stream: &mut TcpStream, length: usize) {
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
}

fn file_pin(origin: &str, name: &str, data: &[u8]) -> ReadsReferenceFile {
    ReadsReferenceFile {
        name: name.into(),
        url: format!("{origin}/{name}"),
        bytes: data.len() as u64,
        md5: hex(&Md5::digest(data)),
        ready: false,
        sha256: None,
        role: None,
        input: None,
    }
}

fn local_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .proxy(None)
        .timeout_global(Some(Duration::from_secs(5)))
        .build()
        .new_agent()
}

#[test]
fn reference_connection_errors_name_the_download_host_and_file() {
    use ConnectionProblem as Problem;
    use io::ErrorKind as Io;

    let cases = [
        (
            ureq::Error::Io(Io::ConnectionRefused.into()),
            Problem::Refused,
        ),
        (ureq::Error::HostNotFound, Problem::HostNotFound),
        (
            ureq::Error::Io(io::Error::other(
                "failed to lookup address information: Name or service not known",
            )),
            Problem::HostNotFound,
        ),
        (
            ureq::Error::Timeout(ureq::Timeout::Connect),
            Problem::TimedOut,
        ),
        (
            ureq::Error::Io(Io::NetworkUnreachable.into()),
            Problem::Unreachable,
        ),
    ];
    for (error, problem) in cases {
        let file = file_pin(
            "https://ftp.ebi.ac.uk",
            "gencode.v50.annotation.gtf.gz",
            b"",
        );
        let error = download_connection(&file, 1, error.into());
        let connection = error.downcast_ref::<DownloadConnection>().unwrap();
        assert_eq!(connection.problem, problem);
        assert_eq!(connection.host, "ftp.ebi.ac.uk");
        assert_eq!(connection.file, file.name);
    }

    let file = file_pin("https://ftp.ensembl.org", "Homo_sapiens.GRCh38.gtf.gz", b"");
    let timeout = download_connection(&file, 1, io::Error::from(Io::TimedOut).into());
    let connection = timeout.downcast_ref::<DownloadConnection>().unwrap();
    assert_eq!(connection.host, "ftp.ensembl.org");
    assert_eq!(connection.problem, Problem::TimedOut);
    let read_timeout = ureq::Error::Timeout(ureq::Timeout::PerRead).into_io();
    let error = download_connection(&file, 1, read_timeout.into());
    assert_eq!(
        error.downcast_ref::<DownloadConnection>().unwrap().problem,
        Problem::TimedOut
    );

    for error in [
        ureq::Error::StatusCode(403),
        ureq::Error::Io(Io::PermissionDenied.into()),
    ] {
        let error = download_connection(&file, 1, error.into());
        assert!(!error.is::<DownloadConnection>());
    }
}

#[test]
fn the_macs_download_ends_with_its_sentence_not_its_lowest_cause() {
    let file = file_pin(
        "https://ftp.ebi.ac.uk",
        "gencode.v50.chr_patch_hapl_scaff.annotation.gtf.gz",
        b"",
    );
    let refused = download_connection(
        &file,
        3,
        ureq::Error::Io(io::ErrorKind::ConnectionRefused.into()).into(),
    )
    .context(DownloadFailed {
        file: file.name.clone(),
        provider: "GENCODE",
    })
    .context("Couldn't prepare the reference.");
    assert_eq!(
        download_sentence(&refused),
        "Sandhill couldn't connect to ftp.ebi.ac.uk after 3 tries while downloading gencode.v50.chr_patch_hapl_scaff.annotation.gtf.gz. The connection was refused."
    );
    // As the job's last line: the sentence alone, with no list of causes.
    let last = format!(
        "Error: {:?}",
        anyhow::Error::msg(download_sentence(&refused))
    );
    assert_eq!(last.lines().count(), 1);
    assert!(!last.contains("Caused by"));

    let damaged = anyhow::anyhow!(
        "The download for GRCh38.primary_assembly.genome.fa.gz doesn't match Sandhill's pinned checksum. Sandhill discarded it."
    )
    .context(DownloadFailed {
        file: "GRCh38.primary_assembly.genome.fa.gz".into(),
        provider: "GENCODE",
    });
    assert_eq!(
        download_sentence(&damaged),
        "Couldn't download GRCh38.primary_assembly.genome.fa.gz from GENCODE: The download for GRCh38.primary_assembly.genome.fa.gz doesn't match Sandhill's pinned checksum. Sandhill discarded it."
    );
}

#[test]
fn a_refused_reference_connection_can_recover_and_stops_after_three_tries() {
    let file = file_pin(
        "https://ftp.ebi.ac.uk",
        "gencode.v50.annotation.gtf.gz",
        b"",
    );
    for recovers in [true, false] {
        let mut attempts = Vec::new();
        let mut pauses = 0;
        let result = retry_reference_download(
            |attempt| {
                attempts.push(attempt);
                if recovers && attempt == 3 {
                    return Ok(());
                }
                let error = ureq::Error::Io(io::ErrorKind::ConnectionRefused.into());
                Err(download_connection(&file, attempt, error.into()))
            },
            || {
                pauses += 1;
                Ok(())
            },
        );
        assert_eq!(attempts, [1, 2, 3]);
        assert_eq!(pauses, 2);
        if recovers {
            result.unwrap();
        } else {
            let error = result.unwrap_err();
            assert_eq!(
                error.downcast_ref::<DownloadConnection>().unwrap().attempts,
                3
            );
        }
    }
}

#[test]
fn a_failed_pipeline_download_reuses_files_copied_into_its_sources_folder() {
    let temp = tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let selection = ReadsSelection {
        organism: ReadsOrganism::Human,
        samples: Vec::new(),
        sample_sheet: None,
        reference: None,
    };
    let mut sources = pipeline::sources(&root, &selection).unwrap();
    let (_, quick_files) =
        specification(&root, ReadsOrganism::Human, ReadsIndex::Full, "2.12.0").unwrap();
    assert_eq!(quick_files[1], sources.annotation);
    assert_eq!(quick_files[2], sources.genome);
    assert_eq!(sources.release, root.join("human-50"));

    let annotation = fs::read(Path::new(FIXTURE).join("annotation.gtf")).unwrap();
    let fasta = fs::read(Path::new(FIXTURE).join("transcripts.fa")).unwrap();
    sources.annotation = file_pin("invalid url", &sources.annotation.name, &annotation);
    sources.genome = file_pin("invalid url", &sources.genome.name, &fasta);
    let prepare = || pipeline::prepare(&sources, &|| Ok(()), &mut |_| Ok(()));
    assert!(
        prepare()
            .unwrap_err()
            .to_string()
            .contains("Couldn't download")
    );
    assert!(sources.release.join(SOURCE_RECEIPT).is_file());
    assert!(sources.release.join(".build.lock").is_file());
    fs::write(sources.annotation_path(), annotation).unwrap();
    fs::write(sources.genome_path(), fasta).unwrap();
    prepare().unwrap();
}

#[test]
fn a_dropped_connection_retries_from_the_start() {
    let dir = tempdir().unwrap();
    let data = b"the complete reference";
    let (url, server) = serve(2, move |request, _, stream| {
        header(stream, data.len());
        stream
            .write_all(if request == 0 { &data[..5] } else { data })
            .unwrap();
    });
    let pin = file_pin(&url, "file.fa", data);
    let at = dir.path().join("file.fa");
    let mut progress = Vec::new();
    fetch(&local_agent(), &pin, &at, &|| Ok(()), |bytes| {
        progress.push(bytes);
        Ok(())
    })
    .unwrap();
    server.join().unwrap();
    assert_eq!(fs::read(at).unwrap(), data);
    assert_eq!(progress.iter().filter(|&&bytes| bytes == 0).count(), 2);
    assert_eq!(progress.last(), Some(&(data.len() as u64)));
    assert!(!dir.path().join(".file.fa.part").exists());
}

#[test]
fn cancels_while_receiving_and_removes_the_incomplete_file() {
    let dir = tempdir().unwrap();
    let data = vec![b'A'; 512_000];
    let (url, server) = serve(1, {
        let data = data.clone();
        move |_, _, stream| {
            header(stream, data.len());
            for chunk in data.chunks(16_384) {
                if stream.write_all(chunk).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(75));
            }
        }
    });
    let pin = file_pin(&url, "file.fa", &data);
    let stopped = AtomicBool::new(false);
    let mut bytes = 0;
    let at = dir.path().join("file.fa");
    let result = fetch(
        &local_agent(),
        &pin,
        &at,
        &|| {
            ensure!(!stopped.load(Ordering::Relaxed), "cancelled");
            Ok(())
        },
        |done| {
            bytes = done;
            if done > 0 {
                stopped.store(true, Ordering::Relaxed);
            }
            Ok(())
        },
    );
    server.join().unwrap();
    assert!(format!("{:#}", result.unwrap_err()).contains("cancelled"));
    assert!(bytes > 0 && bytes < pin.bytes, "partial download {bytes}");
    assert!(!at.exists());
    assert!(!dir.path().join(".file.fa.part").exists());
}

#[test]
fn rejects_and_discards_a_download_with_the_wrong_checksum() {
    let dir = tempdir().unwrap();
    let data = b"not the checked reference";
    let (url, server) = serve(1, move |_, _, stream| {
        header(stream, data.len());
        stream.write_all(data).unwrap();
    });
    let mut pin = file_pin(&url, "file.fa", data);
    pin.md5 = "00000000000000000000000000000000".into();
    let at = dir.path().join("file.fa");
    let result = fetch(&local_agent(), &pin, &at, &|| Ok(()), |_| Ok(()));
    server.join().unwrap();
    assert!(format!("{:#}", result.unwrap_err()).contains("checksum"));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

pub(in crate::quick::reads) fn tool(name: &str) -> Option<PathBuf> {
    let candidate = std::env::var_os("SANDHILL_READS_TEST_BIN")
        .map(PathBuf::from)
        .map(|folder| folder.join(name))
        .filter(|path| crate::own_env::executable(path));
    candidate.or_else(|| crate::agents::find(name))
}

/// The programs a test runs, or says that it was skipped.
#[track_caller]
pub(in crate::quick::reads) fn tools<const N: usize>(names: [&str; N]) -> Option<[PathBuf; N]> {
    let found = names.map(tool);
    for (name, _) in names.iter().zip(&found).filter(|(_, at)| at.is_none()) {
        skips::test(skips::program(name));
    }
    let found: Option<Vec<_>> = found.into_iter().collect();
    found?.try_into().ok()
}

pub(in crate::quick::reads) fn serve_fixture(root: &Path) -> (ReadsReferencePlan, JoinHandle<()>) {
    let transcript = fs::read(Path::new(FIXTURE).join("transcripts.fa")).unwrap();
    let gtf = fs::read(Path::new(FIXTURE).join("annotation.gtf")).unwrap();
    let (url, server) = serve(2, {
        let data = (transcript.clone(), gtf.clone());
        move |_, path, stream| {
            let bytes = match path {
                "/transcripts.fa" => &data.0,
                "/annotation.gtf" => &data.1,
                _ => panic!("unexpected reference request: {path}"),
            };
            header(stream, bytes.len());
            stream.write_all(bytes).unwrap();
        }
    });
    let mut plan = planned(
        root,
        ReadsOrganism::Human,
        ReadsIndex::Small,
        &super::super::tools::salmon_version(),
    );
    plan.files = vec![
        file_pin(&url, "transcripts.fa", &transcript),
        file_pin(&url, "annotation.gtf", &gtf),
    ];
    (plan, server)
}

#[test]
fn two_analyses_share_one_download_and_index_build() {
    let Some([salmon]) = tools(["salmon"]) else {
        return;
    };
    let dir = tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (plan, server) = serve_fixture(&root);
    let started = std::sync::Barrier::new(2);
    let reports = std::thread::scope(|threads| {
        let build = || {
            started.wait();
            let mut stages = Vec::new();
            let lease = prepare(&plan, &salmon, 2, &|| Ok(()), |update| {
                stages.push(update);
                Ok(())
            })
            .unwrap();
            (lease, stages)
        };
        let first = threads.spawn(build);
        let second = threads.spawn(build);
        [first.join().unwrap(), second.join().unwrap()]
    });
    server.join().unwrap();
    assert_eq!(
        reports
            .iter()
            .flat_map(|(_, stages)| stages)
            .filter(|stage| matches!(stage, Update::Building))
            .count(),
        1
    );
    let index = Path::new(&plan.reference.folder);
    assert!(
        usage_lock(index, false).is_err(),
        "active references cannot be removed"
    );
    assert!(index.join("index").is_dir());
    drop(reports);
    assert!(usage_lock(index, false).is_ok());
}

fn synthetic_annotation() -> String {
    [
        "chr1\tFixture\tgene\t1\t125\t.\t+\t.\tgene_id \"g1\"; gene_name \"First\"; gene_biotype \"protein_coding\";",
        "chr1\tFixture\texon\t1\t32\t.\t+\t.\tgene_id \"g1\"; transcript_id \"t1\"; transcript_version \"2\";",
        "chr1\tFixture\texon\t65\t96\t.\t+\t.\tgene_id \"g1\"; transcript_id \"t1\";",
        "chr2\tFixture\tgene\t1\t125\t.\t-\t.\tgene_id \"g2\"; gene_name \"Second\"; gene_biotype \"rRNA\";",
        "chr2\tFixture\texon\t65\t96\t.\t-\t.\tgene_id \"g2\"; transcript_id \"t2\";",
        "chr2\tFixture\texon\t1\t32\t.\t-\t.\tgene_id \"g2\"; transcript_id \"t2\";",
    ].join("\n")
}

#[test]
fn custom_genome_and_gtf_supply_spliced_transcripts_and_symbols() {
    let dir = tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let genome = root.join("chosen.fa");
    let annotation = root.join("chosen.gtf");
    let a = "ACGAGCAAATCCTTACCATGGTTCAAGCCTTG";
    let b = "TTCACGTTAACCCCAGCTTAACTAAGAAGAGT";
    let genome_text = format!(
        ">chr1\n{a}{}{b}{}\n>chr2\n{}\n",
        "A".repeat(32),
        "G".repeat(32),
        "A".repeat(128)
    );
    fs::write(&genome, &genome_text).unwrap();
    fs::write(&annotation, synthetic_annotation()).unwrap();
    let choice = ReadsReferenceInput::Files {
        name: "Tiny assembly".into(),
        genome: Some(genome.to_string_lossy().into_owned()),
        annotation: annotation.to_string_lossy().into_owned(),
        transcripts: None,
    };
    let checked = inspect_files(&choice, false);
    assert!(checked.problems.is_empty(), "{checked:?}");
    assert_eq!((checked.transcripts, checked.genes), (Some(2), Some(2)));
    let inputs = annotation::Inputs {
        annotation: annotation.clone(),
        genome: Some(genome.clone()),
        transcripts: vec![],
    };
    annotation::prepare(&inputs, Some(&root), &|| Ok(())).unwrap();
    let transcripts = fs::read_to_string(root.join(annotation::TRANSCRIPTS)).unwrap();
    assert_eq!(
        transcripts,
        format!(">t1.2\n{a}{b}\n>t2\n{}\n", "T".repeat(64))
    );
    let map = fs::read_to_string(root.join(annotation::ANNOTATION)).unwrap();
    assert!(map.contains("transcript_id \"t1.2\"; gene_name \"First\";"));
    assert!(map.contains("gene_name \"Second\"; gene_type \"rRNA\";"));

    let Some(salmon) = tool("salmon") else {
        skips::part("the full custom index", skips::program("salmon"));
        return;
    };
    let plan = plan_selection(
        &root.join("references"),
        &ReadsSelection {
            organism: ReadsOrganism::Other,
            reference: Some(choice),
            samples: vec![],
            sample_sheet: None,
        },
        ReadsIndex::Full,
        &super::super::tools::salmon_version(),
    )
    .unwrap();
    assert_eq!(
        plan.copy_bytes,
        checked.files.iter().map(|file| file.bytes).sum::<u64>()
    );
    assert_eq!(plan.download_bytes, 0);
    let lease = prepare(&plan, &salmon, 2, &|| Ok(()), |_| Ok(())).unwrap();
    let installed = Path::new(&plan.reference.folder);
    assert_eq!(
        fs::read_to_string(installed.join("decoys.txt")).unwrap(),
        "chr1\nchr2\n"
    );
    assert!(installed.join("index").is_dir());
    drop(lease);
    let record = root.join("install-record.json");
    set_root(&record, Some(root.join("references").to_str().unwrap())).unwrap();
    let listed = list(&record).unwrap();
    let row = listed
        .entries
        .iter()
        .find(|row| row.reference == plan.reference)
        .unwrap();
    assert_eq!(row.downloads_next_time, 0);
    assert_eq!(row.source_bytes, plan.copy_bytes);
    remove(&record, &plan.reference).unwrap();
    assert_eq!(fs::read_to_string(&genome).unwrap(), genome_text);
    assert_eq!(
        fs::read_to_string(&annotation).unwrap(),
        synthetic_annotation()
    );
    assert!(!installed.exists());
}

#[test]
fn custom_files_explain_missing_names_coordinates_and_versions() {
    let dir = tempdir().unwrap();
    let gtf = dir.path().join("reference.gtf");
    let fasta = dir.path().join("reference.fa");
    fs::write(&gtf, synthetic_annotation()).unwrap();
    let check = |is_genome: bool| {
        inspect_files(
            &ReadsReferenceInput::Files {
                name: "A reference".into(),
                annotation: gtf.to_string_lossy().into_owned(),
                genome: is_genome.then(|| fasta.to_string_lossy().into_owned()),
                transcripts: (!is_genome).then(|| fasta.to_string_lossy().into_owned()),
            },
            false,
        )
        .problems
        .join(" ")
    };
    fs::write(&fasta, format!(">wrong_contig\n{}\n", "G".repeat(128))).unwrap();
    assert!(check(true).contains("chr1, which is missing from the genome FASTA"));
    fs::write(&fasta, format!(">chr1\n{}\n", "G".repeat(64))).unwrap();
    assert!(check(true).contains("ends past the FASTA sequence chr1"));
    fs::write(&fasta, format!(">t1.3\n{}\n", "G".repeat(64))).unwrap();
    assert!(check(false).contains("Transcript t1.3 has a different version"));
    fs::write(&fasta, format!(">unmatched\n{}\n", "G".repeat(64))).unwrap();
    assert!(check(false).contains("unmatched is in the FASTA but missing from the GTF"));
    fs::write(
        &gtf,
        synthetic_annotation().replace("transcript_id \"t1\";", ""),
    )
    .unwrap();
    assert!(check(false).contains("is missing transcript_id"));
}

fn ensembl_file(url: &str, name: &str, bytes: &[u8], role: Role) -> ReadsReferenceFile {
    let mut file = file_pin(url, name, bytes);
    file.md5.clear();
    file.sha256 = Some(hex(&Sha256::digest(bytes)));
    file.role = Some(role);
    file
}

#[test]
fn an_ensembl_release_uses_the_same_download_and_build_lock() {
    let Some([salmon]) = tools(["salmon"]) else {
        return;
    };
    let dir = tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let annotate = synthetic_annotation().into_bytes();
    let transcripts = fs::read(Path::new(FIXTURE).join("transcripts.fa")).unwrap();
    let mut sequences = transcripts
        .split(|b| *b == b'>')
        .skip(1)
        .map(|entry| entry.splitn(2, |b| *b == b'\n').nth(1).unwrap());
    let prefix = |id: &str, rest: &[u8]| [format!(">{id}\n").as_bytes(), rest].concat();
    let cdna = prefix("t1.2", sequences.next().unwrap());
    let ncrna = prefix("t2", sequences.next().unwrap());
    let contents = [
        ("/cdna.fa", &cdna, Role::Transcripts),
        ("/ncrna.fa", &ncrna, Role::Transcripts),
        ("/annotation.gtf", &annotate, Role::Annotation),
    ];
    let expected = contents.map(|(route, bytes, _)| (route, bytes.clone()));
    let (url, server) = serve(3, move |_, route, stream| {
        let (_, data) = expected.iter().find(|(name, _)| *name == route).unwrap();
        header(stream, data.len());
        stream.write_all(data).unwrap();
    });
    let (reference, _) = ensembl(
        &root,
        "danio_rerio",
        ReadsIndex::Small,
        &super::super::tools::salmon_version(),
    )
    .unwrap();
    let plan = refresh(
        reference,
        contents
            .into_iter()
            .map(|(route, bytes, role)| ensembl_file(&url, &route[1..], bytes, role))
            .collect(),
    );
    assert_eq!(
        plan.download_bytes,
        (cdna.len() + ncrna.len() + annotate.len()) as u64
    );
    let started = std::sync::Barrier::new(2);
    let builds = std::thread::scope(|threads| {
        let build = || {
            started.wait();
            let mut builds = 0;
            let _lease = prepare(&plan, &salmon, 2, &|| Ok(()), |update| {
                if matches!(update, Update::Building) {
                    builds += 1;
                }
                Ok(())
            })
            .unwrap();
            builds
        };
        let first = threads.spawn(build);
        let second = threads.spawn(build);
        first.join().unwrap() + second.join().unwrap()
    });
    server.join().unwrap();
    assert_eq!(builds, 1);
    let map = fs::read_to_string(analysis_annotation(&plan).unwrap()).unwrap();
    assert!(map.contains("transcript_id \"t1.2\"; gene_name \"First\";"));
    assert!(map.contains("transcript_id \"t2\"; gene_name \"Second\"; gene_type \"rRNA\";"));
}
