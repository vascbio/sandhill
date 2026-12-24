//! Cells picked on a map, sent to a real R or Python session with the code
//! the map shows: that code reaches the cells picked, counted in the
//! session by their numbers, and never runs on an object that changed.

use sandhill_daemon::cellmap::pick::{Asked, By, CellSet, Listed, What, Why, code};
use sandhill_proto::{
    CELLMAP_CHANGED, CELLMAP_NAME_USED, CellMapInSession, CellMapPickFile, CellMapSend,
};

use super::*;

/// What a map holds of an object when cells are picked on it.
pub(super) struct Seen {
    pub path: Vec<String>,
    pub kind: CellMapObject,
    pub place: CellMapPlace,
    pub positions: String,
    pub names: Vec<Option<String>>,
    pub hash: String,
    pub object: CellMapInSession,
}

/// What one send asks for beside the cells.
struct Send<'a> {
    what: What,
    name: &'a str,
    replace: bool,
    /// The file for many cells, in the session's folder.
    file: &'a str,
}

impl Send<'static> {
    fn of(what: What) -> Self {
        Send {
            what,
            name: "picked_cells",
            replace: false,
            file: "picked_cells.txt",
        }
    }
}

impl Kernel {
    pub(super) async fn see(&self, path: &str, embedding: &str) -> Seen {
        let path: Vec<String> = path.split('/').map(str::to_string).collect();
        let place = CellMapPlace {
            embedding: embedding.into(),
            components: [1, 2],
        };
        let answer: CellMapNames = self
            .client
            .call(Call::CellmapNames {
                session: self.session.clone(),
                path: path.clone(),
                place: Some(place.clone()),
            })
            .await
            .unwrap();
        let points: CellMapPoints = self
            .client
            .call(self.points_call(&path, embedding, [1, 2]))
            .await
            .unwrap();
        // The names' positions are those the map shows.
        assert_eq!(answer.positions, Some(points.hash.clone()));
        let names = download(&self.client, &answer.transfer).await.0;
        Seen {
            kind: self.describe(&path).await.kind,
            path,
            place,
            positions: points.hash,
            names: serde_json::from_slice(&names).unwrap(),
            hash: answer.hash,
            object: answer.object.expect("what the session has"),
        }
    }

    /// Sends cells `picked` as the map does; the code that ran.
    async fn send(&self, seen: &Seen, picked: &CellSet, ask: &Send<'_>) -> Result<Sent, String> {
        let listed = Listed::new(&seen.names, picked);
        let shown = code(
            &listed,
            &Asked {
                kind: seen.kind,
                object: &seen.object,
                cells: seen.names.len() as u64,
                on: "UMAP",
                what: ask.what,
                name: ask.name,
                file: ask.file,
            },
        );
        let file = listed.needs_file().then(|| CellMapPickFile {
            path: format!("{}/{}", seen.object.folder, ask.file),
            cells: picked.to_base64(),
            lines: listed.lines(),
        });
        let run = self
            .client
            .call::<RunStarted>(Call::CellmapSend {
                session: self.session.clone(),
                path: seen.path.clone(),
                place: seen.place.clone(),
                positions: seen.positions.clone(),
                names: seen.hash.clone(),
                send: CellMapSend {
                    code: shown.clone(),
                    name: ask.name.into(),
                    column: ask.what == What::Column,
                    replace: ask.replace,
                    file,
                    values: Vec::new(),
                },
            })
            .await;
        match run {
            Ok(run) => Ok(Sent {
                run,
                code: shown,
                by: listed.by,
            }),
            Err(ClientError::Remote(message)) => Err(message),
            Err(other) => panic!("{other:?}"),
        }
    }

