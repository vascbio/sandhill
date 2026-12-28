use super::*;
use crate::quick::test_common::tempdir;
use sandhill_proto::client::Client;
use sandhill_proto::{Call, Outcome, ReadsIndex, ReadsOrganism, Request, ServerMessage, hex};
use sha2::{Digest, Sha256};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

fn save(pins: &Pins, name: &str, chunk: ReadsReferenceChunk) -> Result<ReadsReferenceSendFile> {
    receive_pinned(pins, name, chunk, |_, _, _| Ok(()))
}

fn fixture(root: &Path, data: &[u8]) -> Pins {
    fixture_files(root, &[("small.fa", data)])
}

/// Made-up pinned files, as the published ones are pinned.
fn fixture_files(root: &Path, files: &[(&str, &[u8])]) -> Pins {
    let (reference, _) = super::super::specification(
        root,
        ReadsOrganism::Human,
        ReadsIndex::Small,
        &crate::quick::reads::tools::salmon_version(),
    )
    .unwrap();
    Pins::new(
        SourceReceipt {
            reference,
            files: files
                .iter()
                .map(|(name, data)| ReadsReferenceFile {
                    name: (*name).into(),
                    url: String::new(),
                    md5: String::new(),
                    bytes: data.len() as u64,
                    ready: false,
                    sha256: Some(hex(&Sha256::digest(data))),
                    role: None,
                    input: None,
                })
                .collect(),
        },
        Vec::new(),
    )
}

const GTF: &str = "gencode.v50.chr_patch_hapl_scaff.annotation.gtf.gz";
const GENOME: &str = "GRCh38.primary_assembly.genome.fa.gz";
const TRANSCRIPTS: &str = "gencode.v50.transcripts.fa.gz";

/// A human analysis whose full pipeline is approved with GENCODE 50 in
/// `refs`, chosen on this test's own record: nothing outside `root` is read.
fn pipeline_study(root: &Path) -> (PathBuf, PathBuf) {
    let record = root.join("install.json");
    fs::write(
        record.with_file_name("reads-reference-folders.json"),
        serde_json::to_vec(&serde_json::json!({
            "current": root.join("refs"),
            "previous": [],
        }))
        .unwrap(),
    )
    .unwrap();
    let project = crate::quick::reads::pipeline::tests::approved_for_sending(root, &record);
    (record, project)
}

fn names(review: &ReadsReferenceSend) -> Vec<&str> {
    review.files.iter().map(|file| file.name.as_str()).collect()
}

fn connection(
    mut handle: impl FnMut(Call) -> Result<serde_json::Value> + Send + 'static,
) -> (Client, tokio::task::JoinHandle<()>) {
    let (client, wire) = tokio::io::duplex(64 * 1024);
    let (input, output) = tokio::io::split(client);
    let run = tokio::spawn(async move {
        let (input, mut output) = tokio::io::split(wire);
        let mut lines = BufReader::new(input).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let Request { id, call, .. } = serde_json::from_str(&line).unwrap();
            let outcome = match handle(call) {
                Ok(value) => Outcome::Result(value),
                Err(err) => Outcome::Error(err.to_string()),
            };
            let mut json = serde_json::to_vec(&ServerMessage::Response { id, outcome }).unwrap();
            json.push(b'\n');
            if output.write_all(&json).await.is_err() {
                break;
            }
        }
    });
    (Client::new(input, output), run)
}

