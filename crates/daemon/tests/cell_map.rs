//! Cell maps over the daemon's wire protocol with real Python and R kernels.
mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sandhill_daemon::{Daemon, StateDir};
use sandhill_proto::client::{Client, ClientError};
use sandhill_proto::{
    CELLMAP_ABSENT, CELLMAP_BUSY, CELLMAP_MAX_CELLS, Call, CellMapChunk, CellMapColumnKind,
    CellMapDescription, CellMapGeneNames, CellMapGenes, CellMapMatrix, CellMapNames, CellMapObject,
    CellMapPlace, CellMapPoints, CellMapSource, CellMapTarget, CellMapTransfer, CellMapValues,
    EVENT_INPUT_REQUEST, EVENT_RUN_FINISHED, Event, MAX_READ_BYTES, RunFinished, RunStarted,
    decode_base64,
};
use serde_json::Value;

struct Kernel {
    daemon: Arc<Daemon>,
    client: Client,
    session: String,
}

impl Kernel {
    async fn start(state: &Path, names: &[&str]) -> Option<Self> {
        let mut found = None;
        for name in names {
            if common::find_kernel(name, None).await.is_ok() {
                found = Some(*name);
                break;
            }
        }
        let Some(name) = found else {
            eprintln!("skipping cell map: no test kernel in {names:?}");
            return None;
        };
        let daemon = Daemon::open(StateDir::new(state)).await.unwrap();
        let client = connect(&daemon);
        let session = client.start_session(name, None).await.unwrap().id;
        client.subscribe(&session, None).await.unwrap();
        Some(Self {
            daemon,
            client,
            session,
        })
    }

    async fn execute(&self, code: &str) -> RunStarted {
        self.client
            .call(Call::Execute {
                session: self.session.clone(),
                code: code.into(),
                cell: None,
                quiet: false,
                by: None,
                quarto_text: None,
            })
            .await
            .unwrap()
    }

    async fn event(&mut self, run: &RunStarted, msg_type: &str) -> Event {
        tokio::time::timeout(Duration::from_secs(60), async {
            loop {
                let event = self.client.next_event().await.expect("daemon disconnected");
                if event.run.as_deref() == Some(&run.run) {
                    if event.msg_type == "error" {
                        panic!("kernel error: {}", event.content);
                    }
                    if event.msg_type == msg_type {
                        return event;
                    }
                }
            }
        })
        .await
        .expect("kernel event timed out")
    }

    async fn run(&mut self, code: &str) {
        let run = self.execute(code).await;
        let event = self.event(&run, EVENT_RUN_FINISHED).await;
        let done: RunFinished = serde_json::from_value(event.content).unwrap();
        assert_eq!(done.status, "ok", "{code}");
    }

    async fn has_package(&self, package: &str) -> bool {
        let present = self
            .client
            .list_variables(&self.session, &[])
            .await
            .unwrap()
            .variables
            .iter()
            .any(|var| var.name == "cellmap_available" && var.summary.eq_ignore_ascii_case("true"));
        if !present {
            eprintln!("skipping cell map: {package} is not installed in the test kernel");
        }
        present
    }

    async fn has_r(&mut self, package: &str) -> bool {
        self.run(&format!(
            "cellmap_available <- requireNamespace('{package}', quietly = TRUE)"
        ))
        .await;
        self.has_package(package).await
    }

    fn describe_call(&self, path: &[String]) -> Call {
        Call::CellmapDescribe {
            session: self.session.clone(),
            path: path.to_vec(),
        }
    }

    fn points_call(&self, path: &[String], embedding: &str, components: [u32; 2]) -> Call {
        Call::CellmapPoints {
            session: self.session.clone(),
            path: path.to_vec(),
            embedding: embedding.into(),
            components,
        }
    }

    fn values_call(&self, path: &[String], name: &str) -> Call {
        Call::CellmapValues {
            session: self.session.clone(),
            path: path.to_vec(),
            source: CellMapSource::Column { name: name.into() },
            place: None,
        }
    }

    fn gene_call(
        &self,
        path: &[String],
        name: &str,
        nth: Option<u32>,
        matrix: &CellMapMatrix,
        place: Option<CellMapPlace>,
    ) -> Call {
        Call::CellmapValues {
            session: self.session.clone(),
            path: path.to_vec(),
            source: CellMapSource::Gene {
                name: name.into(),
                nth,
                matrix: matrix.clone(),
            },
            place,
        }
    }

    /// A gene's value in every cell.
    async fn gene(&self, path: &[String], name: &str, matrix: &CellMapMatrix) -> Vec<f64> {
        self.nth_gene(path, name, None, matrix).await
    }

    async fn nth_gene(
        &self,
        path: &[String],
        name: &str,
        nth: Option<u32>,
        matrix: &CellMapMatrix,
    ) -> Vec<f64> {
        let answer: CellMapValues = self
            .client
            .call(self.gene_call(path, name, nth, matrix, None))
            .await
            .unwrap_or_else(|e| panic!("{name} in {matrix:?}: {e}"));
        assert_eq!(answer.kind, CellMapColumnKind::Number);
        assert_eq!(answer.transfer.size, answer.cells * 8);
        numbers(&download(&self.client, &answer.transfer).await.0)
    }