    /// Sends the cells and waits for the code to end well.
    async fn sent(&mut self, seen: &Seen, picked: &CellSet, ask: &Send<'_>) -> Sent {
        let sent = self.send(seen, picked, ask).await.unwrap();
        let event = self.event(&sent.run, EVENT_RUN_FINISHED).await;
        let done: RunFinished = serde_json::from_value(event.content).unwrap();
        assert_eq!(done.status, "ok", "{}", sent.code);
        sent
    }

    /// The names of the session's variables that code could change.
    pub(super) async fn variables(&self) -> Vec<String> {
        let listed = self.client.list_variables(&self.session, &[]).await;
        let own = |name: &String| name.starts_with('_') || name == "cellmap_available";
        let names = listed.unwrap().variables.into_iter().map(|v| v.name);
        let mut names: Vec<String> = names.filter(|name| !own(name)).collect();
        names.sort();
        names
    }
}

struct Sent {
    run: RunStarted,
    code: String,
    by: By,
}

fn python_list(cells: &CellSet) -> String {
    format!("{:?}", cells.iter().collect::<Vec<_>>())
}

fn r_numbers(cells: &CellSet) -> String {
    let numbers: Vec<String> = cells.iter().map(|i| (i + 1).to_string()).collect();
    format!("c({})", numbers.join(", "))
}

/// 120 cells: `few` in the code itself, `many` through a file.
fn few_and_many(cells: usize) -> [CellSet; 2] {
    [
        CellSet::of(cells, |i| i % 7 == 3),
        CellSet::of(cells, |i| i % 7 != 3),
    ]
}

const PY_PICKS: &str = r#"
import warnings; warnings.filterwarnings("ignore")
rng = np.random.default_rng(11)
genes = ["CD3E", "MS4A1", "LYZ", "NKG7"]
logged = np.log1p(rng.poisson(2, (120, 4))).astype("float32")
def make(names):
    made = ad.AnnData(sparse.csr_matrix(logged), obs=pd.DataFrame(index=names), var=pd.DataFrame(index=genes))
    made.obsm["X_umap"] = rng.normal(size=(120, 2)).astype("float32")
    made.obs["number"] = np.arange(120)
    return made
adata = make([f"PBMC-{i:03d}" for i in range(120)])
adata.obs["mine"] = "kept"
# Two samples put together, whose cells kept their barcodes.
both = make([f"PBMC-{i % 60:03d}" for i in range(120)])
"#;