#[tokio::test]
async fn send_over_attached_clients_resumes_and_publishes_only_verified_sources() {
    let temp = tempdir().unwrap();
    let data = vec![b'N'; READS_SEND_CHUNK as usize + 18];
    let pins = fixture(&temp.path().canonicalize().unwrap(), &data);
    let name = pins.sources.files[0].name.clone();
    let folder = pins.areas().unwrap()[0].folder();
    let first = read_chunk(std::io::Cursor::new(&data), data.len() as u64, 0).unwrap();
    let partial_size = READS_SEND_CHUNK;
    let stored = save(&pins, &name, first.clone()).unwrap();
    assert!(!stored.ready && stored.received == partial_size);
    assert!(!folder.join(&name).exists());
    // This is a replay after a reply was lost, before the sender reattaches.
    assert_eq!(save(&pins, &name, first).unwrap(), stored);
    let (source, source_task) = connection({
        let data = data.clone();
        let name = name.clone();
        move |call| {
            let Call::ReadReadsReferenceChunk { offset, file, .. } = call else {
                panic!("unexpected source request");
            };
            assert_eq!(file, name);
            assert_eq!(offset, partial_size);
            Ok(serde_json::to_value(read_chunk(
                std::io::Cursor::new(&data),
                data.len() as u64,
                offset,
            )?)?)
        }
    });
    let (receiver, receiver_task) = connection({
        move |call| match call {
            Call::ReadsReferenceSend { .. } => Ok(serde_json::to_value(review_pinned(&pins)?)?),
            Call::ReceiveReadsReferenceChunk {
                reference,
                file,
                chunk,
                ..
            } => {
                assert_eq!(reference, pins.sources.reference);
                Ok(serde_json::to_value(save(&pins, &file, chunk)?)?)
            }
            _ => panic!("unexpected receiver request"),
        }
    });
    let mut offsets = Vec::new();
    let done = tokio::time::timeout(
        Duration::from_secs(15),
        sandhill_link::reads::send_reference(&source, &receiver, "/study", false, |file| {
            offsets.push(file.received)
        }),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(offsets, [partial_size, data.len() as u64]);
    assert!(done.files[0].ready);
    assert_eq!(fs::read(folder.join(name)).unwrap(), data);
    assert!(
        !folder
            .join(format!(".{}.send-part", done.files[0].name))
            .exists()
    );
    source_task.abort();
    receiver_task.abort();
    let _ = source_task.await;
    let _ = receiver_task.await;
}

#[test]
fn the_receiver_rejects_bad_chunks_and_discards_a_bad_checksum() {
    let temp = tempdir().unwrap();
    let data = b"tiny reference";
    let pins = fixture(&temp.path().canonicalize().unwrap(), data);
    let (area, file) = pins.file("small.fa").unwrap();
    let name = &file.name;
    let chunk = |offset, data: &[u8]| ReadsReferenceChunk {
        offset,
        data: STANDARD.encode(data),
    };
    assert!(save(&pins, "../outside.fa", chunk(0, data)).is_err());
    assert!(
        save(&pins, name, chunk(1, b"in"))
            .unwrap_err()
            .to_string()
            .contains("received 0 bytes")
    );
    save(&pins, name, chunk(0, &data[..4])).unwrap();
    let changed = save(&pins, name, chunk(0, b"typo")).unwrap_err();
    assert!(
        changed
            .to_string()
            .contains("differs from what the server already received"),
        "{changed:#}"
    );
    let damage = save(&pins, name, chunk(4, b"reference!")).unwrap_err();
    assert!(
        damage.to_string().contains("doesn't match its checksum"),
        "{damage:#}"
    );
    let folder = area.folder();
    assert_eq!(state(area, &folder, file).unwrap().received, 0);
    assert!(!folder.join(name).exists() && !partial(&folder, file).exists());
    assert!(save(&pins, name, chunk(0, data)).unwrap().ready);
}

#[test]
fn the_receiver_can_reuse_a_lock_after_its_owner_releases_it() {
    let temp = tempdir().unwrap();
    let data = b"tiny reference";
    let pins = fixture(&temp.path().canonicalize().unwrap(), data);
    let (release, _) = super::super::parts(&pins.sources.reference).unwrap();
    super::super::make_release(release).unwrap();
    let lock = super::super::release_lock(release, false).unwrap();
    // A fork can hold a copy of the open lock file until it executes the new program.
    let _inherited = lock.0.try_clone().unwrap();
    let receive = || {
        save(
            &pins,
            &pins.sources.files[0].name,
            ReadsReferenceChunk {
                offset: 0,
                data: STANDARD.encode(data),
            },
        )
    };
    let busy = receive().unwrap_err();
    assert!(
        busy.to_string()
            .contains("Another job is preparing this reference"),
        "{busy:#}"
    );
    drop(lock);
    assert!(receive().unwrap().ready);
}

#[test]
fn a_restart_after_saving_the_last_chunk_finishes_the_checksum() {
    let temp = tempdir().unwrap();
    let data = b"tiny reference";
    let pins = fixture(&temp.path().canonicalize().unwrap(), data);
    let file = &pins.sources.files[0];
    super::super::make_release(super::super::parts(&pins.sources.reference).unwrap().0).unwrap();
    let folder = pins.areas().unwrap()[0].folder();
    fs::write(partial(&folder, file), data).unwrap();
    let reviewed = review_pinned(&pins).unwrap();
    assert!(reviewed.files[0].ready);
    assert_eq!(fs::read(folder.join(&file.name)).unwrap(), data);
}

#[test]
fn a_barcode_transfer_checks_its_pin_and_publishes_to_the_shared_list_folder() {
    let temp = tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let fixture = fixture(&root, b"tiny source");
    let data = b"ACGTACGTACGTACGT\n";
    let list = ReadsBarcodeList {
        kit: ReadsKit::TenxV2,
        name: "made-up-v2".into(),
        url: String::new(),
        sha256: hex(&Sha256::digest(data)),
        bytes: data.len() as u64,
        ready: false,
    };
    let pins = Pins::new(fixture.sources, vec![list.clone()]);
    let (area, file) = pins.file("made-up-v2.txt").unwrap();
    let folder = area.folder();
    let chunk = |offset, data: &[u8]| ReadsReferenceChunk {
        offset,
        data: STANDARD.encode(data),
    };
    assert_eq!(
        review_pinned(&pins).unwrap().barcode_kits,
        [ReadsKit::TenxV2]
    );
    assert_eq!(
        save(&pins, &file.name, chunk(0, &data[..4]))
            .unwrap()
            .received,
        4
    );
    assert!(!barcodes::path(&root, &list).exists());
    assert!(save(&pins, &file.name, chunk(4, &[b'A'; 13])).is_err());
    assert!(!partial(&folder, file).exists());
    assert!(save(&pins, &file.name, chunk(0, data)).unwrap().ready);
    assert_eq!(fs::read(barcodes::path(&root, &list)).unwrap(), data);
    assert_eq!(review_pinned(&pins).unwrap().files[1].received, list.bytes);
    assert!(!pins.areas().unwrap()[0].folder().exists());
}

#[tokio::test]
async fn the_pipeline_switch_rides_on_every_part_and_both_files_are_published() {
    let temp = tempdir().unwrap();
    let gtf = b"chr1\tHAVANA\tgene\t11869\t14409\n".to_vec();
    let genome = vec![b'N'; READS_SEND_CHUNK as usize + 7];
    let mut pins = fixture_files(
        &temp.path().canonicalize().unwrap(),
        &[("genes.gtf", &gtf), ("genome.fa", &genome)],
    );
    pins.pipeline = true;
    let folder = pins.areas().unwrap()[0].folder();
    let mut older = review_pinned(&pins).unwrap();
    older.pipeline = false;
    let (source, source_task) = connection({
        let (gtf, genome) = (gtf.clone(), genome.clone());
        move |call| {
            let Call::ReadReadsReferenceChunk { offset, file, .. } = call else {
                panic!("unexpected source request");
            };
            let data = if file == "genes.gtf" { &gtf } else { &genome };
            Ok(serde_json::to_value(read_chunk(
                std::io::Cursor::new(data),
                data.len() as u64,
                offset,
            )?)?)
        }
    });
    let parts = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (receiver, receiver_task) = connection({
        let parts = parts.clone();
        move |call| match call {
            Call::ReadsReferenceSend { pipeline, .. } => {
                assert!(pipeline);
                Ok(serde_json::to_value(review_pinned(&pins)?)?)
            }
            Call::ReceiveReadsReferenceChunk {
                file,
                chunk,
                pipeline,
                ..
            } => {
                assert!(pipeline, "every part carries the switch");
                parts.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok(serde_json::to_value(save(&pins, &file, chunk)?)?)
            }
            _ => panic!("unexpected receiver request"),
        }
    });
    let done = tokio::time::timeout(
        Duration::from_secs(15),
        sandhill_link::reads::send_reference(&source, &receiver, "/study", true, |_| {}),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(done.pipeline && done.files.iter().all(|file| file.ready));
    assert_eq!(parts.load(std::sync::atomic::Ordering::SeqCst), 3);
    assert_eq!(fs::read(folder.join("genes.gtf")).unwrap(), gtf);
    assert_eq!(fs::read(folder.join("genome.fa")).unwrap(), genome);
    assert!(!folder.join(".genome.fa.send-part").exists());

    // An older server doesn't say the switch back: nothing is sent.
    let (old, old_task) = connection(move |call| match call {
        Call::ReadsReferenceSend { .. } => Ok(serde_json::to_value(&older)?),
        _ => panic!("no part goes to a server that answered for the quick count"),
    });
    let outdated = sandhill_link::reads::send_reference(&source, &old, "/study", true, |_| {})
        .await
        .unwrap_err();
    assert!(matches!(
        outdated,
        sandhill_link::reads::SendError::Outdated
    ));
    for task in [source_task, receiver_task, old_task] {
        task.abort();
        let _ = task.await;
    }
}

#[test]
fn the_full_pipeline_receives_only_its_genome_and_gtf_while_it_isnt_running() {
    let temp = tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let (record, project) = pipeline_study(&root);
    let reviewed = review(&record, &project, true).unwrap();
    assert!(reviewed.pipeline);
    assert_eq!(reviewed.reference.index, ReadsIndex::Full);
    assert_eq!(names(&reviewed), [GTF, GENOME]);
    assert!(
        reviewed
            .files
            .iter()
            .all(|file| file.received == 0 && !file.ready)
    );
    assert_eq!(reviewed.space.needed_bytes, 128_722_279 + 845_635_028);
    // ATAC-seq has no quick count to send for without the switch.
    let quick = review(&record, &project, false).unwrap_err();
    assert!(
        quick.to_string().contains("Review and start the count"),
        "{quick:#}"
    );

    let tiny = ReadsReferenceChunk {
        offset: 0,
        data: STANDARD.encode(b"tiny"),
    };
    let send = |name: &str| {
        receive(
            &record,
            &project,
            &reviewed.reference,
            name,
            tiny.clone(),
            true,
        )
    };
    let refused = send(TRANSCRIPTS).unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("isn't part of the approved reference"),
        "{refused:#}"
    );
    let running = crate::quick::reads::pipeline::try_lock(&project).unwrap();
    // A program that starts now holds a copy of the open lock file until it
    // runs, and may still have it once the lock is let go.
    let _inherited = running.0.try_clone().unwrap();
    let busy = send(GTF).unwrap_err();
    assert_eq!(
        busy.to_string(),
        "Stop the pipeline on this server before sending its reference files."
    );
    drop(running);
    let first = send(GTF).unwrap();
    assert_eq!((first.received, first.ready), (4, false));

    // Sending again picks up from the part the server saved.
    let again = review(&record, &project, true).unwrap();
    assert_eq!(again.files[0].received, 4);
    assert_eq!(again.files[1].received, 0);
    // The release's receipt still names all its published files.
    let release = Path::new(&reviewed.reference.folder).parent().unwrap();
    assert_eq!(super::super::noted_sources(release).unwrap().files.len(), 3);
}

#[test]
fn with_a_quick_count_too_the_switch_picks_the_pipelines_files() {
    let temp = tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let (record, project) = pipeline_study(&root);
    let analysis = crate::quick::guided::read(&project).unwrap();
    let selection = analysis.reads.unwrap().selection;
    let small = super::super::plan_selection(
        &root.join("refs"),
        &selection,
        ReadsIndex::Small,
        &crate::quick::reads::tools::salmon_version(),
    )
    .unwrap();
    run::approve(&project, quick_plan(small)).unwrap();

    let quick = review(&record, &project, false).unwrap();
    assert!(!quick.pipeline);
    assert_eq!(quick.reference.index, ReadsIndex::Small);
    assert_eq!(names(&quick), [TRANSCRIPTS, GTF]);
    let full = review(&record, &project, true).unwrap();
    assert!(full.pipeline);
    assert_eq!(full.reference.index, ReadsIndex::Full);
    assert_eq!(names(&full), [GTF, GENOME]);
}

/// The quick count's approved review, enough for its receiver.
fn quick_plan(reference: sandhill_proto::ReadsReferencePlan) -> sandhill_proto::ReadsPlan {
    sandhill_proto::ReadsPlan {
        review: None,
        options: sandhill_proto::ReadsOptions {
            cores: Some(2),
            keep_trimmed: false,
            keep_mapping: false,
            expected_cells: None,
        },
        device_cores: 2,
        memory_bytes: None,
        minimum_cores: 4,
        minimum_memory_bytes: 0,
        full_index_memory_bytes: 0,
        cores_to_use: 2,
        scheduler: None,
        tools: sandhill_proto::ReadsToolsPlan {
            name: "fixture tools".into(),
            folder: String::new(),
            tool: "fixture".into(),
            state: sandhill_proto::ReadsToolsState::Ready,
            packages: Vec::new(),
            download_bytes: 0,
            installed_bytes: 0,
            steps: Vec::new(),
        },
        reference,
        barcode_lists: Vec::new(),
        space: Vec::new(),
        download_bytes: 0,
        estimated_seconds: None,
        problems: Vec::new(),
        script: String::new(),
    }
}
