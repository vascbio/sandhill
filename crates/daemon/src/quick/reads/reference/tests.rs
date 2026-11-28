use super::*;
use crate::quick::test_common::tempdir;
use std::io::BufReader;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

pub(in crate::quick::reads) const FIXTURE: &str =
    concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/reads");

fn serve(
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
    let Some(salmon) = tool("salmon") else {
        eprintln!("skipping: Salmon is missing");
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
