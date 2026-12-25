//! Agents and the chunks of a Quarto document, with real kernels
//! (`docs/design/done/quarto-page-plan.md`, phase 3): an unlabelled chunk's id is
//! its place, which changes under the agent, so it never changes or reads
//! another chunk than the one it means. A client of the test stands in for
//! the window that has the page open.

use crate::common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use common::daemon::{TestDaemon, have_kernel, run};
use sandhill_daemon::mcp::Tools;
use sandhill_proto::client::Client;
use sandhill_proto::{Call, CellRef, ChunkNow, ChunksNow, Focus, RunStarted, TerminalInfo};
use serde_json::{Value, json};
use tokio::task::JoinHandle;

const TIMEOUT: Duration = Duration::from_secs(90);

const TWO: &str = "Counts of two genes.\n\n\
    ```{python}\nprint('TP53', 8)\n```\n\n\
    ```{python}\nprint('GAPDH', 13)\n```\n";

/// The text of a tool's reply, or its error.
async fn call(tools: &Tools, name: &str, args: Value) -> Result<String, String> {
    let answer = tokio::time::timeout(TIMEOUT, tools.call(name, &args));
    let items = answer.await.expect("tool timed out");
    let items = items.map_err(|err| format!("{err:#}"))?;
    let texts = items.iter().filter_map(|item| item["text"].as_str());
    Ok(texts.collect::<Vec<_>>().join("\n"))
}

struct Project {
    daemon: TestDaemon,
    folder: PathBuf,
    /// Its document, `report.qmd` or `report.Rmd`.
    file: PathBuf,
    tools: Tools,
}

impl Project {
    async fn start(dir: &Path, name: &str, text: &str) -> Project {
        let daemon =
            TestDaemon::with_terminals(&dir.join("state"), env!("CARGO_BIN_EXE_sandhilld")).await;
        let folder = dir.join("project");
        std::fs::create_dir_all(&folder).unwrap();
        let folder = folder.canonicalize().unwrap();
        let file = folder.join(name);
        std::fs::write(&file, text).unwrap();
        let socket = daemon.socket().to_owned();
        let tools = Tools::new(socket, Some(folder.to_string_lossy().into()));
        Project {
            daemon,
            folder,
            file,
            tools,
        }
    }

    fn text(&self) -> String {
        std::fs::read_to_string(&self.file).unwrap()
    }

    fn path(&self) -> String {
        self.file.to_string_lossy().into()
    }

    /// A window with the document open, in front or in a tab behind.
    async fn window(&self, project: &Path, front: bool) -> Client {
        let window = self.daemon.client().await;
        let here = |yes: bool| yes.then(|| self.path());
        let focus = Focus {
            file: here(front),
            open: here(front).into_iter().collect(),
            behind: here(!front).into_iter().collect(),
            page: front,
            ..Focus::default()
        };
        let project = project.to_string_lossy();
        window.set_focus(&project, focus).await.unwrap();
        window
    }

    async fn end(&self) {
        let client = self.daemon.client().await;
        for session in client.list_sessions().await.unwrap() {
            client.shutdown(&session.id).await.unwrap();
        }
    }
}