    /// Why a read of a gene is refused.
    async fn refused(&self, call: Call) -> String {
        match self.client.call::<CellMapValues>(call).await {
            Err(ClientError::Remote(message)) => message,
            other => panic!("expected a refusal, not {other:?}"),
        }
    }

    async fn genes(&self, path: &[String], matrix: &CellMapMatrix) -> CellMapGeneNames {
        let answer: CellMapGenes = self
            .client
            .call(Call::CellmapGenes {
                session: self.session.clone(),
                path: path.to_vec(),
                matrix: matrix.clone(),
            })
            .await
            .unwrap();
        let bytes = download(&self.client, &answer.transfer).await.0;
        let names: CellMapGeneNames = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(names.names.len() as u64, answer.genes);
        names
    }

    async fn describe(&self, path: &[String]) -> CellMapDescription {
        self.client.call(self.describe_call(path)).await.unwrap()
    }

    async fn cell_names(&self, path: &[String]) -> Vec<String> {
        let named: CellMapNames = self.client.call(self.names_call(path)).await.unwrap();
        serde_json::from_slice(&download(&self.client, &named.transfer).await.0).unwrap()
    }

    /// The matrices listed, with their genes counted.
    async fn matrices(&self, path: &[String]) -> Vec<(CellMapMatrix, u64)> {
        let described = self.describe(path).await;
        described
            .matrices
            .into_iter()
            .map(|m| (m.matrix, m.genes))
            .collect()
    }

    fn names_call(&self, path: &[String]) -> Call {
        Call::CellmapNames {
            session: self.session.clone(),
            path: path.to_vec(),
        }
    }

    async fn target(&self, path: &[String], row: &str) -> Option<CellMapTarget> {
        self.client
            .list_variables(&self.session, path)
            .await
            .unwrap()
            .variables
            .into_iter()
            .find(|var| var.name == row)
            .unwrap_or_else(|| panic!("no row {row:?} in {path:?}"))
            .cellmap
    }
}

fn numbers(bytes: &[u8]) -> Vec<f64> {
    bytes
        .as_chunks::<8>()
        .0
        .iter()
        .copied()
        .map(f64::from_le_bytes)
        .collect()
}

/// Whether two colourings give every cell the same value, cells without
/// one included.
fn same(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| a == b || (a.is_nan() && b.is_nan()))
}

fn seurat_layer(assay: &str, layer: &str) -> CellMapMatrix {
    CellMapMatrix::SeuratLayer {
        assay: assay.into(),
        layer: layer.into(),
    }
}

fn assay(name: &str) -> CellMapMatrix {
    CellMapMatrix::Assay { name: name.into() }
}

fn connect(daemon: &Arc<Daemon>) -> Client {
    // The same byte-stream entry point is used by Unix sockets and SSH.
    let (client, server) = tokio::io::duplex(64 * 1024);
    let (reader, writer) = tokio::io::split(server);
    tokio::spawn(daemon.clone().serve_connection(reader, writer));
    let (reader, writer) = tokio::io::split(client);
    Client::new(reader, writer)
}

fn still_readable(transfer: &CellMapTransfer) -> Call {
    Call::CellmapRead {
        transfer: transfer.id.clone(),
        offset: 0,
    }
}

async fn download(client: &Client, transfer: &CellMapTransfer) -> (Vec<u8>, usize) {
    let mut bytes = Vec::new();
    let mut chunks = 0;
    while (bytes.len() as u64) < transfer.size {
        let offset = bytes.len() as u64;
        let chunk: CellMapChunk = client
            .call(Call::CellmapRead {
                transfer: transfer.id.clone(),
                offset,
            })
            .await
            .unwrap();
        assert_eq!(chunk.offset, offset);
        let piece = decode_base64(&chunk.data).unwrap();
        assert_eq!(
            piece.len() as u64,
            (transfer.size - offset).min(MAX_READ_BYTES)
        );
        bytes.extend(piece);
        chunks += 1;
    }
    assert!(
        client
            .call::<CellMapChunk>(still_readable(transfer))
            .await
            .is_err()
    );
    (bytes, chunks)
}

fn assert_no_map_files(state: &Path) {
    assert!(
        std::fs::read_dir(state).unwrap().all(|entry| !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("cellmap-")),
        "map scratch files remain"
    );
}

