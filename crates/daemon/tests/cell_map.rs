//! Cell maps over the daemon's wire protocol with real Python and R kernels.
mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sandhill_daemon::{Daemon, StateDir};
use sandhill_proto::client::{Client, ClientError};
use sandhill_proto::{
    CELLMAP_BUSY, CELLMAP_MAX_CELLS, Call, CellMapChunk, CellMapColumnKind, CellMapDescription,
    CellMapNames, CellMapObject, CellMapPoints, CellMapSource, CellMapTarget, CellMapTransfer,
    CellMapValues, EVENT_INPUT_REQUEST, EVENT_RUN_FINISHED, Event, MAX_READ_BYTES, RunFinished,
    RunStarted, decode_base64,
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
        }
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
    kernel
        .run("cellmap_available <- requireNamespace('SeuratObject', quietly = TRUE)")
        .await;
    if !kernel.has_package("SeuratObject").await {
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
    kernel
        .run("cellmap_available <- requireNamespace('SingleCellExperiment', quietly = TRUE)")
        .await;
    if !kernel.has_package("SingleCellExperiment").await {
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
