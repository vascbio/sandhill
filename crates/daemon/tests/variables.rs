//! The Variables pane and the Console, against real kernels: listing a
//! session's variables and their parts, deleting them, and a session's runs
//! for its Console. Each test skips (and says so) when its kernel isn't
//! installed.

use crate::common;

use common::daemon::{TestDaemon, have_kernel, run};

use std::time::Duration;

use sandhill_proto::client::Client;
use sandhill_proto::{Call, CellRef, TableRows, Variable, skips};

const TIMEOUT: Duration = Duration::from_secs(90);

async fn list(client: &Client, session: &str, path: &[&str]) -> Vec<Variable> {
    let path: Vec<String> = path.iter().map(|s| s.to_string()).collect();
    tokio::time::timeout(TIMEOUT, client.list_variables(session, &path))
        .await
        .expect("listing timed out")
        .unwrap_or_else(|e| panic!("listing {path:?} failed: {e}"))
        .variables
}

fn find<'a>(variables: &'a [Variable], name: &str) -> &'a Variable {
    variables
        .iter()
        .find(|v| v.name == name)
        .unwrap_or_else(|| panic!("no {name} in {variables:#?}"))
}

fn names(variables: &[Variable]) -> Vec<&str> {
    variables.iter().map(|v| v.name.as_str()).collect()
}

#[tokio::test]
async fn python_variables_are_listed_opened_and_deleted() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let mut client = daemon.client().await;
    let session = client.start_session("python3", None).await.unwrap().id;
    run(
        &mut client,
        &session,
        "import os\nn = 3\nlabel = 'pbmc'\nconfig = {'res': 0.5, 'genes': ['CD3E', 'MS4A1']}\nxs = [1, 2, 3]\ndef qc(adata, min_genes=200): pass\nclass Cells: pass\ncells = Cells()",
        None,
        None,
    )
    .await;

    let all = list(&client, &session, &[]).await;
    assert_eq!(find(&all, "n").kind, "value");
    assert_eq!(find(&all, "n").summary, "3");
    assert_eq!(find(&all, "label").summary, "'pbmc'");
    assert_eq!(find(&all, "qc").kind, "function");
    assert!(
        find(&all, "qc").summary.contains("min_genes=200"),
        "{all:#?}"
    );
    let config = find(&all, "config");
    assert!(config.children && config.kind == "data");
    assert_eq!(find(&all, "cells").class, "Cells");
    assert!(
        !names(&all).contains(&"os") && !names(&all).contains(&"Cells"),
        "modules and classes are left out: {all:#?}"
    );
    // The listing leaves nothing in the session's history.
    let history = client.history(&session, 0, None).await.unwrap();
    assert!(
        history
            .events
            .iter()
            .all(|e| !e.content.to_string().contains("_sandhill")),
        "{:#?}",
        history.events
    );

    let parts = list(&client, &session, &["config"]).await;
    assert_eq!(names(&parts), ["res", "genes"]);
    let genes = list(&client, &session, &["config", "genes"]).await;
    assert_eq!(names(&genes), ["[0]", "[1]"]);
    assert_eq!(genes[1].summary, "'MS4A1'");
    assert!(
        client
            .list_variables(&session, &["nope".into()])
            .await
            .is_err()
    );

    let has_numpy = {
        run(&mut client, &session, "try:\n    import numpy as np\n    big = np.zeros((1000, 100))\nexcept ImportError:\n    pass", None, None).await;
        names(&list(&client, &session, &[]).await).contains(&"big")
    };
    if has_numpy {
        let all = list(&client, &session, &[]).await;
        assert_eq!(find(&all, "big").size, Some(800_000));
        assert!(
            find(&all, "big").summary.starts_with("1,000 × 100"),
            "{all:#?}"
        );
    } else {
        skips::part("an array", skips::python_packages("numpy"));
    }

    let has_pandas = {
        run(&mut client, &session, "try:\n    import pandas as pd\n    obs = pd.DataFrame({'cluster': ['0', '1', '0'], 'n_genes': [812, 1043, 655]})\nexcept ImportError:\n    pass", None, None).await;
        names(&list(&client, &session, &[]).await).contains(&"obs")
    };
    if has_pandas {
        let all = list(&client, &session, &[]).await;
        let obs = find(&all, "obs");
        assert_eq!(obs.class, "DataFrame");
        assert!(
            obs.summary.starts_with("3 × 2; columns: cluster, n_genes"),
            "{obs:?}"
        );
        let columns = list(&client, &session, &["obs"]).await;
        assert_eq!(names(&columns), ["cluster", "n_genes"]);
        assert_eq!(columns[1].class, "Series");
        assert!(columns[1].summary.contains("812, 1043, 655"), "{columns:?}");
    } else {
        skips::part("a data frame", skips::python_packages("pandas"));
    }

    let has_anndata = {
        run(&mut client, &session, "try:\n    import anndata as ad\n    import numpy as np\n    adata = ad.AnnData(np.ones((4, 3), dtype='float32'))\n    adata.obs['group'] = ['a', 'a', 'b', 'b']\n    adata.obsm['X_umap'] = np.zeros((4, 2))\nexcept ImportError:\n    pass", None, None).await;
        names(&list(&client, &session, &[]).await).contains(&"adata")
    };
    if has_anndata {
        let all = list(&client, &session, &[]).await;
        let adata = find(&all, "adata");
        assert!(adata.children);
        assert_eq!(
            adata.summary, "4 obs × 3 vars; obs: group; obsm: X_umap",
            "no layers to name"
        );
        let parts = list(&client, &session, &["adata"]).await;
        assert_eq!(names(&parts), ["X", "obs", "var", "obsm"]);
        let obs = list(&client, &session, &["adata", "obs"]).await;
        assert_eq!(names(&obs), ["group"]);
        let obsm = list(&client, &session, &["adata", "obsm"]).await;
        assert_eq!(names(&obsm), ["X_umap"]);
        assert!(obsm[0].summary.starts_with("4 × 2"), "{obsm:?}");
    } else {
        skips::part("an AnnData", skips::python_packages("anndata"));
    }

    // An output IPython keeps (Out, _) doesn't keep a deleted variable alive.
    run(
        &mut client,
        &session,
        "import weakref\ncells_ref = weakref.ref(cells)",
        None,
        None,
    )
    .await;
    run(&mut client, &session, "cells", None, None).await;
    client
        .delete_variables(
            &session,
            &[
                "cells".into(),
                "big".into(),
                "xs".into(),
                "gone_already".into(),
            ],
        )
        .await
        .unwrap();
    let all = list(&client, &session, &[]).await;
    assert!(
        ["cells", "big", "xs"]
            .iter()
            .all(|name| !names(&all).contains(name)),
        "{all:#?}"
    );
    run(
        &mut client,
        &session,
        "alive = cells_ref() is not None",
        None,
        None,
    )
    .await;
    assert_eq!(
        find(&list(&client, &session, &[]).await, "alive").summary,
        "False"
    );
    client.shutdown(&session).await.unwrap();
}