async fn assert_map(
    kernel: &Kernel,
    state: &Path,
    path: &[String],
    embedding: &str,
    kind: CellMapObject,
    colors: Option<&[&str]>,
) -> CellMapDescription {
    assert_eq!(
        kernel.target(&[], &path[0]).await,
        Some(CellMapTarget {
            path: path.to_vec(),
            embedding: None
        })
    );
    let group = match kind {
        CellMapObject::AnnData => "obsm",
        CellMapObject::Seurat => "reductions",
        CellMapObject::SingleCellExperiment => "reducedDims",
    };
    assert_eq!(
        kernel
            .target(&[path[0].clone(), group.into()], embedding)
            .await,
        Some(CellMapTarget {
            path: path.to_vec(),
            embedding: Some(embedding.into())
        })
    );

    let client = &kernel.client;
    let desc: CellMapDescription = client.call(kernel.describe_call(path)).await.unwrap();
    assert_eq!(desc.kind, kind);
    assert_eq!(desc.cells, 4);
    assert!(desc.has_genes && !desc.too_large);
    let selected = desc
        .embeddings
        .iter()
        .find(|item| item.name == embedding)
        .unwrap();
    assert_eq!(selected.components, 3);
    assert_eq!(selected.fingerprint.cells, 4);
    assert_eq!(selected.fingerprint.shape, [4, 3]);
    assert_eq!(selected.fingerprint.sample_hash.len(), 64);
    let category = desc.columns.iter().find(|c| c.name == "cluster").unwrap();
    assert_eq!(category.kind, CellMapColumnKind::Category);
    assert_eq!(category.values, 3);
    assert_eq!(
        category.colors,
        colors.map(|c| c.iter().map(|s| (*s).into()).collect())
    );
    let number = desc.columns.iter().find(|c| c.name == "score").unwrap();
    assert_eq!(number.kind, CellMapColumnKind::Number);
    assert_eq!(number.values, 2);

    let points: CellMapPoints = client
        .call(kernel.points_call(path, embedding, [2, 3]))
        .await
        .unwrap();
    assert_eq!(
        (points.cells, points.missing, points.transfer.size),
        (4, 1, 32)
    );
    assert_no_map_files(state);
    let other = connect(&kernel.daemon);
    assert!(
        other
            .call::<CellMapChunk>(still_readable(&points.transfer))
            .await
            .is_err()
    );
    let bytes = download(client, &points.transfer).await.0;
    let position_bytes = |values: &[f32]| {
        values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect::<Vec<_>>()
    };
    assert_eq!(&bytes[..8], &position_bytes(&[2.0, 3.0]));
    assert!(
        bytes[8..16]
            .as_chunks::<4>()
            .0
            .iter()
            .all(|b| f32::from_le_bytes(*b).is_nan())
    );
    assert_eq!(&bytes[16..], &position_bytes(&[8.0, 9.0, 11.0, 12.0]));
    assert_no_map_files(state);

    let values: CellMapValues = client
        .call(kernel.values_call(path, "cluster"))
        .await
        .unwrap();
    assert_eq!(
        (values.cells, values.kind),
        (4, CellMapColumnKind::Category)
    );
    let bytes = download(client, &values.transfer).await.0;
    let codes = bytes[..16]
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(i32::from_le_bytes)
        .collect::<Vec<_>>();
    assert_eq!(codes, [1, 0, -1, 1]);
    let labels: Vec<String> = serde_json::from_slice(&bytes[16..]).unwrap();
    assert_eq!(labels, ["B cell", "T cell", "Unused \"B cell\"\n\\label"]);
    let values: CellMapValues = client
        .call(kernel.values_call(path, "score"))
        .await
        .unwrap();
    assert_eq!((values.cells, values.kind), (4, CellMapColumnKind::Number));
    let bytes = download(client, &values.transfer).await.0;
    let values = bytes
        .as_chunks::<8>()
        .0
        .iter()
        .copied()
        .map(f64::from_le_bytes)
        .collect::<Vec<_>>();
    assert_eq!([values[0], values[2]], [0.0, 2.5]);
    assert!(values[1].is_nan() && values[3].is_nan());

    let named: CellMapNames = client.call(kernel.names_call(path)).await.unwrap();
    assert_eq!(named.cells, 4);
    let names: Vec<Option<String>> =
        serde_json::from_slice(&download(client, &named.transfer).await.0).unwrap();
    assert_eq!(
        names,
        ["PBMC-A", "PBMC-B", "PBMC-C", "PBMC-D"].map(|name| Some(name.into()))
    );
    desc
}

async fn start_anndata(state: &Path) -> Option<Kernel> {
    let mut kernel = Kernel::start(state, &["python3"]).await?;
    kernel.run(
        "try:\n    import anndata as ad, numpy as np, pandas as pd\n    from scipy import sparse\n    cellmap_available = True\nexcept ImportError:\n    cellmap_available = False",
    ).await;
    kernel.has_package("anndata").await.then_some(kernel)
}

