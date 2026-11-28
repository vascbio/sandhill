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
            files: vec![ReadsReferenceFile {
                name: "small.fa".into(),
                url: String::new(),
                md5: String::new(),
                bytes: data.len() as u64,
                ready: false,
                sha256: Some(hex(&Sha256::digest(data))),
                role: None,
                input: None,
            }],
        },
        Vec::new(),
    )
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
        sandhill_link::reads::send_reference(&source, &receiver, "/study", |file| {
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
