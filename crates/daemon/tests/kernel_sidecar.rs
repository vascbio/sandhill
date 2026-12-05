//! Real kernel output that arrives after a Quarto run has finished.

mod common;

use std::time::Duration;

use sandhill_proto::CellRef;
use sandhill_proto::EVENT_RUN_FINISHED;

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