/// After a run the Variables pane and the new conversation page ask for the
/// same list at once, and the kernel reads it once for both: two reads kept
/// it busy past the second that Enter in the Console waits before asking
/// whether code is finished (`app/tests/console_prompt.rs`). Reading `slow`
/// takes 0.6 seconds and says how many times it has been read.
#[tokio::test]
async fn a_list_asked_for_twice_at_once_is_read_once() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let mut client = daemon.client().await;
    let session = client.start_session("python3", None).await.unwrap().id;
    run(
        &mut client,
        &session,
        "import time\nclass Slow:\n    reads = 0\n    def __repr__(self):\n        Slow.reads += 1\n        time.sleep(0.6)\n        return f'read {Slow.reads}'\nslow = Slow()",
        None,
        None,
    )
    .await;
    let slow = |variables: &[Variable]| find(variables, "slow").summary.clone();
    assert_eq!(slow(&list(&client, &session, &[]).await), "read 1");

    let (first, second) = tokio::join!(list(&client, &session, &[]), list(&client, &session, &[]));
    assert_eq!(
        (slow(&first), slow(&second)),
        ("read 2".into(), "read 2".into())
    );
    // Once that read has ended, the list is read again.
    assert_eq!(slow(&list(&client, &session, &[]).await), "read 3");
    client.shutdown(&session).await.unwrap();
}

