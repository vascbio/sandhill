//! The Files pane checks the directory stamps through the daemon.

mod common;

use common::daemon::{TestDaemon, have_kernel, run};
use sandhill_proto::{Call, EntryKind, FileStat, client::Client};

async fn stats(client: &Client, paths: &[String]) -> Vec<FileStat> {
    client
        .call(Call::StatFiles {
            paths: paths.to_vec(),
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