#[tokio::test]
async fn picked_cells_reach_python_as_the_same_cells() {
    let dir = common::tempdir().unwrap();
    let work = common::tempdir().unwrap();
    let Some(mut kernel) = start_anndata(dir.path()).await else {
        return;
    };
    kernel
        .run(&format!(
            r#"import os; os.chdir({:?})
{PY_PICKS}
adata.write_h5ad("pbmc.h5ad")
disk = ad.read_h5ad("pbmc.h5ad", backed="r")
view = adata[::2]
samples = {{"pbmc 1": adata.copy()}}
"#,
            work.path()
        ))
        .await;
    for (path, object, cells, by) in [
        ("adata", "adata", 120, By::Name),
        ("view", "view", 60, By::Name),
        ("disk", "disk", 120, By::Name),
        ("samples/pbmc 1", "samples['pbmc 1']", 120, By::Name),
        ("both", "both", 120, By::Number(Why::Shared)),
    ] {
        let mut seen = kernel.see(path, "X_umap").await;
        assert_eq!(seen.object.code, object);
        assert_eq!(seen.object.on_disk, path == "disk");
        for picked in few_and_many(cells) {
            let numbers = python_list(&picked);
            for what in [What::List, What::Column, What::Object] {
                let sent = kernel.sent(&seen, &picked, &Send::of(what)).await;
                assert_eq!(sent.by, by);
                kernel
                    .run(&match (what, by) {
                        (What::List, By::Name) => format!(
                            "assert picked_cells == [{object}.obs_names[i] for i in {numbers}]\n\
                             del picked_cells"
                        ),
                        (What::List, By::Number(_)) => {
                            format!("assert picked_cells == {numbers}\ndel picked_cells")
                        }
                        (What::Column, _) => format!(
                            "yes = {object}.obs['picked_cells']\n\
                             assert np.flatnonzero(yes == 'yes').tolist() == {numbers}\n\
                             assert set(yes) == {{'yes', 'no'}} and yes.dtype == 'category'\n\
                             del {object}.obs['picked_cells'], yes"
                        ),
                        (What::Object, _) => format!(
                            "assert picked_cells.obs['number'].tolist() == \
                             {object}.obs['number'].iloc[{numbers}].tolist()\n\
                             assert not picked_cells.is_view and not picked_cells.isbacked\n\
                             assert np.array_equal(picked_cells.X.toarray(), \
                             logged[picked_cells.obs['number']])\n\
                             del picked_cells"
                        ),
                    })
                    .await;
                let _ = std::fs::remove_file(work.path().join("picked_cells.txt"));
            }
        }
        if path == "adata" {
            // A run that leaves the cells alone leaves the map's reads good.
            let again = kernel.see(path, "X_umap").await;
            assert_eq!(
                (again.hash, again.positions),
                (seen.hash.clone(), seen.positions.clone())
            );
            // Code kept in a notebook finds them in another order too.
            let picked = &few_and_many(cells)[0];
            seen.object.code = "adata".into();
            let sent = kernel.sent(&seen, picked, &Send::of(What::Object)).await;
            kernel
                .run(&format!(
                    "adata = adata[::-1].copy()\n{}\n\
                     assert sorted(picked_cells.obs['number']) == {}\n\
                     adata = adata[::-1].copy()\ndel picked_cells",
                    sent.code,
                    python_list(picked)
                ))
                .await;
        }
    }
    // Numbers kept in a notebook refuse other cells.
    let seen = kernel.see("both", "X_umap").await;
    for picked in few_and_many(120) {
        let sent = kernel.sent(&seen, &picked, &Send::of(What::List)).await;
        let code = sent.code.lines().map(|l| format!("    {l}\n"));
        kernel
            .run(&format!(
                "both = both[::-1].copy()\ntry:\n{}except AssertionError as error:\n    \
                 assert 'have changed' in str(error)\nelse:\n    raise ValueError('took other cells')\n\
                 both = both[::-1].copy()\ndel picked_cells",
                code.collect::<String>()
            ))
            .await;
        let _ = std::fs::remove_file(work.path().join("picked_cells.txt"));
    }
    assert_no_map_files(dir.path());
}

/// The column is what scanpy's own test compares cells by.
#[tokio::test]
async fn a_picked_column_is_ready_for_scanpys_marker_test() {
    let dir = common::tempdir().unwrap();
    let work = common::tempdir().unwrap();
    let Some(mut kernel) = start_anndata(dir.path()).await else {
        return;
    };
    kernel
        .run("import importlib.util; cellmap_available = importlib.util.find_spec('scanpy') is not None")
        .await;
    if !kernel.has_package("scanpy").await {
        return;
    }
    kernel
        .run(&format!(
            "import os; os.chdir({:?})\nimport scanpy as sc\n{PY_PICKS}",
            work.path()
        ))
        .await;
    let seen = kernel.see("adata", "X_umap").await;
    let picked = &few_and_many(120)[0];
    kernel.sent(&seen, picked, &Send::of(What::Column)).await;
    kernel
        .run(&format!(
            r#"sc.tl.rank_genes_groups(adata, "picked_cells", groups=["yes"], reference="no")
found = sc.get.rank_genes_groups_df(adata, "yes").set_index("names")["scores"]
from scipy.stats import ttest_ind
yes = np.isin(np.arange(120), {})
own = ttest_ind(logged[yes], logged[~yes], equal_var=False).statistic
assert np.allclose(found[genes], own, atol=1e-4), (found, own)"#,
            python_list(picked)
        ))
        .await;
}

