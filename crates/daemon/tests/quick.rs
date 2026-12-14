//! Quick Tools against a real R kernel: a session kept where the user
//! chooses with links to its tables, the table loaded and recognised, a
//! volcano plot with its sentence reaching Plots, a made table, a workbook,
//! and the steps recorded. Skips (and says so) without IRkernel or the R
//! packages the templates use.

mod common;
#[path = "quick/differential.rs"]
mod differential;

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use sandhill_daemon::{Daemon, StateDir};
use sandhill_proto::client::Client;
use sandhill_proto::{
    Call, Focus, GeneIds, GuidedKind, GuidedLanguage, QuickPlot, QuickRequest, QuickResult,
    QuickSettings, QuickTableKind, SessionInfo, TrustedFolder,
};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::net::UnixListener;
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

async fn start(state: &Path) -> (Arc<Daemon>, PathBuf) {
    let daemon = Daemon::open(StateDir::new(state)).await.unwrap();
    let socket = state.join("test.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    tokio::spawn({
        let daemon = daemon.clone();
        async move {
            let _ = daemon.serve(listener).await;
        }
    });
    (daemon, socket)
}

/// A DESeq2 table as `write.csv(as.data.frame(res))` writes it: the gene
/// IDs under an empty header. Genes 0-19 go up, 20-29 down.
fn deseq2_csv() -> String {
    let mut text = String::from(
        "\"\",\"baseMean\",\"log2FoldChange\",\"lfcSE\",\"stat\",\"pvalue\",\"padj\"\n",
    );
    for i in 0..200 {
        let (lfc, padj) = match i {
            0..20 => (2.0 + i as f64 / 10., 1e-6 / (i + 1) as f64),
            20..30 => (-1.5 - i as f64 / 20., 1e-4),
            _ => (0.1 * ((i % 7) as f64 - 3.), 0.5),
        };
        writeln!(
            text,
            "\"ENSG{:011}\",{},{lfc},0.2,{},{},{padj}",
            i + 1,
            100 + i * 3,
            lfc / 0.2,
            padj / 2.
        )
        .unwrap();
    }
    text
}