/// `window` answers `n` requests, each with the first of `answers` for its
/// method; what it was asked, and the window again.
fn answers(
    mut window: Client,
    n: usize,
    answers: Vec<(&'static str, Result<Value, String>)>,
) -> JoinHandle<(Vec<(String, Value)>, Client)> {
    tokio::spawn(async move {
        let mut asked = Vec::new();
        for _ in 0..n {
            let request = window.next_request().await.unwrap();
            let answer = answers.iter().find(|(method, _)| *method == request.method);
            let answer = answer.expect(&request.method).1.clone();
            window.answer(request.id, answer).await.unwrap();
            asked.push((request.method, request.params));
        }
        (asked, window)
    })
}

/// A document no window has open: an agent's new chunk moves the ones below
/// it, each with its result, and the file keeps its line ends.
#[tokio::test]
async fn a_chunk_added_on_disk_leaves_every_result_with_its_own_chunk() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let windows = TWO.replace('\n', "\r\n");
    let project = Project::start(dir.path(), "report.Rmd", &windows).await;
    let tools = &project.tools;
    let at = |cell: &str, old: &str, code: &str| json!({"file": "report.Rmd", "cell": cell, "old_code": old, "code": code});
    for (cell, old, code) in [
        ("chunk-1", "print('TP53', 8)", "print('TP53', 9)"),
        ("chunk-2", "print('GAPDH', 13)", "print('GAPDH', 14)"),
    ] {
        let ran = call(tools, "edit_cell", at(cell, old, code)).await.unwrap();
        assert!(ran.contains(" · ok · "), "{ran}");
    }
    let added = call(
        tools,
        "add_cell",
        json!({"file": "report.Rmd", "after": "chunk-1", "after_code": "print('TP53', 9)", "code": "print('MYC', 21)"}),
    )
    .await
    .unwrap();
    assert!(
        added.contains("Added Python cell chunk-2 to report.Rmd below cell chunk-1"),
        "{added}"
    );
    assert!(added.contains("numbered one higher"), "{added}");

    let outputs = async |cell: &str| {
        let args = json!({"file": "report.Rmd", "cell": cell});
        call(tools, "get_outputs", args).await
    };
    for (cell, gene, count) in [
        ("chunk-1", "TP53", 9),
        ("chunk-2", "MYC", 21),
        ("chunk-3", "GAPDH", 14),
    ] {
        let said = outputs(cell).await.unwrap();
        assert!(
            said.contains(&format!("\n{gene} {count}\n")),
            "{cell}: {said}"
        );
        assert!(
            said.contains(&format!("print('{gene}', {count})")),
            "{said}"
        );
    }
    let expected = windows.replace("8)", "9)").replace("13)", "14)").replace(
        "9)\r\n```\r\n",
        "9)\r\n```\r\n\r\n```{python}\r\nprint('MYC', 21)\r\n```\r\n",
    );
    assert_eq!(project.text(), expected);

    // The agent still means GAPDH by chunk-2: told where it is, and MYC is
    // left alone. So is a chunk it says nothing of, or another code.
    let said = call(
        tools,
        "edit_cell",
        at("chunk-2", "print('GAPDH', 14)", "x = 1"),
    );
    let said = said.await.unwrap_err();
    assert!(
        said.contains("is chunk-3 (line 11) now, not chunk-2"),
        "{said}"
    );
    let mut unread = at("chunk-2", "", "x = 1");
    unread.as_object_mut().unwrap().remove("old_code");
    let said = call(tools, "edit_cell", unread).await.unwrap_err();
    assert!(
        said.contains("`old_code`") && said.contains("print('MYC', 21)"),
        "{said}"
    );
    let said = call(
        tools,
        "edit_cell",
        at("chunk-2", "print('MYC', 20)", "x = 1"),
    );
    let said = said.await.unwrap_err();
    assert!(
        said.contains("does not hold the code you read any more"),
        "{said}"
    );
    let said = call(
        tools,
        "add_cell",
        json!({"file": "report.Rmd", "after": "chunk-1", "code": "x = 1"}),
    );
    assert!(said.await.unwrap_err().contains("`after_code`"));
    let said = call(
        tools,
        "edit_cell",
        at("chunk-2", "print('MYC', 21)", "x = 1\n```\ny = 2"),
    );
    assert!(said.await.unwrap_err().contains("Leave out the ``` fences"));
    let args = json!({"file": "report.Rmd", "cell": "chunk-2", "old_code": "print('MYC', 21)"});
    assert!(call(tools, "delete_cell", args).await.is_err());
    assert_eq!(project.text(), expected);

    // Someone writes the file anew: the results still are their chunks'.
    let own = "```{python}\nprint('KRAS')\n```\n\n";
    std::fs::write(&project.file, format!("{own}{expected}")).unwrap();
    let said = outputs("chunk-1").await.unwrap();
    assert!(said.contains("has no saved outputs"), "{said}");
    let said = outputs("chunk-4").await.unwrap();
    assert!(said.contains("\nGAPDH 14\n"), "{said}");
    project.end().await;
}