#[tokio::test]
async fn anndata_cell_map_reads_positions_columns_and_names() {
    let dir = common::tempdir().unwrap();
    let Some(mut kernel) = start_anndata(dir.path()).await else {
        return;
    };
    kernel.run(r##"
adata = ad.AnnData(
    sparse.csr_matrix([[1, 0], [0, 2], [3, 0], [4, 1]]),
    obs=pd.DataFrame(index=["PBMC-A", "PBMC-B", "PBMC-C", "PBMC-D"]),
    var=pd.DataFrame(index=["CD3E", "MS4A1"]),
)
adata.obsm["X_umap"] = sparse.csr_matrix([[1., 2., 3.], [4., np.inf, 6.], [7., 8., 9.], [10., 11., 12.]])
adata.obsm["one_component"] = np.zeros((4, 1))
adata.obs["score"] = pd.array([0., pd.NA, 2.5, np.inf], dtype="Float64")
adata.obs["cluster"] = pd.Categorical(["T cell", "B cell", None, "T cell"], categories=["B cell", "T cell", 'Unused "B cell"\n\\label'])
adata.uns["cluster_colors"] = ["#445566", "#112233", "#778899"]
unrelated = {"obsm": {"X_umap": np.ones((4, 2))}}

class _LargeAnnData(ad.AnnData):
    @property
    def n_obs(self):
        return 10_000_001

# Exercise the limit without allocating ten million rows.
large = ad.AnnData(shape=(0, 1))
large.__class__ = _LargeAnnData
"##).await;
    let path = vec!["adata".into()];
    let desc = assert_map(
        &kernel,
        dir.path(),
        &path,
        "X_umap",
        CellMapObject::AnnData,
        Some(&["#445566", "#112233", "#778899"]),
    )
    .await;
    assert!(
        kernel
            .target(&["adata".into(), "obsm".into()], "one_component")
            .await
            .is_none()
    );
    assert!(
        kernel
            .target(&["unrelated".into(), "obsm".into()], "X_umap")
            .await
            .is_none()
    );
    assert_eq!(desc.embeddings.len(), 1);
    let large = ["large".into()];
    let oversized: CellMapDescription = kernel
        .client
        .call(kernel.describe_call(&large))
        .await
        .unwrap();
    assert_eq!(oversized.cells, CELLMAP_MAX_CELLS + 1);
    assert!(oversized.too_large && oversized.embeddings.is_empty() && oversized.columns.is_empty());
    assert!(
        kernel
            .client
            .call::<CellMapNames>(kernel.names_call(&large))
            .await
            .unwrap_err()
            .to_string()
            .contains("too large to map")
    );
    assert!(
        kernel
            .client
            .call::<CellMapPoints>(kernel.points_call(&path, "X_umap", [0, 1]))
            .await
            .is_err()
    );
    assert!(
        kernel
            .client
            .call::<CellMapPoints>(kernel.points_call(&path, "X_umap", [1, 4]))
            .await
            .is_err()
    );

    let pending: CellMapNames = kernel.client.call(kernel.names_call(&path)).await.unwrap();
    kernel
        .client
        .call::<Value>(Call::CellmapRelease {
            transfer: pending.transfer.id.clone(),
        })
        .await
        .unwrap();
    assert!(
        kernel
            .client
            .call::<CellMapChunk>(still_readable(&pending.transfer))
            .await
            .is_err()
    );

    let run = kernel.execute("input('continue?')").await;
    kernel.event(&run, EVENT_INPUT_REQUEST).await;
    for call in [
        kernel.describe_call(&path),
        kernel.points_call(&path, "X_umap", [1, 2]),
        kernel.values_call(&path, "score"),
        kernel.names_call(&path),
    ] {
        assert!(matches!(
            kernel.client.call::<Value>(call).await,
            Err(ClientError::Remote(ref message)) if message == CELLMAP_BUSY
        ));
    }
    assert_no_map_files(dir.path());
    kernel
        .client
        .input(&kernel.session, "continue")
        .await
        .unwrap();
    kernel.event(&run, EVENT_RUN_FINISHED).await;
    kernel.run("adata.obsm['X_umap'][0, 0] = 99.0").await;
    let changed: CellMapDescription = kernel
        .client
        .call(kernel.describe_call(&path))
        .await
        .unwrap();
    assert_ne!(
        desc.embeddings[0].fingerprint,
        changed.embeddings[0].fingerprint
    );
    assert_no_map_files(dir.path());
}

const R_DATA: &str = r#"
counts <- matrix(c(1L, 0L, 0L, 2L, 3L, 0L, 4L, 1L), 2L,
  dimnames = list(c("CD3E", "MS4A1"), c("PBMC-A", "PBMC-B", "PBMC-C", "PBMC-D")))
pos <- matrix(c(1,2,3, 4,Inf,6, 7,8,9, 10,11,12), 4L, byrow=TRUE,
  dimnames = list(colnames(counts), paste0("UMAP_", 1:3)))
cluster <- factor(c("T cell", "B cell", NA, "T cell"), levels = c("B cell", "T cell", 'Unused "B cell"\n\\label'))
score <- c(0, NA_real_, 2.5, Inf)
"#;

#[tokio::test]
async fn seurat_cell_map_reads_positions_columns_and_names() {
    let dir = common::tempdir().unwrap();
    let Some(mut kernel) = Kernel::start(dir.path(), &["ark", "ir", "irkernel"]).await else {
        return;
    };
    if !kernel.has_r("SeuratObject").await {
        return;
    }
    kernel
        .run(&format!(
            r#"{R_DATA}
seu <- SeuratObject::CreateSeuratObject(counts)
seu[["cluster"]] <- cluster
seu[["score"]] <- score
seu[["umap"]] <- SeuratObject::CreateDimReducObject(embeddings = pos, key = "UMAP_", assay = "RNA")
"#
        ))
        .await;
    assert_map(
        &kernel,
        dir.path(),
        &["seu".into()],
        "umap",
        CellMapObject::Seurat,
        None,
    )
    .await;
}

#[tokio::test]
async fn single_cell_experiment_map_reads_positions_columns_and_names() {
    let dir = common::tempdir().unwrap();
    let Some(mut kernel) = Kernel::start(dir.path(), &["ark", "ir", "irkernel"]).await else {
        return;
    };
    if !kernel.has_r("SingleCellExperiment").await {
        return;
    }
    kernel
        .run(&format!(
            r#"{R_DATA}
sce <- SingleCellExperiment::SingleCellExperiment(
  assays = list(counts = counts), colData = S4Vectors::DataFrame(cluster = cluster, score = score))
SingleCellExperiment::reducedDim(sce, "UMAP") <- pos
"#
        ))
        .await;
    assert_map(
        &kernel,
        dir.path(),
        &["sce".into()],
        "UMAP",
        CellMapObject::SingleCellExperiment,
        None,
    )
    .await;
}

/// What `.expect(name, values)` in the session wrote: the values an
/// object's own tool gives, in the object's order of cells.
fn expected(dir: &Path, name: &str) -> Vec<f64> {
    numbers(&std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}")))
}

/// `.expect(name, values)`: keeps one value a cell, named by barcode, for
/// [`expected`], in the order of `cells`; a cell not among them has none.
const R_EXPECT: &str = r#"
.expect <- function(name, values, cells) {
  v <- as.double(values[match(cells, names(values))])
  v[is.na(v)] <- NaN
  writeBin(v, file.path(.expected, name), size = 8L, endian = "little")
}
"#;

/// Human blood cells made up for these tests: 40 cells, with a gene in
/// most cells, one in a few, one in none, one like a metadata column and
/// one that only some matrices have.
const R_CELLS: &str = r#"
set.seed(7)
cells <- paste0("PBMC-", sprintf("%02d", 1:40))
genes <- c("CD3E", "MS4A1", "PPBP", "OR4F5", "score", "LYZ", "HLA-DRA")
counts <- matrix(rpois(length(genes) * 40, 2), length(genes), dimnames = list(genes, cells))
counts["PPBP", ] <- 0; counts["PPBP", 17] <- 9
counts["OR4F5", ] <- 0
counts <- as(as(counts, "CsparseMatrix"), "dMatrix")
pos <- matrix(rnorm(80), 40, dimnames = list(cells, c("UMAP_1", "UMAP_2")))
seed <- .Random.seed
"#;

#[tokio::test]
async fn a_seurat_gene_has_the_values_seurats_own_plot_shows() {
    let dir = common::tempdir().unwrap();
    let Some(mut kernel) = Kernel::start(dir.path(), &["ark", "ir", "irkernel"]).await else {
        return;
    };
    if !kernel.has_r("SeuratObject").await || !kernel.has_r("Seurat").await {
        return;
    }
    kernel
        .run(&format!(
            r#"suppressPackageStartupMessages(library(SeuratObject)); .expected <- {:?}
{R_EXPECT}{R_CELLS}
seu <- CreateSeuratObject(counts)
seu <- Seurat::NormalizeData(seu, verbose = FALSE)
seu <- Seurat::ScaleData(seu, features = c("CD3E", "LYZ"), verbose = FALSE)
seu$score <- seq_len(40) / 10
# Another assay with a gene of the same name, on fewer cells and in
# another order; and one of Seurat's older kind.
adt <- counts[c("CD3E", "LYZ"), rev(cells)[1:25]] * 100
seu[["ADT"]] <- CreateAssay5Object(counts = adt, data = adt / 2)
old <- CreateAssayObject(counts = counts[1:3, ])
seu[["OLD"]] <- SetAssayData(old, layer = "data", new.data = as(log2(counts[1:3, ] + 1), "CsparseMatrix"))
seu[["umap"]] <- CreateDimReducObject(embeddings = pos[rev(cells), ], key = "UMAP_", assay = "RNA")
# The same cells split into two samples, as merging two of them leaves it.
split <- seu; DefaultAssay(split) <- "RNA"
split[["RNA"]] <- split(split[["RNA"]], f = rep(c("ctrl", "stim"), 20))
only <- CreateSeuratObject(counts)
only[["umap"]] <- seu[["umap"]]
for (g in genes) {{
  p <- Seurat::FeaturePlot(seu, paste0("rna_", g))[[1]]$data
  .expect(paste0("plot-", g), setNames(p[[4]], rownames(p)), cells)
  p <- Seurat::FeaturePlot(split, paste0("rna_", g))[[1]]$data
  .expect(paste0("split-", g), setNames(p[[4]], rownames(p)), cells)
}}
fetch <- function(assay, layer, g) {{
  d <- FetchData(seu[[assay]], g, layer = layer)
  .expect(paste(assay, layer, g, sep = "-"), setNames(d[[1]], rownames(d)), cells)
}}
for (g in genes) fetch("RNA", "counts", g)
for (g in c("CD3E", "LYZ")) for (l in c("counts", "data")) fetch("ADT", l, g)
for (g in c("CD3E", "LYZ")) fetch("RNA", "scale.data", g)
for (g in genes[1:3]) fetch("OLD", "data", g)
before <- list(seu, split, only, ls()); seed <- .Random.seed
"#,
            dir.path().to_str().unwrap()
        ))
        .await;
    let (seu, split) = (vec!["seu".to_string()], vec!["split".to_string()]);
    // The default assay's data first, as FeaturePlot reads it, then the rest.
    assert_eq!(
        kernel.matrices(&seu).await,
        [
            (seurat_layer("RNA", "data"), 7),
            (seurat_layer("RNA", "scale.data"), 2),
            (seurat_layer("RNA", "counts"), 7),
            (seurat_layer("ADT", "data"), 2),
            (seurat_layer("ADT", "counts"), 2),
            (seurat_layer("OLD", "data"), 3),
            (seurat_layer("OLD", "counts"), 3),
        ]
    );
    // Split layers show as one.
    assert_eq!(
        kernel.matrices(&split).await[..3],
        [
            (seurat_layer("RNA", "data"), 7),
            (seurat_layer("RNA", "scale.data"), 2),
            (seurat_layer("RNA", "counts"), 7),
        ]
    );
    // An object that was never normalised says that it shows counts.
    assert_eq!(
        kernel.matrices(&["only".into()]).await,
        [(seurat_layer("RNA", "counts"), 7)]
    );
    let data = seurat_layer("RNA", "data");
    let genes = ["CD3E", "MS4A1", "PPBP", "OR4F5", "score", "LYZ", "HLA-DRA"];
    let listed = kernel.genes(&seu, &data).await;
    assert_eq!(listed.names, genes.map(|g| Some(g.to_string())));
    assert_eq!(listed.symbols, None);
    for gene in genes {
        for (path, plot) in [(&seu, "plot"), (&split, "split")] {
            let values = kernel.gene(path, gene, &data).await;
            let own = expected(dir.path(), &format!("{plot}-{gene}"));
            assert!(same(&values, &own), "{plot} {gene}: {values:?} not {own:?}");
        }
        let counts = kernel
            .gene(&seu, gene, &seurat_layer("RNA", "counts"))
            .await;
        assert!(
            same(
                &counts,
                &expected(dir.path(), &format!("RNA-counts-{gene}"))
            ),
            "{gene}"
        );
        assert_eq!(counts.iter().all(|v| *v == 0.0), gene == "OR4F5");
    }
    for (assay, layer, genes) in [
        ("ADT", "counts", &["CD3E", "LYZ"][..]),
        ("ADT", "data", &["CD3E", "LYZ"]),
        ("RNA", "scale.data", &["CD3E", "LYZ"]),
        ("OLD", "data", &["CD3E", "MS4A1", "PPBP"]),
    ] {
        for gene in genes {
            let values = kernel.gene(&seu, gene, &seurat_layer(assay, layer)).await;
            let own = expected(dir.path(), &format!("{assay}-{layer}-{gene}"));
            assert!(same(&values, &own), "{assay} {layer} {gene}");
            let missing = values.iter().filter(|v| v.is_nan()).count();
            assert_eq!(missing, if assay == "ADT" { 15 } else { 0 }, "{assay}");
        }
    }
    // A gene, a layer or an assay that isn't there is said to be missing,
    // never read from somewhere else.
    for (gene, matrix) in [
        ("GAPDH", data.clone()),
        ("cd3e", data.clone()),
        ("MS4A1", seurat_layer("RNA", "scale.data")),
        ("CD3E", seurat_layer("RNA", "tpm")),
        ("CD3E", seurat_layer("SCT", "data")),
        ("CD3E", assay("logcounts")),
    ] {
        let said = kernel
            .refused(kernel.gene_call(&seu, gene, None, &matrix, None))
            .await;
        assert_eq!(said, CELLMAP_ABSENT, "{gene} in {matrix:?}");
    }
    // Reading leaves the session as it was: its objects and its random numbers.
    kernel
        .run("stopifnot(identical(before, list(seu, split, only, setdiff(ls(), 'before'))), identical(seed, .Random.seed))")
        .await;
    assert_no_map_files(dir.path());
}

#[tokio::test]
async fn a_seurat_gene_follows_the_cells_when_they_change_places() {
    let dir = common::tempdir().unwrap();
    let Some(mut kernel) = Kernel::start(dir.path(), &["ark", "ir", "irkernel"]).await else {
        return;
    };
    if !kernel.has_r("SeuratObject").await {
        return;
    }
    kernel
        .run(&format!(
            r#"suppressPackageStartupMessages(library(SeuratObject)); .expected <- {:?}
{R_EXPECT}{R_CELLS}
make <- function(order) {{
  seu <- CreateSeuratObject(counts[, order])
  LayerData(seu, "data") <- log1p(counts[, order])
  seu[["umap"]] <- CreateDimReducObject(embeddings = pos, key = "UMAP_", assay = "RNA")
  seu$cluster <- rep(c("T cell", "B cell"), 20)
  seu
}}
seu <- make(1:40)
"#,
            dir.path().to_str().unwrap()
        ))
        .await;
    let path = vec!["seu".to_string()];
    let (data, umap) = (
        seurat_layer("RNA", "data"),
        CellMapPlace {
            embedding: "umap".into(),
            components: [1, 2],
        },
    );
    let read = async |kernel: &Kernel| {
        let points: CellMapPoints = kernel
            .client
            .call(kernel.points_call(&path, "umap", [1, 2]))
            .await
            .unwrap();
        let gene: CellMapValues = kernel
            .client
            .call(kernel.gene_call(&path, "LYZ", None, &data, Some(umap.clone())))
            .await
            .unwrap();
        let column: CellMapValues = kernel
            .client
            .call(Call::CellmapValues {
                session: kernel.session.clone(),
                path: path.clone(),
                source: CellMapSource::Column {
                    name: "cluster".into(),
                },
                place: Some(umap.clone()),
            })
            .await
            .unwrap();
        assert_eq!(column.positions, gene.positions);
        (points, gene)
    };
    let (points, gene) = read(&kernel).await;
    assert_eq!(points.hash.len(), 64);
    assert_eq!(gene.positions.as_deref(), Some(points.hash.as_str()));
    // Read again, nothing changed: the same hashes, so nothing to send.
    let (again, same_gene) = read(&kernel).await;
    assert_eq!((&again.hash, &same_gene.hash), (&points.hash, &gene.hash));
    let first = numbers(&download(&kernel.client, &gene.transfer).await.0);
    let names = kernel.cell_names(&path).await;

    // Two cells change places: a map's values and positions both follow, and
    // the values say that the positions read before are no longer the ones.
    kernel
        .run("seu <- make(c(2, 1, 3:40)); .expect('swapped', setNames(FetchData(seu, 'LYZ')[[1]], colnames(seu)), colnames(seu))")
        .await;
    let (moved, gene) = read(&kernel).await;
    assert_ne!(moved.hash, points.hash);
    assert_eq!(gene.positions.as_deref(), Some(moved.hash.as_str()));
    let second = numbers(&download(&kernel.client, &gene.transfer).await.0);
    assert!(same(&second, &expected(dir.path(), "swapped")));
    let renamed = kernel.cell_names(&path).await;
    for (cell, name) in renamed.iter().enumerate() {
        let before = names.iter().position(|n| n == name).unwrap();
        assert_eq!(second[cell], first[before], "{name}");
    }
    // The values change and the cells stay: only the values' hash does.
    kernel
        .run("LayerData(seu, 'data') <- LayerData(seu, 'data') * 2")
        .await;
    let (still, doubled) = read(&kernel).await;
    assert_eq!(still.hash, moved.hash);
    assert_ne!(doubled.hash, gene.hash);
    // The embedding goes: the values come, without positions to compare.
    kernel.run("seu[['umap']] <- NULL").await;
    let alone: CellMapValues = kernel
        .client
        .call(kernel.gene_call(&path, "LYZ", None, &data, Some(umap.clone())))
        .await
        .unwrap();
    assert_eq!(alone.positions, None);
    // And a gene that goes is said to be missing.
    kernel
        .run("seu <- seu[setdiff(rownames(seu), 'LYZ'), ]")
        .await;
    assert_eq!(
        kernel
            .refused(kernel.gene_call(&path, "LYZ", None, &data, Some(umap)))
            .await,
        CELLMAP_ABSENT
    );
    assert_no_map_files(dir.path());
}

#[tokio::test]
async fn a_single_cell_experiment_gene_has_the_values_scater_shows() {
    let dir = common::tempdir().unwrap();
    let Some(mut kernel) = Kernel::start(dir.path(), &["ark", "ir", "irkernel"]).await else {
        return;
    };
    if !kernel.has_r("SingleCellExperiment").await || !kernel.has_r("scater").await {
        return;
    }
    kernel
        .run(&format!(
            r#"suppressPackageStartupMessages(library(SingleCellExperiment)); .expected <- {:?}
{R_EXPECT}{R_CELLS}
sce <- SingleCellExperiment(assays = list(counts = counts))
sce <- scuttle::logNormCounts(sce)
assay(sce, "dense") <- as.matrix(counts) / 3
assay(sce, "delayed") <- DelayedArray::DelayedArray(counts) * 2
reducedDim(sce, "UMAP") <- pos
for (g in genes) {{
  p <- scater::plotReducedDim(sce, "UMAP", colour_by = I(logcounts(sce)[g, ]))
  q <- if (g == "score") p else scater::plotReducedDim(sce, "UMAP", colour_by = g)
  at <- colnames(sce)[match(paste(q$data$X, q$data$Y), paste(pos[, 1], pos[, 2]))]
  .expect(paste0("plot-", g), setNames(as.numeric(q$data$colour_by), at), cells)
  for (a in c("counts", "dense", "delayed"))
    .expect(paste(a, g, sep = "-"), setNames(as.numeric(as.matrix(assay(sce, a)[g, , drop = FALSE])), colnames(sce)), cells)
}}
# As DropletUtils reads 10x's files: Ensembl IDs, with the symbols beside
# them, two of which are the same.
ids <- sce
rowData(ids)$ID <- rownames(ids) <- c("ENSG00000198851", "ENSG00000156738", "ENSG00000163736",
  "ENSG00000186092", "ENSG00000284770", "ENSG00000284771", "ENSG00000204287")
rowData(ids)$Symbol <- c("CD3E", "MS4A1", "PPBP", "OR4F5", "TBCE", "TBCE", NA)
# And with two genes of one name.
twins <- sce
rownames(twins)[c(2, 6)] <- "TBCE"
bare <- sce; rownames(bare) <- NULL
seed <- .Random.seed
"#,
            dir.path().to_str().unwrap()
        ))
        .await;
    let sce = vec!["sce".to_string()];
    let logcounts = assay("logcounts");
    // logcounts first, as scater plots it.
    assert_eq!(
        kernel.matrices(&sce).await,
        ["logcounts", "counts", "dense", "delayed"].map(|name| (assay(name), 7))
    );
    for gene in ["CD3E", "MS4A1", "PPBP", "OR4F5", "score", "LYZ", "HLA-DRA"] {
        let values = kernel.gene(&sce, gene, &logcounts).await;
        let own = expected(dir.path(), &format!("plot-{gene}"));
        assert!(same(&values, &own), "{gene}: {values:?} not {own:?}");
        for name in ["counts", "dense", "delayed"] {
            let values = kernel.gene(&sce, gene, &assay(name)).await;
            let own = expected(dir.path(), &format!("{name}-{gene}"));
            assert!(same(&values, &own), "{name} {gene}");
        }
    }
    let listed = kernel.genes(&["ids".into()], &logcounts).await;
    assert_eq!(listed.names[0].as_deref(), Some("ENSG00000198851"));
    let symbols = listed.symbols.unwrap();
    assert_eq!(symbols[4].as_deref(), Some("TBCE"));
    assert_eq!(symbols[5].as_deref(), Some("TBCE"));
    assert_eq!(symbols[6], None);
    // Two genes of one name: each can be asked for, and the name alone is
    // refused, not answered with the first.
    let twins = vec!["twins".to_string()];
    let said = kernel
        .refused(kernel.gene_call(&twins, "TBCE", None, &logcounts, None))
        .await;
    assert!(said.contains("2 genes have this name"), "{said}");
    for (nth, gene) in [(1, "MS4A1"), (2, "LYZ")] {
        let values = kernel.nth_gene(&twins, "TBCE", Some(nth), &logcounts).await;
        assert!(same(
            &values,
            &expected(dir.path(), &format!("plot-{gene}"))
        ));
    }
    assert_eq!(
        kernel
            .refused(kernel.gene_call(&twins, "TBCE", Some(3), &logcounts, None))
            .await,
        CELLMAP_ABSENT
    );
    // Without names there are no genes to look for.
    let bare = kernel.describe(&["bare".into()]).await;
    assert!(!bare.has_genes && bare.matrices.is_empty());
    kernel.run("stopifnot(identical(seed, .Random.seed))").await;
}

#[tokio::test]
#[ignore = "times a 2 million cell transfer with a real AnnData kernel"]
async fn time_cellmap_points_for_two_million_cells() {
    let dir = common::tempdir().unwrap();
    let Some(mut kernel) = start_anndata(dir.path()).await else {
        return;
    };
    kernel
        .run(
            r#"
adata = ad.AnnData(shape=(2_000_000, 1), var=pd.DataFrame(index=["CD3E"]))
adata.obsm["X_umap"] = np.arange(4_000_000, dtype=np.float32).reshape(2_000_000, 2)
"#,
        )
        .await;
    let started = Instant::now();
    let points: CellMapPoints = kernel
        .client
        .call(kernel.points_call(&["adata".into()], "X_umap", [1, 2]))
        .await
        .unwrap();
    let prepared = started.elapsed();
    let transfer_start = Instant::now();
    let (bytes, chunks) = download(&kernel.client, &points.transfer).await;
    let downloaded = transfer_start.elapsed();
    assert_eq!(
        (points.cells, points.missing, bytes.len(), chunks),
        (2_000_000, 0, 16_000_000, 4)
    );
    assert_eq!(
        f32::from_le_bytes(bytes[bytes.len() - 4..].try_into().unwrap()),
        3_999_999.0
    );
    assert_no_map_files(dir.path());
    eprintln!(
        "cellmap_points: {prepared:.3?} to prepare, {downloaded:.3?} to download, {:.3?} total for {} decoded bytes in {chunks} chunks",
        started.elapsed(),
        bytes.len()
    );
}