#[tokio::test]
async fn a_dropped_results_table_becomes_a_volcano_plot() {
    if common::find_kernel("ir", None).await.is_err() {
        eprintln!("skipping: Jupyter kernel \"ir\" is not installed");
        return;
    }
    let dir = common::tempdir().unwrap();
    let state = dir.path().join("state");
    std::fs::create_dir_all(&state).unwrap();
    let downloads = dir.path().join("Downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    let table = downloads.join("de results.csv");
    std::fs::write(&table, deseq2_csv()).unwrap();
    let (_daemon, socket) = start(&state).await;
    let client = Client::connect_unix(&socket).await.unwrap();

    // Opening the table makes nothing beside it: the session starts in
    // Sandhill's own storage.
    let folder: String = client
        .call(Call::QuickStart {
            tables: vec![table.to_string_lossy().into_owned()],
            new_table: false,
        })
        .await
        .unwrap();
    assert!(
        folder.starts_with(&state.to_string_lossy().into_owned()),
        "{folder}"
    );
    assert_eq!(std::fs::read_dir(&downloads).unwrap().count(), 1);
    // Opened like a project, it still isn't one of the user's recent ones.
    client
        .call::<Value>(Call::OpenProject {
            path: folder.clone(),
        })
        .await
        .unwrap();
    let recent: Vec<sandhill_proto::ProjectInfo> =
        client.call(Call::ListRecentProjects).await.unwrap();
    assert!(recent.is_empty(), "{recent:?}");

    let session: SessionInfo = client
        .call(Call::StartSession {
            kernel: "ir".into(),
            cwd: Some(folder.clone()),
            project: Some(folder.clone()),
        })
        .await
        .unwrap();
    let run = |request: QuickRequest| {
        client.call::<QuickResult>(Call::QuickRun {
            session: session.id.clone(),
            project: folder.clone(),
            request,
            guided_step: None,
        })
    };

    let loaded = run(QuickRequest::Load {
        file: "de results.csv".into(),
        sheet: None,
        name: "de_results".into(),
    })
    .await
    .unwrap();
    let table = loaded.table.expect("the load returns the table");
    assert_eq!(table.rows, 200);
    let found = &table.recognition;
    assert_eq!(found.kind, QuickTableKind::Results);
    assert_eq!(found.fc.as_deref(), Some("log2FoldChange"));
    assert_eq!(found.padj.as_deref(), Some("padj"));
    assert_eq!(found.gene.as_deref(), Some("id"));
    assert_eq!(found.organism.as_deref(), Some("human"));

    let settings = QuickSettings {
        gene: found.gene.clone(),
        fc: found.fc.clone(),
        padj: found.padj.clone(),
        mean: found.mean.clone(),
        ..QuickSettings::default()
    };
    let volcano = run(QuickRequest::Plot {
        plot: QuickPlot::Volcano,
        table: "de_results".into(),
        settings: Box::new(settings.clone()),
        output: None,
    })
    .await;
    let volcano = match volcano {
        Err(err)
            if ["Missing R packages", "Install PubOmixR", "Update PubOmixR"]
                .iter()
                .any(|message| format!("{err:#}").contains(message)) =>
        {
            eprintln!("skipping: {err:#}");
            return;
        }
        other => other.unwrap(),
    };
    assert_eq!(volcano.facts["tested"], Value::from(200));
    assert_eq!(volcano.facts["up"], Value::from(20));
    assert_eq!(volcano.facts["down"], Value::from(10));
    let sentence = volcano.sentence.expect("a volcano says what it shows");
    assert!(
        sentence.starts_with("30 of 200 genes pass the cutoffs"),
        "{sentence}"
    );
    assert!(sentence.contains("doesn't say which group is higher"));

    // Shown as run by Sandhill, among the session's plots.
    let plots: Value = client
        .call(Call::SessionPlots {
            session: session.id.clone(),
            limit: None,
        })
        .await
        .unwrap();
    assert!(
        plots["plots"]
            .as_array()
            .is_some_and(|p| p.iter().any(|plot| plot["by"] == "Sandhill")),
        "no plot by Sandhill: {plots}"
    );

    let top = run(QuickRequest::Plot {
        plot: QuickPlot::TopGenes,
        table: "de_results".into(),
        settings: Box::new(settings),
        output: Some("de_results_top_genes".into()),
    })
    .await
    .unwrap();
    assert_eq!(top.output.as_deref(), Some("de_results_top_genes"));
    assert_eq!(top.facts["rows"], Value::from(30));

    // Gene symbols before the Ensembl IDs, from org.Hs.eg.db when it is
    // installed; labels then use them and fall back to the IDs.
    let symbols = |output: Option<&str>| QuickRequest::Symbols {
        table: "de_results".into(),
        column: "id".into(),
        ids: GeneIds::Ensembl,
        organism: "human".into(),
        output: output.map(str::to_string),
    };
    match run(symbols(None)).await {
        Err(err) if format!("{err:#}").contains("Missing R packages") => {
            eprintln!("skipping the gene symbols: {err:#}");
        }
        added => {
            let added = added.unwrap();
            assert_eq!(added.facts["column"], "gene_symbol");
            assert_eq!(added.facts["total"], Value::from(200));
            let mapped = added.facts["mapped"].as_u64().unwrap();
            // ENSG00000000003 is TSPAN6 and ENSG00000000005 TNMD; most of
            // the made-up IDs are no gene.
            assert!((2..200).contains(&mapped), "{}", added.facts);
            let sentence = added.sentence.unwrap();
            assert!(
                sentence.starts_with(&format!("{mapped} of 200 genes got a symbol;")),
                "{sentence}"
            );
            // A reopened session writes the same column again.
            let again = run(symbols(Some("gene_symbol"))).await.unwrap();
            assert_eq!(again.facts["column"], "gene_symbol");
            let named = run(QuickRequest::Pairs {
                table: "de_results".into(),
                key: "id".into(),
                value: "gene_symbol".into(),
            })
            .await
            .unwrap();
            // Every gene has a value: a symbol, or its own ID when it has none.
            assert_eq!(named.pairs.len(), 200, "{:?}", named.pairs);
            assert!(
                named
                    .pairs
                    .contains(&("ENSG00000000003".into(), "TSPAN6".into())),
                "{:?}",
                named.pairs
            );
            assert!(
                named
                    .pairs
                    .contains(&("ENSG00000000001".into(), "ENSG00000000001".into())),
                "{:?}",
                named.pairs
            );
            let symbols_found = named
                .pairs
                .iter()
                .filter(|(id, symbol)| id != symbol)
                .count();
            assert_eq!(symbols_found as u64, mapped);
            let labelled = run(QuickRequest::Plot {
                plot: QuickPlot::TopGenes,
                table: "de_results".into(),
                settings: Box::new(QuickSettings {
                    gene: Some("id".into()),
                    label: Some("gene_symbol".into()),
                    fc: Some("log2FoldChange".into()),
                    padj: Some("padj".into()),
                    ..QuickSettings::default()
                }),
                output: Some("de_results_named".into()),
            })
            .await
            .unwrap();
            assert_eq!(labelled.facts["rows"], Value::from(30));
            let steps = std::fs::read_to_string(Path::new(&folder).join("steps.R")).unwrap();
            assert!(steps.contains(r#""action":"symbols""#), "{steps}");
        }
    }

    // A template's refusal comes back as its plain message.
    let refused = run(QuickRequest::Plot {
        plot: QuickPlot::Ma,
        table: "de_results".into(),
        settings: Box::new(QuickSettings {
            fc: Some("log2FoldChange".into()),
            padj: Some("padj".into()),
            mean: Some("no such column".into()),
            ..QuickSettings::default()
        }),
        output: None,
    })
    .await
    .unwrap_err();
    assert!(
        !format!("{refused:#}").contains("SANDHILL_QUICK"),
        "{refused:#}"
    );

    match run(QuickRequest::Workbook {
        path: "results/de results.xlsx".into(),
        readme: vec![("Comparison".into(), "Not recorded".into())],
        sheets: vec![
            ("de_results".into(), "de_results".into()),
            ("top genes".into(), "de_results_top_genes".into()),
        ],
    })
    .await
    {
        Err(err) if format!("{err:#}").contains("Missing R packages") => {
            eprintln!("skipping the workbook: {err:#}");
        }
        other => {
            other.unwrap();
            assert!(Path::new(&folder).join("results/de results.xlsx").is_file());
        }
    }

    // Outside the session folder is refused before R sees it.
    assert!(
        run(QuickRequest::Load {
            file: "../de results.csv".into(),
            sheet: None,
            name: "x".into(),
        })
        .await
        .is_err()
    );

    let steps = std::fs::read_to_string(Path::new(&folder).join("steps.R")).unwrap();
    assert!(steps.contains("source(\".sandhill/quick.R\")"));
    assert!(steps.contains("\"action\":\"load\""));
    assert!(steps.contains("\"plot\":\"volcano\""));
    assert!(Path::new(&folder).join(".sandhill/quick.R").is_file());

    // Kept where and as the user says, trusted alone, with a link to the
    // original table; later results follow it there.
    let kept: String = client
        .call(Call::QuickKeep {
            project: folder.clone(),
            parent: downloads.to_string_lossy().into_owned(),
            name: "DE for Anna".into(),
        })
        .await
        .unwrap();
    let kept = Path::new(&kept);
    assert_eq!(kept, downloads.join("DE for Anna"));
    assert_eq!(
        std::fs::read_link(kept.join("de results.csv")).unwrap(),
        downloads.join("de results.csv")
    );
    assert!(kept.join("steps.R").is_file());
    let trusted: Vec<TrustedFolder> = client.call(Call::ListTrustedFolders).await.unwrap();
    let canonical = |p: &Path| std::fs::canonicalize(p).unwrap();
    assert!(
        trusted
            .iter()
            .any(|t| canonical(Path::new(&t.path)) == canonical(kept))
    );
    assert!(
        !trusted
            .iter()
            .any(|t| canonical(Path::new(&t.path)) == canonical(&downloads))
    );
    run(QuickRequest::Plot {
        plot: QuickPlot::UpDown,
        table: "de_results".into(),
        settings: Box::new(QuickSettings {
            fc: Some("log2FoldChange".into()),
            padj: Some("padj".into()),
            ..QuickSettings::default()
        }),
        output: None,
    })
    .await
    .unwrap();
    let steps = std::fs::read_to_string(kept.join("steps.R")).unwrap();
    assert!(steps.contains("\"plot\":\"up_down\""), "{steps}");

    // Done with: the session in Sandhill's storage goes; the kept folder stays.
    client
        .call::<Value>(Call::QuickDiscard {
            project: folder.clone(),
        })
        .await
        .unwrap();
    assert!(!Path::new(&folder).exists());
    assert!(kept.join("de results.csv").is_file());

    let additional = downloads.join("additional.csv");
    std::fs::write(&additional, deseq2_csv()).unwrap();
    let names: Vec<String> = client
        .call(Call::QuickAddTables {
            project: kept.to_string_lossy().into_owned(),
            tables: vec![additional.to_string_lossy().into_owned()],
        })
        .await
        .unwrap();
    assert_eq!(names, ["additional.csv"]);
    assert_eq!(
        std::fs::read_link(kept.join(&names[0])).unwrap(),
        additional
    );
}

struct Mcp {
    _child: Child,
    send: ChildStdin,
    receive: Lines<BufReader<ChildStdout>>,
}

impl Mcp {
    fn start(state: &Path, socket: &Path, project: &Path) -> io::Result<Self> {
        let mut child = Command::new(env!("CARGO_BIN_EXE_sandhilld"))
            .arg("--state-dir")
            .arg(state)
            .arg("--socket")
            .arg(socket)
            .arg("mcp")
            .arg("--project")
            .arg(project)
            .env_remove("SANDHILL_TERMINAL")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let send = child.stdin.take().unwrap();
        let receive = BufReader::new(child.stdout.take().unwrap()).lines();
        Ok(Self {
            _child: child,
            send,
            receive,
        })
    }

    async fn rpc(&mut self, method: &str, params: Value) -> Value {
        let request = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        self.send
            .write_all(format!("{request}\n").as_bytes())
            .await
            .unwrap();
        let response = tokio::time::timeout(Duration::from_secs(120), self.receive.next_line())
            .await
            .expect("MCP timed out")
            .unwrap()
            .expect("MCP exited");
        let message: Value = serde_json::from_str(&response).unwrap();
        assert!(message.get("error").is_none(), "{message}");
        message["result"].clone()
    }

    async fn tool(&mut self, name: &str, arguments: Value) -> Value {
        self.rpc("tools/call", json!({"name": name, "arguments": arguments}))
            .await
    }
}

fn tool_json(result: &Value) -> Value {
    assert_eq!(result["isError"], false, "{result}");
    serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap()
}

#[tokio::test]
async fn the_tools_tell_the_python_guide_helper_to_use_python() {
    let dir = common::tempdir().unwrap();
    let state = dir.path().join("state");
    let (_daemon, socket) = start(&state).await;
    let client = Client::connect_unix(&socket).await.unwrap();
    let matrix = dir.path().join("filtered_feature_bc_matrix");
    std::fs::create_dir(&matrix).unwrap();
    for file in ["barcodes.tsv", "features.tsv", "matrix.mtx"] {
        std::fs::write(matrix.join(file), "").unwrap();
    }
    let project: String = client
        .call(Call::GuidedCreate {
            kind: GuidedKind::SingleCell,
            language: GuidedLanguage::Python,
            parent: dir.path().to_str().unwrap().into(),
            name: "Python Guide".into(),
            inputs: vec![matrix.to_str().unwrap().into()],
            sheet: None,
        })
        .await
        .unwrap();
    let init = Mcp::start(&state, &socket, Path::new(&project))
        .unwrap()
        .rpc("initialize", json!({"protocolVersion": "2025-06-18"}))
        .await;
    let prompt = init["instructions"].as_str().unwrap();
    assert!(prompt.contains("This guided analysis uses Python"));
    assert!(prompt.contains("Call guide_state first"));
    assert!(!prompt.contains(".sandhill/analysis.json"));
    assert!(!prompt.contains("Explore a Table window"));
    assert!(prompt.contains("Compare conditions"));
    assert!(!prompt.contains("only write your own R code"));
    assert!(!prompt.contains("PubOmixR"));
}

/// The Guide's tools for agents (`docs/design/ai-guide-plan.md`, Q1318,
/// Q1322, Q1330), through the tool server an agent is given: a guided
/// analysis is told about the Guide, reads its steps from the record and
/// the window's open step, and a suggestion is kept as a card that
/// changes nothing in the analysis. No kernel is needed: the tools read
/// and write files only.
#[tokio::test]
async fn the_guides_tools_read_the_steps_and_keep_a_suggestion_without_changing_them() {
    use sandhill_proto::{
        GuideSuggestion, GuideSuggestionState, GuidedStepId, Known, QuickCard, QuickFactor,
    };

    let dir = common::tempdir().unwrap();
    let state = dir.path().join("state");
    let (_daemon, socket) = start(&state).await;
    let client = Client::connect_unix(&socket).await.unwrap();
    let counts = dir.path().join("counts.csv");
    let mut table = String::from("gene,Vehicle_1,Vehicle_2,Vehicle_3,R1881_1,R1881_2,R1881_3\n");
    for i in 0..50 {
        writeln!(table, "ENSG{:011},10,12,11,30,28,31", i + 1).unwrap();
    }
    std::fs::write(&counts, table).unwrap();
    let project: String = client
        .call(Call::GuidedCreate {
            kind: GuidedKind::BulkRnaseq,
            language: GuidedLanguage::R,
            parent: dir.path().to_str().unwrap().into(),
            name: "LNCaP R1881".into(),
            inputs: vec![counts.to_str().unwrap().into()],
            sheet: None,
        })
        .await
        .unwrap();
    let folder = Path::new(&project);
    // The samples' factors, as Your samples saves them on the card.
    let mut card: QuickCard = client
        .call(Call::QuickCard {
            project: project.clone(),
        })
        .await
        .unwrap();
    let samples = [
        "Vehicle_1",
        "Vehicle_2",
        "Vehicle_3",
        "R1881_1",
        "R1881_2",
        "R1881_3",
    ];
    let factor = |name: &str, level: &dyn Fn(usize) -> String| {
        QuickFactor::from_pairs(
            name.into(),
            samples
                .iter()
                .enumerate()
                .map(|(i, s)| ((*s).to_string(), level(i)))
                .collect(),
        )
    };
    card.factors = Some(Known::told(vec![
        factor("group", &|i| {
            if i < 3 { "Vehicle" } else { "R1881" }.to_string()
        }),
        factor("day", &|i| format!("day{}", i % 3 + 1)),
    ]));
    client
        .call::<Value>(Call::SaveQuickCard {
            project: project.clone(),
            card,
        })
        .await
        .unwrap();
    let record = || std::fs::read(folder.join(".sandhill/analysis.json")).unwrap();
    let before = record();

    let mut mcp = Mcp::start(&state, &socket, folder).unwrap();
    let init = mcp
        .rpc("initialize", json!({"protocolVersion": "2025-06-18"}))
        .await;
    let told = init["instructions"].as_str().unwrap();
    assert!(told.contains("Call guide_state first"), "{told}");
    // It got Explore a Table's words until 2026-12-13 (Q1330).
    assert!(!told.contains("Explore a Table window"), "{told}");
    assert!(!told.contains("There is no editor"), "{told}");
    let listed = mcp.rpc("tools/list", json!({})).await;
    let tools: Vec<&str> = listed["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    for name in ["guide_state", "guide_suggest", "quick_state", "view_table"] {
        assert!(tools.contains(&name), "{name} in {tools:?}");
    }

    // With no window, the first step not done is given.
    let state_now = tool_json(&mcp.tool("guide_state", json!({})).await);
    assert_eq!(state_now["analysis"]["kind"], "Bulk RNA-seq");
    assert_eq!(state_now["open_step"], Value::Null);
    let names: Vec<&str> = state_now["steps"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|step| step["name"].as_str())
        .collect();
    assert_eq!(
        names,
        [
            "Experiment design",
            "Your samples",
            "Quality check",
            "Find changed genes",
            "Pathways",
            "Report"
        ]
    );
    let changed = names
        .iter()
        .position(|name| *name == "Find changed genes")
        .unwrap();
    let first_open = state_now["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|step| !step["status"].as_str().unwrap().starts_with("done"))
        .unwrap();
    assert_eq!(state_now["step"]["name"], first_open["name"]);
    // A window with the Guide on Find changed genes: that step is given.
    let mut window = Client::connect_unix(&socket).await.unwrap();
    window
        .set_focus(
            &project,
            Focus {
                explore: true,
                guide_step: Some(GuidedStepId::Changed),
                ..Focus::default()
            },
        )
        .await
        .unwrap();
    let state_now = tool_json(&mcp.tool("guide_state", json!({})).await);
    assert_eq!(state_now["open_step"], "changed");
    assert_eq!(state_now["step"]["name"], "Find changed genes");
    assert_eq!(state_now["step"]["status"], "not run");
    assert_eq!(
        state_now["step"]["can_suggest"]["batch_factors"],
        json!(["day"])
    );
    let named = tool_json(&mcp.tool("guide_state", json!({"step": "quality"})).await);
    assert_eq!(named["step"]["name"], "Quality check");
    assert_eq!(named["step"]["can_suggest"], Value::Null);

    // What a step doesn't offer is refused with the reason: code, a factor
    // that isn't there, a step that takes no suggestion yet.
    let refused = |result: &Value| {
        assert_eq!(result["isError"], true, "{result}");
        result["content"][0]["text"].as_str().unwrap().to_string()
    };
    let suggestion = |changes: Value| {
        json!({"step": "changed", "title": "Compare within each day",
            "reason": "The day-2 samples sit apart on the PCA.", "changes": changes})
    };
    let code = mcp
        .tool(
            "guide_suggest",
            suggestion(json!({"code": "dds <- DESeq(dds)"})),
        )
        .await;
    assert!(refused(&code).contains("only method or batch"));
    let donor = mcp
        .tool(
            "guide_suggest",
            suggestion(json!({"batch": {"mode": "model", "factor": "donor"}})),
        )
        .await;
    assert!(refused(&donor).contains("It offers: day."));
    let mut quality = suggestion(json!({"method": "edger"}));
    quality["step"] = json!("quality");
    let quality = mcp.tool("guide_suggest", quality).await;
    assert!(refused(&quality).contains("Quality check can't take a suggestion yet"));
    assert!(!folder.join(".sandhill/suggestions.json").exists());

    // A suggestion the step can take waits as a card: the window is told,
    // the agent is told nothing changed, and nothing did.
    let kept = tool_json(
        &mcp.tool(
            "guide_suggest",
            suggestion(json!({"batch": {"mode": "model", "factor": "day"}})),
        )
        .await,
    );
    assert_eq!(kept["state"], "waiting");
    assert_eq!(kept["step"], "Find changed genes");
    assert_eq!(kept["shown_as"][0]["label"], "Batch handling");
    assert_eq!(kept["shown_as"][0]["to"], "Batch in the model");
    let request = window.next_request().await.unwrap();
    assert_eq!(request.method, "guide_suggested");
    assert_eq!(request.project, project);
    let waiting: Vec<GuideSuggestion> = client
        .call(Call::GuideSuggestions {
            project: project.clone(),
        })
        .await
        .unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].state, GuideSuggestionState::Waiting);
    assert_eq!(waiting[0].title, "Compare within each day");
    assert_eq!(record(), before);
    let state_now = tool_json(&mcp.tool("guide_state", json!({})).await);
    assert_eq!(state_now["step"]["suggestions"][0]["state"], "waiting");
    assert_eq!(state_now["steps"][changed]["suggestions_waiting"], 1);

    // Apply on the card is recorded once, and the agent reads it.
    client
        .call::<Value>(Call::GuideSuggestionSet {
            project: project.clone(),
            id: waiting[0].id.clone(),
            state: GuideSuggestionState::Applied,
        })
        .await
        .unwrap();
    assert!(
        client
            .call::<Value>(Call::GuideSuggestionSet {
                project: project.clone(),
                id: waiting[0].id.clone(),
                state: GuideSuggestionState::Dismissed,
            })
            .await
            .is_err()
    );
    let state_now = tool_json(&mcp.tool("guide_state", json!({})).await);
    assert_eq!(state_now["step"]["suggestions"][0]["state"], "applied");
    assert_eq!(state_now["steps"][changed]["suggestions_waiting"], 0);
    // Recording Apply is not applying: the record is the window's to save.
    assert_eq!(record(), before);

    // An ordinary project has none of these tools.
    let mut normal = Mcp::start(&state, &socket, dir.path()).unwrap();
    assert_eq!(normal.tool("guide_state", json!({})).await["isError"], true);
}

#[tokio::test]
async fn only_explore_tools_reach_the_registered_explore_window() {
    let dir = common::tempdir().unwrap();
    let state = dir.path().join("state");
    std::fs::create_dir_all(&state).unwrap();
    let source = dir.path().join("results.csv");
    std::fs::write(&source, deseq2_csv()).unwrap();
    let (_daemon, socket) = start(&state).await;
    let client = Client::connect_unix(&socket).await.unwrap();
    let mut normal = Mcp::start(&state, &socket, dir.path()).unwrap();
    let ordinary = normal.rpc("tools/list", json!({})).await;
    assert!(
        !ordinary["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"].as_str().unwrap().starts_with("quick_"))
    );
    assert_eq!(normal.tool("quick_state", json!({})).await["isError"], true);

    let folder: String = client
        .call(Call::QuickStart {
            tables: vec![source.to_string_lossy().into_owned()],
            new_table: false,
        })
        .await
        .unwrap();
    let mut explore = Mcp::start(&state, &socket, Path::new(&folder)).unwrap();
    let listed = explore.rpc("tools/list", json!({})).await;
    let names: Vec<_> = listed["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|tool| {
            tool["name"]
                .as_str()
                .filter(|name| name.starts_with("quick_"))
        })
        .collect();
    assert_eq!(names, ["quick_state", "quick_suggest", "quick_make"]);
    let init = explore
        .rpc("initialize", json!({"protocolVersion": "2025-06-18"}))
        .await;
    assert!(
        init["instructions"]
            .as_str()
            .unwrap()
            .contains("Call quick_state first")
    );

    // A normal project editor can be open at the same path, but cannot
    // act on the live Explore card.
    client.set_focus(&folder, Focus::default()).await.unwrap();
    let closed = explore.tool("quick_state", json!({})).await;
    assert_eq!(closed["isError"], true);
    assert!(
        closed["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Open this session in Explore a Table")
    );

    let mut window = Client::connect_unix(&socket).await.unwrap();
    window
        .set_focus(
            &folder,
            Focus {
                explore: true,
                ..Focus::default()
            },
        )
        .await
        .unwrap();
    let routes = [
        ("quick_state", json!({}), json!({"tables": ["results"]})),
        (
            "quick_suggest",
            json!({"organism": "human"}),
            json!({"set": ["organism"], "skipped": []}),
        ),
        (
            "quick_make",
            json!({"plot": "up_down"}),
            json!({"missing": ["the adjusted p-value column"]}),
        ),
    ];
    for (method, params, expected) in routes {
        let (result, ()) = tokio::join!(explore.tool(method, params.clone()), async {
            let request = window.next_request().await.unwrap();
            assert_eq!(request.project, folder);
            assert_eq!(request.method, method);
            assert_eq!(request.params, params);
            window
                .call::<Value>(Call::Answer {
                    id: request.id,
                    result: Some(expected.clone()),
                    error: None,
                })
                .await
                .unwrap();
        });
        assert_eq!(tool_json(&result), expected);
    }
    let (result, ()) = tokio::join!(explore.tool("quick_suggest", json!({})), async {
        let request = window.next_request().await.unwrap();
        window
            .call::<Value>(Call::Answer {
                id: request.id,
                result: None,
                error: Some("Wait for the card to finish loading.".into()),
            })
            .await
            .unwrap();
    });
    assert_eq!(result["isError"], true);
    assert!(
        result["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Wait for the card to finish loading.")
    );

    // The window can run R on its connection before sending the answer.
    if common::find_kernel("ir", None).await.is_err() {
        eprintln!("skipping the quick_make R run: Jupyter kernel \"ir\" is not installed");
        return;
    }
    let session: SessionInfo = window
        .call(Call::StartSession {
            kernel: "ir".into(),
            cwd: Some(folder.clone()),
            project: Some(folder.clone()),
        })
        .await
        .unwrap();
    let _: QuickResult = window
        .call(Call::QuickRun {
            session: session.id.clone(),
            project: folder.clone(),
            request: QuickRequest::Load {
                file: "results.csv".into(),
                sheet: None,
                name: "results".into(),
            },
            guided_step: None,
        })
        .await
        .unwrap();
    let (result, ()) = tokio::join!(
        explore.tool("quick_make", json!({"plot": "up_down", "table": "results"})),
        async {
            let request = window.next_request().await.unwrap();
            assert_eq!(request.method, "quick_make");
            assert_eq!(request.params["table"], "results");
            let made = window
                .call::<QuickResult>(Call::QuickRun {
                    session: session.id.clone(),
                    project: folder.clone(),
                    request: QuickRequest::Plot {
                        plot: QuickPlot::UpDown,
                        table: "results".into(),
                        output: None,
                        settings: Box::new(QuickSettings {
                            fc: Some("log2FoldChange".into()),
                            padj: Some("padj".into()),
                            ..QuickSettings::default()
                        }),
                    },
                    guided_step: None,
                })
                .await;
            let (result, error) = match made {
                Ok(result) => (
                    Some(json!({"summary": result.sentence, "numbers": result.facts})),
                    None,
                ),
                Err(err) => (None, Some(err.to_string())),
            };
            window
                .call::<Value>(Call::Answer {
                    id: request.id,
                    result,
                    error,
                })
                .await
                .unwrap();
        }
    );
    let plots: Value = window
        .call(Call::SessionPlots {
            session: session.id.clone(),
            limit: None,
        })
        .await
        .unwrap();
    window.shutdown(&session.id).await.unwrap();
    if result["isError"] == true
        && result["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Missing R packages")
    {
        eprintln!(
            "skipping the quick_make R run: {}",
            result["content"][0]["text"]
        );
        return;
    }
    let made = tool_json(&result);
    assert!(
        plots["plots"]
            .as_array()
            .is_some_and(|plots| plots.iter().any(|plot| plot["by"] == "Sandhill")),
        "no Up/Down plot by Sandhill: {plots}"
    );
    assert_eq!(made["numbers"]["up"], 20);
    assert_eq!(made["numbers"]["down"], 10);
    assert!(
        made["summary"]
            .as_str()
            .unwrap()
            .contains("doesn't say which group is higher")
    );
}