fn chunk(id: &str, line: u32, code: &str, run: Option<String>) -> ChunkNow {
    ChunkNow {
        cell_id: id.into(),
        language: "python".into(),
        line,
        code: code.into(),
        run,
        ran_ms: None,
    }
}

/// The user put a chunk above two that ran, and has not saved: the page's
/// ids are not those the daemon keeps the results under yet.
#[tokio::test]
async fn an_agent_reads_the_page_as_its_window_shows_it() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let project = Project::start(dir.path(), "report.qmd", TWO).await;
    let mut client = project.daemon.client().await;
    let session = client.start_session("python3", None).await.unwrap().id;
    for (id, code) in [
        ("chunk-1", "print('TP53', 8)"),
        ("chunk-2", "print('GAPDH', 13)"),
    ] {
        let cell = CellRef {
            file: project.path(),
            cell_id: id.into(),
        };
        run(&mut client, &session, code, Some(cell), None).await;
    }
    let ran = client.file_outputs(&project.path()).await.unwrap().cells;
    let ran = |code: &str| {
        let cell = ran.iter().find(|cell| cell.code.as_deref() == Some(code));
        Some(cell.unwrap().run.clone())
    };
    let now = ChunksNow {
        chunks: vec![
            chunk("chunk-1", 3, "import scanpy as sc", None),
            chunk("chunk-2", 7, "print('TP53', 8)", ran("print('TP53', 8)")),
            chunk(
                "chunk-3",
                11,
                "print('GAPDH', 13 + 1)",
                ran("print('GAPDH', 13)"),
            ),
        ],
        unsaved: true,
        caret: Some(12),
        caret_chunk: Some("chunk-3".into()),
        selection: Some("13 + 1".into()),
        ..ChunksNow::default()
    };
    let page = || vec![("read_chunks", Ok(serde_json::to_value(&now).unwrap()))];
    let tools = &project.tools;
    let window = project.window(&project.folder, true).await;
    let window = answers(window, 7, page());

    let seen = call(tools, "get_focus", json!({})).await.unwrap();
    assert!(
        seen.contains("The user is in report.qmd, cell chunk-3, line 12."),
        "{seen}"
    );
    assert!(seen.contains("not saved"), "{seen}");
    assert!(
        seen.contains("```python\nprint('GAPDH', 13 + 1)\n```"),
        "{seen}"
    );
    assert!(seen.contains("Selected:\n```\n13 + 1\n```"), "{seen}");

    let args = |cell: &str| json!({"file": "report.qmd", "cell": cell});
    // Every chunk as the page has it, not the file.
    let said = call(tools, "read_cells", json!({})).await.unwrap();
    assert!(said.contains("report.qmd has 3 cells"), "{said}");
    assert!(said.contains("not saved"), "{said}");
    let chunk = "chunk-3 (line 11):\n```python\nprint('GAPDH', 13 + 1)\n```";
    assert!(
        said.contains("import scanpy") && said.contains(chunk),
        "{said}"
    );
    let said = call(tools, "read_cells", args("chunk-3")).await.unwrap();
    assert!(said.contains(chunk) && !said.contains("TP53"), "{said}");
    let said = call(tools, "read_cells", args("chunk-4")).await;
    let said = said.unwrap_err();
    assert!(
        said.contains("chunk-1 (line 3), chunk-2 (line 7)"),
        "{said}"
    );
    // The daemon has TP53's result under chunk-1 still.
    let said = call(tools, "get_outputs", args("chunk-1")).await.unwrap();
    assert!(said.contains("chunk-1 has no saved outputs"), "{said}");
    let said = call(tools, "get_outputs", args("chunk-2")).await.unwrap();
    assert!(
        said.contains("\nTP53 8\n") && !said.contains("GAPDH"),
        "{said}"
    );
    let said = call(tools, "get_outputs", json!({"file": "report.qmd"}))
        .await
        .unwrap();
    assert!(said.contains("## chunk-3, line 11 (python) · ok"), "{said}");
    assert!(
        said.contains("The cell's code has changed since it ran"),
        "{said}"
    );
    let (_, window) = window.await.unwrap();

    // A chunk named with # is found by its code, and brings its own result.
    let terminal: TerminalInfo = client
        .call(Call::StartTerminal {
            kind: "shell".into(),
            cwd: None,
            project: Some(project.folder.to_string_lossy().into()),
            cols: None,
            rows: None,
            options: Default::default(),
            prompt: None,
        })
        .await
        .unwrap();
    let state = dir.path().join("state/terminals").join(&terminal.id);
    let chat = Tools::new(
        project.daemon.socket().to_owned(),
        Some(project.folder.to_string_lossy().into()),
    )
    .in_terminal(Some(state));
    let named = async |id: &str, code: &str| {
        let chip = json!({"kind": "chunk", "name": "report.qmd › chunk 1", "path": "report.qmd", "cell": id, "text": code});
        let told = json!({"kind": "set", "refs": [chip]});
        let call = Call::TellTerminal {
            terminal: terminal.id.clone(),
            command: told,
        };
        client.call::<Value>(call).await.unwrap();
        let ends = tokio::time::Instant::now() + TIMEOUT;
        let kept = async || {
            let all = client.list_terminals().await.unwrap();
            let found = all.into_iter().find(|t| t.id == terminal.id);
            found.unwrap().agent.unwrap_or_default()["refs"][0]["text"] == code
        };
        while !kept().await {
            assert!(tokio::time::Instant::now() < ends);
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        chat.prompt(TIMEOUT).await
    };
    let window = answers(window, 1, page());
    let told = named("chunk-1", "print('TP53', 8)").await;
    assert_eq!(told.refs[0].cell.as_deref(), Some("chunk-2"));
    let told = told.context.unwrap();
    assert!(told.contains("the cell `chunk-2` of report.qmd"), "{told}");
    assert!(
        told.contains("chunk-2 (line 7):\n```python\nprint('TP53', 8)\n```"),
        "{told}"
    );
    assert!(told.contains("last showed:\n```\nTP53 8"), "{told}");
    let (_, window) = window.await.unwrap();
    // Not there any more: no other chunk's code or result instead.
    let window = answers(window, 1, page());
    let told = named("chunk-1", "print('MYC')").await.context.unwrap();
    assert!(
        told.contains("has changed since the user added it. It held:\n```\nprint('MYC')"),
        "{told}"
    );
    assert!(!told.contains("TP53") && !told.contains("scanpy"), "{told}");
    let (_, window) = window.await.unwrap();

    // A window that can't say: never the file on disk in its place.
    let window = answers(
        window,
        2,
        vec![("read_chunks", Err("still opening".into()))],
    );
    let said = call(tools, "get_focus", json!({})).await.unwrap();
    assert!(
        said.contains("still opening") && !said.contains("print("),
        "{said}"
    );
    let said = call(tools, "get_outputs", args("chunk-1"))
        .await
        .unwrap_err();
    assert!(said.contains("still opening"), "{said}");
    window.await.unwrap();
    client.close_terminal(&terminal.id).await.unwrap();
    project.end().await;
}