#[tokio::test]
async fn r_variables_are_listed_opened_and_deleted() {
    let Some(kernel) = common::any_kernel(&["ark", "ir"]).await else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let mut client = daemon.client().await;
    let session = client.start_session(kernel, None).await.unwrap().id;
    run(
        &mut client,
        &session,
        "res <- 0.5\nmeta <- data.frame(cluster = factor(c('0', '1', '0')), n_genes = c(812L, 1043L, 655L))\nfit <- list(alpha = 1, beta = 'b', 3)\nplot_qc <- function(obj, ...) NULL\nbig <- numeric(1e6)",
        None,
        None,
    )
    .await;

    let all = list(&client, &session, &[]).await;
    assert_eq!(find(&all, "res").kind, "value");
    assert_eq!(find(&all, "res").summary, "0.5");
    let meta = find(&all, "meta");
    assert_eq!(meta.class, "data.frame");
    assert!(meta.children);
    // "×", or "x" where R's locale isn't UTF-8.
    assert!(meta.summary.starts_with("3 "), "{meta:?}");
    assert!(
        meta.summary.ends_with("2; columns: cluster, n_genes"),
        "{meta:?}"
    );
    assert_eq!(find(&all, "plot_qc").kind, "function");
    assert_eq!(find(&all, "plot_qc").summary, "function(obj, ...)");
    assert!(find(&all, "big").size.unwrap() >= 8_000_000);

    let columns = list(&client, &session, &["meta"]).await;
    assert_eq!(names(&columns), ["cluster", "n_genes"]);
    assert_eq!(columns[0].class, "factor");
    assert!(columns[0].summary.contains("2 levels"), "{columns:?}");
    assert!(columns[1].summary.contains("812, 1043, 655"), "{columns:?}");
    let items = list(&client, &session, &["fit"]).await;
    assert_eq!(names(&items), ["alpha", "beta", "[[3]]"]);
    assert_eq!(items[1].summary, "\"b\"");
    assert!(
        client
            .list_variables(&session, &["meta".into(), "nope".into()])
            .await
            .is_err()
    );

    client
        .delete_variables(&session, &["big".into(), "fit".into()])
        .await
        .unwrap();
    let all = list(&client, &session, &[]).await;
    assert!(
        !names(&all).contains(&"big") && !names(&all).contains(&"fit"),
        "{all:#?}"
    );
    assert!(names(&all).contains(&"meta"));
    client.shutdown(&session).await.unwrap();
}

/// The Console lists everything that ran in its session, from wherever:
/// typed, a script's line, a notebook cell or an agent, but not the quiet
/// runs tools use to look around.
#[tokio::test]
async fn the_console_lists_a_sessions_runs() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let mut client = daemon.client().await;
    let session = client.start_session("python3", None).await.unwrap().id;
    let script = CellRef {
        file: dir.path().join("qc.py").to_string_lossy().into_owned(),
        cell_id: "console-0".into(),
    };
    run(&mut client, &session, "x = 40", Some(script.clone()), None).await;
    run(&mut client, &session, "x + 2", None, None).await;
    list(&client, &session, &[]).await;
    run(&mut client, &session, "print(x)", None, Some("Claude")).await;

    let runs = client.session_runs(&session, None).await.unwrap();
    let codes: Vec<&str> = runs.runs.iter().map(|r| r.code.as_str()).collect();
    assert_eq!(codes, ["x = 40", "x + 2", "print(x)"]);
    assert_eq!(runs.runs[0].cell.as_ref(), Some(&script));
    assert_eq!(runs.runs[1].outputs[0]["data"]["text/plain"], "42");
    assert_eq!(runs.runs[2].by.as_deref(), Some("Claude"));
    assert_eq!(runs.runs[2].outputs[0]["text"], "40\n");
    assert!(runs.runs.iter().all(|r| r.finished_ms.is_some()));
    assert!(runs.seq > 0);
    let last = client.session_runs(&session, Some(1)).await.unwrap();
    assert_eq!(last.runs.len(), 1);
    assert_eq!(last.runs[0].code, "print(x)");
    client.shutdown(&session).await.unwrap();
}