#[tokio::test]
async fn python_picks_are_refused_when_they_would_be_other_cells() {
    let dir = common::tempdir().unwrap();
    let work = common::tempdir().unwrap();
    let Some(mut kernel) = start_anndata(dir.path()).await else {
        return;
    };
    kernel
        .run(&format!(
            "import os; os.chdir({:?})\n{PY_PICKS}\nkept = adata.copy()",
            work.path()
        ))
        .await;
    let seen = kernel.see("adata", "X_umap").await;
    let [few, many] = few_and_many(120);
    let before = kernel.variables().await;
    // The same names in another order, cells that moved, others gone, new
    // names at the same places.
    for change in [
        "adata = adata[::-1].copy()",
        "adata.obsm['X_umap'] = adata.obsm['X_umap'] + 1",
        "adata = adata[:100].copy()",
        "adata.obs_names = [f'X{n}' for n in adata.obs_names]",
        "del adata.obsm['X_umap']",
    ] {
        kernel.run(change).await;
        for picked in [&few, &many] {
            for what in [What::List, What::Column, What::Object] {
                let refused = kernel.send(&seen, picked, &Send::of(what)).await;
                assert_eq!(refused.err().as_deref(), Some(CELLMAP_CHANGED), "{change}");
            }
        }
        kernel.run("adata = kept.copy()").await;
    }
    kernel.run("held = adata; del adata").await;
    let refused = kernel.send(&seen, &few, &Send::of(What::List)).await;
    assert!(refused.err().unwrap().contains("no variable named adata"));
    kernel.run("adata = held; del held").await;
    // Names in use: the session's, the object's, Python's own.
    kernel.run("picked_cells = 'mine'").await;
    let used = Err(CELLMAP_NAME_USED.to_string());
    let ask = |what, name, replace| Send {
        name,
        replace,
        ..Send::of(what)
    };
    for (what, name, replace) in [
        (What::List, "picked_cells", false),
        (What::Object, "picked_cells", false),
        (What::Column, "mine", false),
        (What::List, "adata", true),
        (What::Object, "list", true),
    ] {
        let refused = kernel.send(&seen, &many, &ask(what, name, replace)).await;
        assert_eq!(refused.map(|s| s.code), used, "{name}");
    }
    kernel
        .run("assert picked_cells == 'mine' and set(adata.obs['mine']) == {'kept'}")
        .await;
    // A file of that name is never written over.
    std::fs::write(work.path().join("picked_cells.txt"), "mine\n").unwrap();
    let others = ask(What::List, "others", false);
    let refused = kernel.send(&seen, &many, &others).await;
    assert!(refused.err().unwrap().contains("picked_cells.txt"));
    std::fs::remove_file(work.path().join("picked_cells.txt")).unwrap();
    // Asked to, it takes the old one's place.
    kernel
        .sent(&seen, &few, &ask(What::List, "picked_cells", true))
        .await;
    kernel
        .run(&format!(
            "assert picked_cells == [adata.obs_names[i] for i in {}]\ndel picked_cells",
            python_list(&few)
        ))
        .await;
    // The code would look for its file in another folder by now.
    kernel.run("here = os.getcwd(); os.chdir('/')").await;
    let refused = kernel.send(&seen, &many, &Send::of(What::List)).await;
    assert!(
        refused
            .err()
            .unwrap()
            .contains("the session now works in /")
    );
    kernel.run("os.chdir(here); del here").await;
    // While code runs, nothing is sent, now or later.
    let run = kernel.execute("import time; time.sleep(3)").await;
    let refused = kernel.send(&seen, &many, &Send::of(What::List)).await;
    assert_eq!(refused.err().as_deref(), Some(CELLMAP_BUSY));
    kernel.event(&run, EVENT_RUN_FINISHED).await;
    assert_eq!(kernel.variables().await, before);
    assert!(!work.path().join("picked_cells.txt").exists());
    assert_no_map_files(dir.path());
}