/// A page's window puts a new chunk where the user is, is told when the file
/// on disk was written, and the tool follows the agent's own run though its
/// chunk has another number by then.
#[tokio::test]
async fn the_agents_run_is_followed_when_its_chunk_moves() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let project = Project::start(dir.path(), "report.qmd", TWO).await;
    let window = project.window(&project.folder, true).await;
    let edited =
        json!({"cell_id": "chunk-2", "language": "python", "after": "chunk-1", "unsaved": true});
    let window = answers(window, 1, vec![("add_cell", Ok(edited))]);
    let file = project.path();
    let ran = tokio::spawn(async move {
        let (asked, window) = window.await.unwrap();
        let session = window.start_session("python3", None).await.unwrap().id;
        let run = async |id: &str, code: &str| {
            let cell = CellRef {
                file: file.clone(),
                cell_id: id.into(),
            };
            let started = window.execute(&session, code, Some(cell)).await;
            started.map(|RunStarted { run, .. }| run).unwrap()
        };
        // Another chunk has its number now.
        run("chunk-2", "print('GAPDH', 13)").await;
        run("chunk-3", "print('MYC', 21)").await;
        (asked, window)
    });
    let added = json!({"file": "report.qmd", "code": "print('MYC', 21)\n"});
    let added = call(&project.tools, "add_cell", added).await.unwrap();
    let (asked, _window) = ran.await.unwrap();
    assert!(added.contains("below cell chunk-1"), "{added}");
    assert!(
        added.contains("left unsaved for the user to look at first"),
        "{added}"
    );
    assert!(
        added.contains("MYC 21") && !added.contains("GAPDH"),
        "{added}"
    );
    let params = &asked[0].1;
    assert!(params.get("after").is_none(), "{params}");
    let written = std::fs::metadata(&project.file)
        .unwrap()
        .modified()
        .unwrap();
    let written = written.duration_since(std::time::UNIX_EPOCH).unwrap();
    assert_eq!(params["mtime_ms"], json!(written.as_millis() as i64));
    assert_eq!(project.text(), TWO);
    project.end().await;
}

