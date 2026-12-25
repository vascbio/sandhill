//! The Files pane checks the directory stamps through the daemon.

use crate::common;

use common::daemon::{TestDaemon, have_kernel, run};
use sandhill_proto::{Call, EntryKind, FileStat, client::Client};

async fn stats(client: &Client, paths: &[String]) -> Vec<FileStat> {
    client
        .call(Call::StatFiles {
            paths: paths.to_vec(),
            pixels: false,
        })
        .await
        .unwrap()
}

#[tokio::test]
async fn directory_stamps_follow_changes_by_a_kernel() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let project = dir.path().join("project");
    let nested = project.join("nested");
    std::fs::create_dir_all(&nested).unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let mut client = daemon.client().await;
    let paths = vec![
        project.to_string_lossy().into_owned(),
        nested.to_string_lossy().into_owned(),
    ];
    let session = client
        .start_session("python3", Some(&paths[0]))
        .await
        .unwrap();
    let before = stats(&client, &paths).await;
    assert!(before.iter().all(|stat| stat.directory_revision.is_some()));
    assert_eq!(stats(&client, &paths).await, before);

    run(
        &mut client,
        &session.id,
        "from pathlib import Path\nPath('created.txt').touch()\nPath('nested/a folder').mkdir()",
        None,
        None,
    )
    .await;
    let after = stats(&client, &paths).await;
    for (before, after) in before.iter().zip(&after) {
        assert_ne!(before.directory_revision, after.directory_revision);
    }
    let root = client.list_dir(&paths[0]).await.unwrap();
    assert!(
        root.iter()
            .any(|e| e.name == "created.txt" && e.kind == EntryKind::File)
    );
    let children = client.list_dir(&paths[1]).await.unwrap();
    assert_eq!(children[0].name, "a folder");
    assert_eq!(children[0].kind, EntryKind::Dir);

    run(
        &mut client,
        &session.id,
        "Path('created.txt').unlink()\nPath('nested/a folder').rename('nested/renamed')",
        None,
        None,
    )
    .await;
    let changed = stats(&client, &paths).await;
    for (before, after) in after.iter().zip(&changed) {
        assert_ne!(before.directory_revision, after.directory_revision);
    }
    let root = client.list_dir(&paths[0]).await.unwrap();
    assert!(root.iter().all(|e| e.name != "created.txt"));
    let children = client.list_dir(&paths[1]).await.unwrap();
    assert_eq!(children.len(), 1);
    assert_eq!(children[0].name, "renamed");
}

/// The size of a picture a kernel draws, asked for with `pixels`, for the
/// Quarto page's pictures.
#[tokio::test]
async fn a_picture_a_kernel_wrote_says_its_size() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let client = daemon.client().await;
    let folder = project.to_string_lossy().into_owned();
    let session = client.start_session("python3", Some(&folder)).await;
    let session = session.unwrap();
    let names = ["volcano.png", "notes.png", "gone.png", "pipe.png", "a.png"];
    let paths = names.map(|name| format!("{folder}/{name}"));
    let sizes = async |pixels: bool| {
        let paths = paths.to_vec();
        let stats = client.call::<Vec<FileStat>>(Call::StatFiles { paths, pixels });
        // A pipe nobody writes to is not waited for.
        let stats = tokio::time::timeout(std::time::Duration::from_secs(20), stats).await;
        let stats = stats.expect("an answer").unwrap();
        stats.iter().map(|stat| stat.pixels).collect::<Vec<_>>()
    };
    let draw = |width: u32, height: u32| {
        format!(
            "import os, struct, zlib\n\
             def part(kind, held):\n    \
                 whole = kind + held\n    \
                 return struct.pack('>I', len(held)) + whole + struct.pack('>I', zlib.crc32(whole))\n\
             rows = zlib.compress((b'\\0' + b'\\xff' * {width}) * {height})\n\
             with open('volcano.png', 'wb') as f:\n    \
                 f.write(b'\\x89PNG\\r\\n\\x1a\\n' + part(b'IHDR', struct.pack('>IIBBBBB', {width}, {height}, 8, 0, 0, 0, 0))\n        \
                     + part(b'IDAT', rows) + part(b'IEND', b''))\n"
        )
    };
    let others = "open('notes.png', 'w').write('no picture')\n\
                  os.mkfifo('pipe.png')\nos.mkdir('a.png')\n";
    let mut other = daemon.client().await;
    let first = draw(2100, 1500) + others;
    run(&mut other, &session.id, &first, None, None).await;
    assert_eq!(
        sizes(true).await,
        [Some([2100, 1500]), None, None, None, None]
    );
    assert_eq!(sizes(false).await, [None; 5], "not asked for");
    run(&mut other, &session.id, &draw(640, 480), None, None).await;
    assert_eq!(sizes(true).await[0], Some([640, 480]), "drawn again");
}