const R_PICKS: &str = r#"
set.seed(11)
genes <- c("CD3E", "MS4A1", "LYZ", "NKG7")
cells <- sprintf("PBMC-%03d", 1:120)
counts <- matrix(rpois(480, 3), 4, dimnames = list(genes, cells))
pos <- matrix(rnorm(240), 120, dimnames = list(cells, c("UMAP_1", "UMAP_2")))
"#;

/// Checks what each choice made of `picked` in `object`, by the cells'
/// numbers.
async fn check_in_r(kernel: &mut Kernel, seen: &Seen, object: &str, by: By, work: &Path) {
    for picked in few_and_many(120) {
        let numbers = r_numbers(&picked);
        for what in [What::List, What::Column, What::Object] {
            let sent = kernel.sent(seen, &picked, &Send::of(what)).await;
            assert_eq!(sent.by, by);
            kernel
                .run(&match (what, by) {
                    (What::List, By::Name) => format!(
                        "stopifnot(identical(picked_cells, colnames({object})[{numbers}]))\n\
                         rm(picked_cells)"
                    ),
                    (What::List, By::Number(_)) => format!(
                        "stopifnot(identical(as.numeric(picked_cells), {numbers}))\nrm(picked_cells)"
                    ),
                    (What::Column, _) => format!(
                        "stopifnot(identical(as.numeric(which({object}$picked_cells == 'yes')), {numbers}),\n\
                         sum({object}$picked_cells == 'no') == {})\n{object}$picked_cells <- NULL",
                        120 - picked.len()
                    ),
                    (What::Object, _) => format!(
                        "stopifnot(identical(as.numeric(picked_cells$number), {numbers}),\n\
                         identical(class(picked_cells), class({object})),\n\
                         nrow(picked_cells) == nrow({object}))\nrm(picked_cells)"
                    ),
                })
                .await;
            let _ = std::fs::remove_file(work.join("picked_cells.txt"));
        }
    }
}

#[tokio::test]
async fn picked_cells_reach_seurat_as_the_same_cells() {
    let dir = common::tempdir().unwrap();
    let work = common::tempdir().unwrap();
    let Some(mut kernel) = Kernel::start(dir.path(), &["ark", "ir", "irkernel"]).await else {
        return;
    };
    if !kernel.has_r("Seurat").await {
        return;
    }
    kernel
        .run(&format!(
            r#"setwd({:?})
suppressPackageStartupMessages(library(Seurat))
{R_PICKS}
seu <- CreateSeuratObject(as(counts, "CsparseMatrix"))
seu <- NormalizeData(seu, verbose = FALSE)
seu$number <- as.numeric(1:120)
seu[["umap"]] <- CreateDimReducObject(embeddings = pos, key = "UMAP_", assay = "RNA")
samples <- list(`pbmc 1` = seu)
"#,
            work.path()
        ))
        .await;
    for (path, object) in [("seu", "seu"), ("samples/pbmc 1", "samples[[\"pbmc 1\"]]")] {
        let seen = kernel.see(path, "umap").await;
        assert_eq!(seen.object.code, object);
        check_in_r(&mut kernel, &seen, object, By::Name, work.path()).await;
    }
    // The column is what Seurat's own test compares cells by.
    let seen = kernel.see("seu", "umap").await;
    let picked = &few_and_many(120)[0];
    kernel.sent(&seen, picked, &Send::of(What::Column)).await;
    kernel
        .run(&format!(
            r#"found <- FindMarkers(seu, ident.1 = "yes", ident.2 = "no", group.by = "picked_cells",
  logfc.threshold = 0, min.pct = 0, verbose = FALSE)
data <- LayerData(seu, layer = "data")
own <- apply(data, 1, function(v) wilcox.test(v[{0}], v[-{0}], exact = FALSE)$p.value)
stopifnot(all.equal(found[genes, "p_val"], unname(own[genes]), tolerance = 0.05))
seu$picked_cells <- NULL"#,
            r_numbers(picked)
        ))
        .await;
    // A name that Seurat has for something else.
    let used = |name| Send {
        name,
        replace: true,
        ..Send::of(What::Column)
    };
    for name in ["umap", "RNA"] {
        let refused = kernel.send(&seen, picked, &used(name)).await;
        assert_eq!(refused.err().as_deref(), Some(CELLMAP_NAME_USED), "{name}");
    }
    // Another order, other places: refused, and the session stays as it is.
    let before = kernel.variables().await;
    kernel.run("kept <- seu").await;
    for change in [
        "seu <- subset(seu, cells = colnames(seu)[1:100])",
        "seu <- RenameCells(seu, new.names = rev(colnames(seu)))",
        "seu[['umap']] <- CreateDimReducObject(embeddings = pos + 1, key = 'UMAP_', assay = 'RNA')",
    ] {
        kernel.run(change).await;
        for picked in few_and_many(120) {
            let refused = kernel.send(&seen, &picked, &Send::of(What::Column)).await;
            assert_eq!(refused.err().as_deref(), Some(CELLMAP_CHANGED), "{change}");
        }
        kernel.run("seu <- kept").await;
    }
    kernel.run("rm(kept)").await;
    assert_eq!(kernel.variables().await, before);
    assert!(!work.path().join("picked_cells.txt").exists());
    assert_no_map_files(dir.path());
}