/// In a tab behind another, or in two windows, a page may hold text that is
/// not saved: nothing is written, in it or under it.
#[tokio::test]
async fn a_page_nobody_can_answer_for_is_left_alone() {
    let dir = common::tempdir().unwrap();
    let project = Project::start(dir.path(), "report.qmd", TWO).await;
    let tools = &project.tools;
    let refused = async || {
        let old = "print('TP53', 8)";
        let edit = json!({"file": "report.qmd", "cell": "chunk-1", "old_code": old, "code": "x"});
        let add = json!({"file": "report.qmd", "code": "x"});
        let gone = json!({"file": "report.qmd", "cell": "chunk-1", "old_code": old});
        let mut said = Vec::new();
        for (tool, args) in [
            ("edit_cell", edit),
            ("add_cell", add),
            ("delete_cell", gone),
        ] {
            said.push(call(tools, tool, args).await.unwrap_err());
        }
        assert_eq!(project.text(), TWO);
        said
    };
    let behind = project.window(&project.folder, false).await;
    for said in refused().await {
        assert!(said.contains("in a tab behind another"), "{said}");
        assert!(
            said.contains("bring its tab to the front, then call again"),
            "{said}"
        );
    }
    // It still says what the page holds.
    let now = ChunksNow {
        chunks: vec![chunk("chunk-1", 1, "print('MYC')", None)],
        unsaved: true,
        ..ChunksNow::default()
    };
    let page = vec![("read_chunks", Ok(serde_json::to_value(now).unwrap()))];
    let behind = answers(behind, 1, page);
    let said = call(
        tools,
        "get_outputs",
        json!({"file": "report.qmd", "cell": "chunk-2"}),
    );
    let said = said.await.unwrap_err();
    assert!(said.contains("its cells are chunk-1 (line 1)"), "{said}");
    let (_, behind) = behind.await.unwrap();

    let other = dir.path().join("other");
    std::fs::create_dir_all(&other).unwrap();
    let _front = project.window(&other, true).await;
    for said in refused().await {
        assert!(
            said.contains("open in more than one Sandhill window"),
            "{said}"
        );
    }
    drop(behind);
}
