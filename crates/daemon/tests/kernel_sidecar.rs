//! Saving results from real Quarto chunk runs.

use crate::common;

use std::time::Duration;

use sandhill_proto::CellRef;
use sandhill_proto::EVENT_RUN_FINISHED;

#[tokio::test]
async fn chunks_with_the_same_label_keep_both_results() {
    if !common::daemon::have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let daemon = common::daemon::TestDaemon::start(&dir.path().join("state")).await;
    let mut client = daemon.client().await;
    let session = client
        .start_session("python3", dir.path().to_str())
        .await
        .unwrap()
        .id;
    let text = concat!(
        "```{python}\n#| label: setup\nprint('TP53')\n```\n\n",
        "```{python}\n#| label: setup\nprint('GAPDH')\n```\n",
    );
    let doc = dir.path().join("genes.qmd");
    std::fs::write(&doc, text).unwrap();
    let chunks = sandhill_daemon::qmd::parse_chunks(text);
    let file = doc.to_str().unwrap();
    for chunk in &chunks {
        common::daemon::run(
            &mut client,
            &session,
            &chunk.code,
            Some(CellRef {
                file: file.to_string(),
                cell_id: chunk.cell_id.clone(),
            }),
            None,
        )
        .await;
    }

    let matches = |id: &str, expected: &str, cells: &sandhill_proto::FileOutputs| {
        cells.cells.iter().any(|cell| {
            cell.cell_id == id
                && cell.status.as_deref() == Some("ok")
                && cell.outputs.iter().any(|output| output["text"] == expected)
        })
    };
    let saved = client.file_outputs(file).await.unwrap();
    assert_eq!(saved.cells.len(), 2);
    let source = saved.cells[0].quarto_source.as_deref().unwrap();
    assert_eq!(saved.cells[1].quarto_source.as_deref(), Some(source));
    assert_eq!(saved.quarto_sources.len(), 1);
    assert_eq!(saved.quarto_sources[source], text);
    assert!(matches(&chunks[0].cell_id, "TP53\n", &saved));
    assert!(matches(&chunks[1].cell_id, "GAPDH\n", &saved));
    let path = sandhill_daemon::sidecar::dir_for(&doc)
        .unwrap()
        .join("index.json");
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Some(index) = sandhill_daemon::sidecar::read_index(&path)
                && index.cells.len() == 2
            {
                assert_eq!(index.cells[&chunks[0].cell_id].outputs[0]["text"], "TP53\n");
                assert_eq!(
                    index.cells[&chunks[1].cell_id].outputs[0]["text"],
                    "GAPDH\n"
                );
                let snapshot = sandhill_daemon::sidecar::blob_path(&doc, source).unwrap();
                assert_eq!(std::fs::read_to_string(snapshot).unwrap(), text);
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("both results were not saved beside the document");
    let copied = sandhill_daemon::journal::Journal::open(
        &dir.path().join("other-journal.sqlite"),
        sandhill_daemon::blobs::BlobStore::new(dir.path().join("no-global-blobs")),
    )
    .unwrap();
    let restored = sandhill_daemon::outputs::file_outputs(&copied, file).unwrap();
    assert_eq!(restored.quarto_sources, saved.quarto_sources);
    assert_eq!(restored.cells.len(), 2);
    assert_eq!(std::fs::read_to_string(&doc).unwrap(), text);
    client.shutdown(&session).await.unwrap();
}

#[tokio::test]
async fn a_timer_output_reaches_the_results_folder_after_the_run_finishes() {
    if !common::daemon::have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let daemon = common::daemon::TestDaemon::start(&dir.path().join("state")).await;
    let mut client = daemon.client().await;
    let session = client
        .start_session("python3", dir.path().to_str())
        .await
        .unwrap()
        .id;
    let code = "from pathlib import Path\n\
                from threading import Timer\n\
                import time\n\
                def late():\n    \
                    while not Path('release').exists():\n        \
                        time.sleep(0.02)\n    \
                    print('TP53', flush=True)\n\
                timer = Timer(1, late)\n\
                timer.daemon = True\n\
                timer.start()";
    let doc = dir.path().join("genes.qmd");
    std::fs::write(
        &doc,
        format!("```{{python}}\n#| label: genes\n{code}\n```\n"),
    )
    .unwrap();
    let index = sandhill_daemon::sidecar::dir_for(&doc)
        .unwrap()
        .join("index.json");

    client.subscribe(&session, None).await.unwrap();
    let run = client
        .execute(
            &session,
            code,
            Some(CellRef {
                file: doc.to_string_lossy().into_owned(),
                cell_id: "genes".into(),
            }),
        )
        .await
        .unwrap()
        .run;
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let event = client.next_event().await.unwrap();
            if event.msg_type == EVENT_RUN_FINISHED && event.run.as_deref() == Some(&run) {
                assert_eq!(event.content["status"], "ok");
                break;
            }
        }
        while !index.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(
            sandhill_daemon::sidecar::read_index(&index).unwrap().cells["genes"]
                .outputs
                .is_empty()
        );
        // Release the timer only once the first sidecar write has completed.
        std::fs::write(dir.path().join("release"), "").unwrap();
        loop {
            let event = client.next_event().await.unwrap();
            if event.msg_type == "stream" && event.content["text"] == "TP53\n" {
                // Check it is still associated with the completed run.
                assert_eq!(event.run.as_deref(), Some(run.as_str()));
                break;
            }
        }
    })
    .await
    .expect("timer output was not journaled");

    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let saved = sandhill_daemon::sidecar::read_index(&index).unwrap();
            if saved.cells["genes"]
                .outputs
                .iter()
                .any(|out| out["text"] == "TP53\n")
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the timer output was journaled but missing from the results folder");
    client.shutdown(&session).await.unwrap();
}