#[tokio::test]
async fn picked_cells_reach_a_single_cell_experiment_as_the_same_cells() {
    let dir = common::tempdir().unwrap();
    let work = common::tempdir().unwrap();
    let Some(mut kernel) = Kernel::start(dir.path(), &["ark", "ir", "irkernel"]).await else {
        return;
    };
    if !kernel.has_r("SingleCellExperiment").await {
        return;
    }
    kernel
        .run(&format!(
            r#"setwd({:?})
suppressPackageStartupMessages(library(SingleCellExperiment))
{R_PICKS}
make <- function(names) {{
  colnames(counts) <- names; rownames(pos) <- names
  made <- SingleCellExperiment(assays = list(counts = counts), reducedDims = list(UMAP = pos))
  made$number <- as.numeric(1:120)
  made
}}
sce <- make(cells)
both <- make(rep(cells[1:60], 2))
bare <- make(NULL)
"#,
            work.path()
        ))
        .await;
    for (path, by) in [
        ("sce", By::Name),
        ("both", By::Number(Why::Shared)),
        ("bare", By::Number(Why::Missing)),
    ] {
        let seen = kernel.see(path, "UMAP").await;
        check_in_r(&mut kernel, &seen, path, by, work.path()).await;
    }
    // Numbers kept in a notebook refuse other cells.
    let seen = kernel.see("both", "UMAP").await;
    for picked in few_and_many(120) {
        let sent = kernel.sent(&seen, &picked, &Send::of(What::List)).await;
        kernel
            .run(&format!(
                "both <- both[, 120:1]\nfailed <- tryCatch({{\n{}\nFALSE\n}}, error = function(e) TRUE)\n\
                 stopifnot(failed)\nboth <- both[, 120:1]\nrm(picked_cells, failed)",
                sent.code
            ))
            .await;
        let _ = std::fs::remove_file(work.path().join("picked_cells.txt"));
    }
    kernel.run("sce <- sce[, 120:1]").await;
    let seen_sce = kernel.see("sce", "UMAP").await;
    kernel.run("sce <- sce[, 120:1]").await;
    let refused = kernel
        .send(&seen_sce, &few_and_many(120)[0], &Send::of(What::List))
        .await;
    assert_eq!(refused.err().as_deref(), Some(CELLMAP_CHANGED));
    assert_no_map_files(dir.path());
}