#[tokio::test]
async fn gzipped_tables_and_counts_archives_open_in_explore() {
    use flate2::{Compression, write::GzEncoder};
    use sandhill_proto::{QuickArchiveMember, QuickArchiveOpened, QuickArchiveSelection};
    use std::io::Write as _;
    use zip::write::SimpleFileOptions;

    if common::find_kernel("ir", None).await.is_err() {
        eprintln!("skipping compressed Explore tables: Jupyter kernel \"ir\" is not installed");
        return;
    }
    let dir = common::tempdir().unwrap();
    let state = dir.path().join("state");
    let downloads = dir.path().join("Downloads");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::create_dir_all(&downloads).unwrap();
    let plain = downloads.join("de results.csv");
    let compressed = downloads.join("de results.csv.gz");
    let csv = deseq2_csv();
    std::fs::write(&plain, &csv).unwrap();
    let gzip = |content: &[u8]| {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(content).unwrap();
        encoder.finish().unwrap()
    };
    std::fs::write(&compressed, gzip(csv.as_bytes())).unwrap();

    let archive = downloads.join("study_RAW.zip");
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file(
        "one/GSM123_control_counts.txt.gz",
        SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(&gzip(
        b"ENSG00000000001\t3\nENSG00000000002\t7\nENSG00000000003\t9\n__no_feature\t5\n",
    ))
    .unwrap();
    zip.start_file(
        "two/GSM456_treated_counts.tsv",
        SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(b"gene_id\treads\nENSG00000000002\t12\nENSG00000000004\t2\nENSG00000000001\t10\nENSG00000000005\t1\n").unwrap();
    let original_archive = zip.finish().unwrap().into_inner();
    std::fs::write(&archive, &original_archive).unwrap();

    let (_daemon, socket) = start(&state).await;
    let client = Client::connect_unix(&socket).await.unwrap();
    let archive = archive.to_string_lossy().into_owned();
    let members: Vec<QuickArchiveMember> = client
        .call(Call::QuickListArchive {
            path: archive.clone(),
        })
        .await
        .unwrap();
    assert_eq!(members.len(), 2);
    assert!(members.iter().all(|member| member.sample_counts));
    let selection = QuickArchiveSelection {
        path: archive.clone(),
        members,
    };
    let opened: QuickArchiveOpened = client
        .call(Call::QuickOpenArchives {
            project: None,
            tables: vec![plain.to_string_lossy().into_owned()],
            archives: vec![selection.clone()],
            combine: true,
        })
        .await
        .unwrap();
    let folder = opened.folder;
    let counts = opened.combine.unwrap();
    let added: Vec<String> = client
        .call(Call::QuickAddTables {
            project: folder.clone(),
            tables: vec![compressed.to_string_lossy().into_owned()],
        })
        .await
        .unwrap();
    assert_eq!(added, ["de results.csv.gz"]);
    assert!(
        std::fs::symlink_metadata(Path::new(&folder).join(&added[0]))
            .unwrap()
            .is_symlink()
    );
    assert_eq!(std::fs::read_dir(&downloads).unwrap().count(), 3);
    assert_eq!(std::fs::read(&archive).unwrap(), original_archive);

    let session: SessionInfo = client
        .call(Call::StartSession {
            kernel: "ir".into(),
            cwd: Some(folder.clone()),
            project: Some(folder.clone()),
        })
        .await
        .unwrap();
    let run = |request: QuickRequest| {
        client.call::<QuickResult>(Call::QuickRun {
            session: session.id.clone(),
            project: folder.clone(),
            request,
            guided_step: None,
        })
    };
    let load = |file: &str, name: &str| {
        run(QuickRequest::Load {
            file: file.into(),
            sheet: None,
            name: name.into(),
        })
    };
    let plain = load("de results.csv", "plain")
        .await
        .unwrap()
        .table
        .unwrap();
    let compressed = load(&added[0], "compressed").await.unwrap().table.unwrap();
    assert_eq!(plain.columns, compressed.columns);
    assert_eq!(plain.rows, compressed.rows);
    assert_eq!(plain.recognition, compressed.recognition);

    let made = run(QuickRequest::CombineCounts {
        files: counts.files.clone(),
        file: counts.file.clone(),
        name: "combined_counts".into(),
    })
    .await
    .unwrap();
    let combined = made.table.unwrap();
    assert_eq!(combined.rows, 2);
    assert_eq!(combined.recognition.kind, QuickTableKind::Counts);
    assert_eq!(
        combined.recognition.samples,
        ["GSM123_control", "GSM456_treated"]
    );
    assert_eq!(made.facts["kept"], 2);
    assert_eq!(made.facts["inputs"][0]["genes"], 3);
    assert_eq!(made.facts["inputs"][1]["genes"], 4);
    assert_eq!(
        made.sentence.as_deref(),
        Some(
            "Kept 2 genes found in every sample. Genes in each file: GSM123_control: 3; GSM456_treated: 4."
        )
    );
    let output = Path::new(&folder).join(&counts.file);
    let csv = std::fs::read_to_string(&output).unwrap();
    assert_eq!(
        csv,
        "\"gene\",\"GSM123_control\",\"GSM456_treated\"\n\"ENSG00000000001\",3,10\n\"ENSG00000000002\",7,12\n"
    );
    let reloaded = load(&counts.file, "reloaded").await.unwrap().table.unwrap();
    assert_eq!(reloaded.columns, combined.columns);
    assert_eq!(reloaded.recognition, combined.recognition);

    let kept: String = client
        .call(Call::QuickKeep {
            project: folder.clone(),
            parent: downloads.to_string_lossy().into_owned(),
            name: "Combined study".into(),
        })
        .await
        .unwrap();
    let kept = Path::new(&kept);
    for name in ["de results.csv", "de results.csv.gz"] {
        assert_eq!(
            std::fs::read_link(kept.join(name)).unwrap(),
            downloads.join(name)
        );
    }
    for file in &counts.files {
        assert!(
            std::fs::symlink_metadata(kept.join(file))
                .unwrap()
                .is_file()
        );
        assert_eq!(
            std::fs::read(kept.join(file)).unwrap(),
            std::fs::read(Path::new(&folder).join(file)).unwrap()
        );
    }
    assert_eq!(
        std::fs::read_to_string(kept.join(&counts.file)).unwrap(),
        csv
    );
    assert!(
        std::fs::symlink_metadata(kept.join(&counts.file))
            .unwrap()
            .is_file()
    );
    let steps = std::fs::read_to_string(kept.join("steps.R")).unwrap();
    assert!(steps.contains(r#""action":"combine_counts""#), "{steps}");
    assert!(!steps.contains(&folder), "{steps}");

    let opened: QuickArchiveOpened = client
        .call(Call::QuickOpenArchives {
            project: Some(folder.clone()),
            tables: Vec::new(),
            archives: vec![QuickArchiveSelection {
                members: vec![selection.members[1].clone()],
                ..selection
            }],
            combine: false,
        })
        .await
        .unwrap();
    assert_eq!(opened.files, ["GSM456_treated_counts.tsv"]);
    assert!(opened.combine.is_none());
    assert!(Path::new(&folder).join(&opened.files[0]).is_file());
    assert!(
        std::fs::symlink_metadata(kept.join(&opened.files[0]))
            .unwrap()
            .is_file()
    );
    client.shutdown(&session.id).await.unwrap();
}