/// Collect every returned accessor under a real object, including table
/// columns and nested parts, rather than checking just example strings.
async fn accessor_tree(client: &Client, session: &str, root: &str) -> Vec<(Vec<String>, String)> {
    let mut pending = vec![vec![root.to_string()]];
    let mut found = Vec::new();
    let globals = client.list_variables(session, &[]).await.unwrap();
    found.push((
        vec![root.into()],
        find(&globals.variables, root)
            .accessor
            .clone()
            .expect("root accessor"),
    ));
    while let Some(path) = pending.pop() {
        let listed = client.list_variables(session, &path).await.unwrap();
        assert_eq!(listed.more, 0, "synthetic object must fit in one page");
        for variable in listed.variables {
            let mut child = path.clone();
            child.push(variable.name.clone());
            found.push((
                child.clone(),
                variable.accessor.expect("every node has an accessor"),
            ));
            if variable.children && child.len() < 7 {
                pending.push(child);
            }
        }
        assert!(found.len() < 500, "synthetic object unexpectedly large");
    }
    found
}

#[tokio::test]
async fn ark_seurat_accessors_equal_walked_nodes_and_search_is_quiet() {
    if !have_kernel("ark").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let mut client = daemon.client().await;
    let session = client.start_session("ark", None).await.unwrap().id;
    run(
        &mut client,
        &session,
        "have_packages <- requireNamespace('SeuratObject', quietly = TRUE)",
        None,
        None,
    )
    .await;
    if find(&list(&client, &session, &[]).await, "have_packages").summary != "TRUE" {
        skips::test(skips::r_packages("SeuratObject"));
        client.shutdown(&session).await.unwrap();
        return;
    }
    run(
        &mut client,
        &session,
        r#"counts <- matrix(c(1L,0L,3L,2L,4L,0L,5L,2L,1L,0L,2L,3L), 4,
  dimnames = list(paste0("gene", 1:4), paste0("cell", 1:3)))
seu <- SeuratObject::CreateSeuratObject(counts)
seu@meta.data$nested_obs_column <- c("AlphaValue", "Beta", "Gamma")
seu@assays$legacy <- SeuratObject::CreateAssayObject(counts)
deep <- 1
for (i in 1:8) deep <- list(child = deep)
wide_search <- as.list(seq_len(20005))
"#,
        None,
        None,
    )
    .await;
    let tree = accessor_tree(&client, &session, "seu").await;
    assert!(
        tree.iter()
            .any(|(p, a)| p.last().is_some_and(|s| s == "counts")
                && (a.contains("LayerData(") || a.contains("@counts")))
    );
    let r_vec = |path: &[String]| {
        format!(
            "c({})",
            path.iter()
                .map(|s| serde_json::to_string(s).unwrap())
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    let checks = tree
        .iter()
        .map(|(p, a)| {
            format!(
                "identical(eval(parse(text = {}), envir = globalenv()), .find({})$x)",
                serde_json::to_string(a).unwrap(),
                r_vec(p)
            )
        })
        .collect::<Vec<_>>()
        .join(",\n");
    let check = format!(
        "accessor_ok <- local({{\n{}\nall(c({checks}))\n}})",
        sandhill_daemon::variables::R_WALK
    );
    run(&mut client, &session, &check, None, None).await;
    assert_eq!(
        find(&list(&client, &session, &[]).await, "accessor_ok").summary,
        "TRUE"
    );
    let before = client
        .session_runs(&session, None)
        .await
        .unwrap()
        .runs
        .len();
    let matches = client
        .find_variables(&session, "NESTED_OBS_COLUMN", &["seu".into()])
        .await
        .unwrap();
    assert!(matches.complete, "{matches:?}");
    assert!(
        matches
            .matches
            .iter()
            .any(|m| m.path == ["seu", "meta.data", "nested_obs_column"])
    );
    let column = matches
        .matches
        .iter()
        .find(|m| m.path == ["seu", "meta.data", "nested_obs_column"])
        .unwrap();
    assert!(!column.children && !column.table, "{column:?}");
    let metadata = matches
        .matches
        .iter()
        .find(|m| m.path == ["seu", "meta.data"])
        .unwrap();
    assert!(metadata.children && metadata.table, "{metadata:?}");
    let values = client
        .find_variables(&session, "alphavalue", &["seu".into()])
        .await
        .unwrap();
    assert!(values.matches.iter().any(|m| m.name == "nested_obs_column"));
    assert!(
        !client
            .find_variables(&session, "absent", &["deep".into()])
            .await
            .unwrap()
            .complete
    );
    assert!(
        !client
            .find_variables(&session, "absent", &["wide_search".into()])
            .await
            .unwrap()
            .complete
    );
    assert_eq!(
        client
            .session_runs(&session, None)
            .await
            .unwrap()
            .runs
            .len(),
        before
    );
    client.shutdown(&session).await.unwrap();
}

/// anndata lists X among an object's layers since 0.13, under the key
/// `None`. It is not a layer: the parts, the search and the values must
/// be the layers the object was given, one named "None" among them.
#[tokio::test]
async fn anndata_layers_are_the_ones_it_was_given() {
    let kernels = ["conda-env-omicverse-py", "python3"];
    let Some(kernel) = common::any_kernel(&kernels).await else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let mut client = daemon.client().await;
    let session = client.start_session(kernel, None).await.unwrap().id;
    let code = r#"try:
    import anndata as ad, numpy as np
    have_packages = True
    bare = ad.AnnData(np.full((3, 2), 7.0))
    given = bare.copy()
    given.layers["counts"] = np.full((3, 2), 1.0)
    given.layers["None"] = np.full((3, 2), 2.0)
    part = given[:2]
    no_x = ad.AnnData(obs=given.obs, var=given.var, layers={"None": np.full((3, 2), 3.0)})
except ImportError:
    have_packages = False
plain = {None: 5, "a": 6}"#;
    run(&mut client, &session, code, None, None).await;
    let all = list(&client, &session, &[]).await;
    // A dictionary of the user's own keeps its None.
    assert_eq!(find(&all, "plain").summary, "2 items; keys: None, a");
    let own = list(&client, &session, &["plain"]).await;
    assert_eq!(names(&own), ["None", "a"]);
    assert_eq!(own[0].accessor.as_deref(), Some("plain[None]"));
    if find(&all, "have_packages").summary != "True" {
        skips::test(skips::python_packages("anndata or numpy"));
        return;
    }
    assert!(!names(&list(&client, &session, &["bare"]).await).contains(&"layers"));
    for (object, given, value) in [
        ("given", vec!["counts", "None"], 2.0),
        ("part", vec!["counts", "None"], 2.0),
        ("no_x", vec!["None"], 3.0),
    ] {
        let summary = &find(&all, object).summary;
        let named = format!("; layers: {}", given.join(", "));
        assert!(summary.contains(&named), "{object}: {summary}");
        let parts = list(&client, &session, &[object]).await;
        let items = if given.len() == 1 { "item" } else { "items" };
        assert_eq!(
            find(&parts, "layers").summary,
            format!("{} {items}; keys: {}", given.len(), given.join(", "))
        );
        let layers = list(&client, &session, &[object, "layers"]).await;
        assert_eq!(names(&layers), given, "{object}");
        let named_none = find(&layers, "None");
        assert_eq!(
            named_none.accessor.as_deref(),
            Some(format!("{object}.layers['None']").as_str())
        );
        // The Data Explorer opens the layer, not X.
        assert!(named_none.table, "{object}");
        let path = [object, "layers", "None"].map(String::from);
        let call = Call::TableRows {
            session: session.clone(),
            path: path.to_vec(),
            offset: 0,
            limit: Some(1),
            sort: Vec::new(),
            filters: Vec::new(),
            search: String::new(),
            columns: None,
            column_offset: 0,
            column_limit: None,
            cells_only: false,
        };
        let page: TableRows = client.call(call).await.unwrap();
        assert_eq!(page.values, [[value, value]], "{object}");
        // The search is what the @ menu and agents use.
        let found = client
            .find_variables(&session, "none", &[object.into(), "layers".into()])
            .await
            .unwrap();
        let paths: Vec<_> = found.matches.iter().map(|m| m.path.join("/")).collect();
        assert_eq!(
            paths,
            [format!("{object}/layers"), format!("{object}/layers/None")]
        );
    }
}

#[tokio::test]
async fn anndata_accessors_equal_walked_nodes_and_search_is_bounded() {
    let Some(kernel) = common::any_kernel(&["conda-env-omicverse-py", "python3"]).await else {
        return;
    };
    // The temporary directory cleans up the kernel on every exit path.
    // Graceful shutdown has its own tests.
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let mut client = daemon.client().await;
    let session = client.start_session(kernel, None).await.unwrap().id;
    run(&mut client, &session, "try:\n    import anndata as ad, numpy as np, pandas as pd\n    have_packages = True\nexcept ImportError:\n    have_packages = False", None, None).await;
    if find(&list(&client, &session, &[]).await, "have_packages").summary != "True" {
        skips::test(skips::python_packages("anndata, numpy or pandas"));
        return;
    }
    run(
        &mut client,
        &session,
        r#"adata = ad.AnnData(np.arange(12).reshape(3,4).astype(float))
adata.obs["nested_obs_column"] = ["AlphaValue", "Beta", "Gamma"]
adata.obsm["X_pca"] = np.arange(6).reshape(3,2)
adata.obsm["frame"] = pd.DataFrame({"named column": [1,2,3]}, index=adata.obs_names)
adata.varm["loadings"] = np.arange(8).reshape(4,2)
adata.layers["counts"] = adata.X.copy()
adata.uns["nested"] = {"deeper": {"needle": "AlphaValue"}}
whole = adata.copy()
whole.obsp["near"] = np.arange(9.0).reshape(3,3)
subset = whole[[2, 0], 1:]
deep = 1
for _ in range(8):
    deep = {"child": deep}
wide_search = list(range(20005))
"#,
        None,
        None,
    )
    .await;
    let tree = accessor_tree(&client, &session, "adata").await;
    assert!(
        tree.iter().any(|(_, a)| a == "adata.obsm['X_pca'][:, 0]"),
        "{tree:?}"
    );
    assert!(
        tree.iter()
            .any(|(_, a)| a.contains("['frame']['named column']"))
    );
    // A subset's parts are read from the whole object's.
    let subset = accessor_tree(&client, &session, "subset").await;
    for part in ["X[:, 2]", "varm['loadings'][:, 1]", "obsp['near'][:, 1]"] {
        let accessor = format!("subset.{part}");
        assert!(subset.iter().any(|(_, a)| *a == accessor), "{subset:?}");
    }
    let checks = serde_json::to_string(&[tree, subset].concat()).unwrap();
    let check = format!(
        r#"def _sandhill_check_accessors():
    ns = get_ipython().user_ns
{walk}
    def equal(a, b):
        if a is b:
            return True
        if is_subset(b):
            b = read(b, slice(None), slice(None))
        if isinstance(a, Mapping) and isinstance(b, Mapping):
            return a.keys() == b.keys() and all(equal(a[k], b[k]) for k in a)
        if hasattr(a, "equals"):
            return a.equals(b)
        a, b = [v.toarray() if hasattr(v, "toarray") else v for v in (a, b)]
        return np.array_equal(a, b)
    return all(equal(eval(accessor, ns), walk(path)[0]) for path, accessor in {checks})
accessor_ok = _sandhill_check_accessors()
del _sandhill_check_accessors
"#,
        walk = sandhill_daemon::variables::PYTHON_WALK
    );
    run(&mut client, &session, &check, None, None).await;
    assert_eq!(
        find(&list(&client, &session, &[]).await, "accessor_ok").summary,
        "True"
    );
    let before = client
        .session_runs(&session, None)
        .await
        .unwrap()
        .runs
        .len();
    let matches = client
        .find_variables(&session, "NESTED_OBS_COLUMN", &["adata".into()])
        .await
        .unwrap();
    assert!(matches.complete, "{matches:?}");
    assert!(
        matches
            .matches
            .iter()
            .any(|m| m.path == ["adata", "obs", "nested_obs_column"])
    );
    let column = matches
        .matches
        .iter()
        .find(|m| m.path == ["adata", "obs", "nested_obs_column"])
        .unwrap();
    assert!(!column.children && !column.table, "{column:?}");
    let obs = matches
        .matches
        .iter()
        .find(|m| m.path == ["adata", "obs"])
        .unwrap();
    assert!(obs.children && obs.table, "{obs:?}");
    let values = client
        .find_variables(&session, "alphavalue", &["adata".into()])
        .await
        .unwrap();
    assert!(values.matches.iter().any(|m| m.name == "needle"));
    assert!(
        !client
            .find_variables(&session, "absent", &["deep".into()])
            .await
            .unwrap()
            .complete
    );
    assert!(
        !client
            .find_variables(&session, "absent", &["wide_search".into()])
            .await
            .unwrap()
            .complete
    );
    assert_eq!(
        client
            .session_runs(&session, None)
            .await
            .unwrap()
            .runs
            .len(),
        before
    );
}
