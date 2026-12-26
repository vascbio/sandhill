//! Cell maps over the daemon's wire protocol with real Python and R kernels.
mod figures;
mod picks;

use crate::common;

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
    decode_base64, skips,
};
use serde_json::Value;

struct Kernel {
    daemon: Arc<Daemon>,
    client: Client,
    session: String,
}

impl Kernel {
    async fn start(state: &Path, names: &[&str]) -> Option<Self> {
        let name = common::any_kernel(names).await?;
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
                chunk_lines: None,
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

    async fn found_package(&self) -> bool {
        self.client
            .list_variables(&self.session, &[])
            .await
            .unwrap()
            .variables
            .iter()
            .any(|var| var.name == "cellmap_available" && var.summary.eq_ignore_ascii_case("true"))
    }

    async fn has_package(&self, package: &str) -> bool {
        let present = self.found_package().await;
        if !present {
            skips::test(skips::python_packages(package));
        }
        present
    }

    async fn has_r(&mut self, package: &str) -> bool {
        let present = self.finds_r(package).await;
        if !present {
            skips::test(skips::r_packages(package));
        }
        present
    }

    /// The same for a test that goes on without it.
    async fn finds_r(&mut self, package: &str) -> bool {
        self.run(&format!(
            "cellmap_available <- requireNamespace('{package}', quietly = TRUE)"
        ))
        .await;
        self.found_package().await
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
            beside: None,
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
            place: None,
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

pub(crate) fn numbers(bytes: &[u8]) -> Vec<f64> {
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

pub(crate) async fn download(client: &Client, transfer: &CellMapTransfer) -> (Vec<u8>, usize) {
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
    // Other positions of the same moment tell whose cells these are.
    let beside = async |other: &str| {
        let mut call = kernel.points_call(path, embedding, [1, 2]);
        if let Call::CellmapPoints { beside, .. } = &mut call {
            *beside = Some(CellMapPlace {
                embedding: other.into(),
                components: [2, 3],
            });
        }
        let answer: CellMapPoints = client.call(call).await.unwrap();
        assert_ne!(answer.hash, points.hash);
        answer.beside
    };
    assert_eq!(beside(embedding).await, Some(points.hash.clone()));
    assert_eq!(beside("another").await, None);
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

/// anndata 0.14 says its class is from `anndata`, older ones from
/// `anndata._core.anndata`: both have a map, another package's class of the
/// same name has none. With stand-ins, so that it runs without the package.
#[tokio::test]
async fn an_anndata_object_of_any_version_offers_a_map() {
    let dir = common::tempdir().unwrap();
    let Some(mut kernel) = Kernel::start(dir.path(), &["python3"]).await else {
        return;
    };
    kernel
        .run(
            r#"
class Positions:
    shape = (4, 2)
    class dtype:
        kind = "f"
def of(module):
    made = type("AnnData", (), {"__module__": module})()
    made.obsm = {"X_umap": Positions()}
    return made
new, old = of("anndata"), of("anndata._core.anndata")
other, alike = of("elsewhere.anndata"), of("anndatalike")
"#,
        )
        .await;
    for (name, offers) in [
        ("new", true),
        ("old", true),
        ("other", false),
        ("alike", false),
    ] {
        let target = offers.then(|| CellMapTarget {
            path: vec![name.into()],
            embedding: None,
        });
        assert_eq!(kernel.target(&[], name).await, target, "{name}");
    }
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

/// The same made-up human blood cells as [`R_CELLS`], as scanpy's usual
/// steps leave them: every gene's log-normalised values in `raw`, some of
/// the genes scaled in `X` in another order, and layers.
const PY_CELLS: &str = r#"
import warnings; warnings.filterwarnings("ignore")
rng = np.random.default_rng(7)
cells = [f"PBMC-{i:02d}" for i in range(1, 41)]
genes = ["CD3E", "MS4A1", "PPBP", "OR4F5", "score", "LYZ", "HLA-DRA"]
counts = rng.poisson(2, (40, len(genes))).astype("float32")
counts[:, 2] = 0; counts[16, 2] = 9
counts[:, 3] = 0
logged = np.log1p(counts / counts.sum(axis=1, keepdims=True) * 1e4).astype("float32")
whole = ad.AnnData(sparse.csr_matrix(logged), obs=pd.DataFrame(index=cells), var=pd.DataFrame(index=genes))
whole.layers["counts"] = sparse.csc_matrix(counts)
whole.layers["dense"] = counts / 3
whole.layers["coo"] = sparse.coo_matrix(counts * 5).tocsr()
whole.obsm["X_umap"] = rng.normal(size=(40, 2)).astype("float32")
whole.obs["score"] = np.arange(40) / 10
adata = whole.copy(); adata.raw = whole
adata = adata[:, ["LYZ", "CD3E", "MS4A1"]].copy()
dense = np.asarray(adata.X.todense())
adata.X = (dense - dense.mean(axis=0)) / dense.std(axis=0)

def expect(name, values):
    np.asarray(values, dtype="<f8").reshape(-1).tofile(f"{_expected}/{name}")

def held(matrix, gene):
    column = matrix[:, [gene]]
    return column.toarray() if hasattr(column, "toarray") else np.asarray(column)
"#;

#[tokio::test]
async fn an_anndata_gene_has_the_values_the_object_holds() {
    let dir = common::tempdir().unwrap();
    let Some(mut kernel) = start_anndata(dir.path()).await else {
        return;
    };
    kernel
        .run(&format!(
            r#"_expected = {:?}
{PY_CELLS}
for i, g in enumerate(genes):
    expect(f"raw-{{g}}", logged[:, i])
    expect(f"counts-{{g}}", counts[:, i])
    expect(f"dense-{{g}}", counts[:, i] / 3)
    expect(f"coo-{{g}}", counts[:, i] * 5)
for g in ["LYZ", "CD3E", "MS4A1"]:
    expect(f"x-{{g}}", held(adata.X, adata.var_names.get_loc(g)))
# The same cells in another order, some of them, and as a view of these.
turned = whole[cells[::-1]].copy()
some = adata[adata.obs["score"] > 2]
expect("turned", logged[::-1, 5]); expect("some-x", held(adata.X, 1)[21:]); expect("some-raw", logged[21:, 5])
# On disk, by cells and by genes.
whole.write_h5ad(f"{{_expected}}/whole.h5ad")
disk = ad.read_h5ad(f"{{_expected}}/whole.h5ad", backed="r")
# Subsets of both, by places, by yes and no, and by a slice: their columns are
# those of the object they were made from, at their cells.
picked = whole[[30, 2, 11], ["LYZ", "PPBP", "CD3E"]]
few = disk[whole.obs["score"].to_numpy() > 2, ["LYZ", "CD3E"]]
back = disk[::-3]
for name, matrix in dict(x=logged, counts=counts, dense=counts / 3, coo=counts * 5).items():
    expect(f"picked-{{name}}", matrix[[30, 2, 11], 5])
    expect(f"few-{{name}}", matrix[21:, 5])
    expect(f"back-{{name}}", matrix[::-3, 5])
# As 10x's files come: Ensembl IDs with the symbols beside them.
ids = whole.copy()
ids.var["gene_symbols"] = ["CD3E", "MS4A1", "PPBP", "OR4F5", "TBCE", "TBCE", "HLA-DRA"]
ids.var_names = ["ENSG00000198851", "ENSG00000156738", "ENSG00000163736", "ENSG00000186092",
                 "ENSG00000284770", "ENSG00000284771", "ENSG00000204287"]
# And by symbols, two of which are the same.
twins = ids.copy(); twins.var_names = ids.var["gene_symbols"].astype(str).tolist()
# A layer really named "None", which anndata 0.13 and later also call X.
named = whole.copy(); named.layers["None"] = counts * 7
expect("named", counts[:, 5] * 7)
# The session's names, without those IPython keeps for each cell it runs.
import re
own = lambda names: sorted(n for n in names if not re.fullmatch(r"_+(i+|oh|dh|ih)?[0-9]*", n))
before = [adata.X.copy(), logged.copy(), adata.obs.copy()]
state = rng.bit_generator.state; np.random.seed(1); legacy = np.random.get_state()[1].copy()
names = None; names = own(globals())
"#,
            dir.path().to_str().unwrap()
        ))
        .await;
    let layer = |name: &str| CellMapMatrix::Layer { name: name.into() };
    let (raw, x) = (CellMapMatrix::Raw, CellMapMatrix::X);
    let path = |name: &str| vec![name.to_string()];
    let genes = ["CD3E", "MS4A1", "PPBP", "OR4F5", "score", "LYZ", "HLA-DRA"];
    let layers = [
        ("counts", layer("counts")),
        ("dense", layer("dense")),
        ("coo", layer("coo")),
    ];
    // `raw` first when there is one, as scanpy plots it.
    assert_eq!(
        kernel.matrices(&path("adata")).await[..2],
        [(raw.clone(), 7), (x.clone(), 3)]
    );
    assert_eq!(kernel.matrices(&path("whole")).await[0], (x.clone(), 7));
    for gene in genes {
        let own = |name: &str| expected(dir.path(), &format!("{name}-{gene}"));
        for (object, matrix, name) in [
            ("adata", &raw, "raw"),
            ("whole", &x, "raw"),
            ("disk", &x, "raw"),
        ] {
            let values = kernel.gene(&path(object), gene, matrix).await;
            assert!(same(&values, &own(name)), "{gene} in {object}: {values:?}");
        }
        for (name, matrix) in &layers {
            for object in ["whole", "disk"] {
                let values = kernel.gene(&path(object), gene, matrix).await;
                assert!(same(&values, &own(name)), "{gene} in {object}'s {name}");
            }
        }
    }
    for gene in ["LYZ", "CD3E", "MS4A1"] {
        let values = kernel.gene(&path("adata"), gene, &x).await;
        assert!(
            same(&values, &expected(dir.path(), &format!("x-{gene}"))),
            "{gene} in X"
        );
    }
    for (object, gene, matrix, name) in [
        ("turned", "LYZ", &x, "turned"),
        ("some", "CD3E", &x, "some-x"),
        ("some", "LYZ", &raw, "some-raw"),
        ("named", "LYZ", &layer("None"), "named"),
    ] {
        let values = kernel.gene(&path(object), gene, matrix).await;
        assert!(
            same(&values, &expected(dir.path(), name)),
            "{name}: {values:?}"
        );
    }
    for object in ["picked", "few", "back"] {
        for (name, matrix) in layers.iter().chain([&("x", x.clone())]) {
            let values = kernel.gene(&path(object), "LYZ", matrix).await;
            let held = expected(dir.path(), &format!("{object}-{name}"));
            assert!(same(&values, &held), "{object}'s {name}: {values:?}");
        }
    }
    let whole = kernel.matrices(&path("whole")).await;
    assert!(!whole.contains(&(layer("None"), 7)), "{whole:?}");
    let named = kernel.matrices(&path("named")).await;
    assert_eq!(named.len(), whole.len() + 1, "{named:?}");
    assert_eq!(named.last(), Some(&(layer("None"), 7)));
    let listed = kernel.genes(&path("ids"), &x).await;
    assert_eq!(listed.names[0].as_deref(), Some("ENSG00000198851"));
    assert_eq!(listed.symbols.unwrap()[5].as_deref(), Some("TBCE"));
    assert_eq!(kernel.genes(&path("whole"), &x).await.symbols, None);
    let said = kernel
        .refused(kernel.gene_call(&path("twins"), "TBCE", None, &x, None))
        .await;
    assert!(said.contains("2 genes have this name"), "{said}");
    for (nth, gene) in [(1, "score"), (2, "LYZ")] {
        let values = kernel.nth_gene(&path("twins"), "TBCE", Some(nth), &x).await;
        assert!(same(&values, &expected(dir.path(), &format!("raw-{gene}"))));
    }
    for (object, gene, matrix) in [
        ("adata", "GAPDH", &raw),
        ("adata", "cd3e", &raw),
        ("adata", "PPBP", &x),
        ("whole", "CD3E", &raw),
        ("whole", "CD3E", &layer("tpm")),
    ] {
        let said = kernel
            .refused(kernel.gene_call(&path(object), gene, None, matrix, None))
            .await;
        assert_eq!(said, CELLMAP_ABSENT, "{gene} in {object}'s {matrix:?}");
    }
    // Reading leaves the session as it was.
    kernel
        .run(
            "assert np.array_equal(before[0], adata.X) and np.array_equal(before[1], logged)\n\
             assert before[2].equals(adata.obs)\n\
             assert names == own(globals()), set(globals()) ^ set(names)\n\
             assert state == rng.bit_generator.state and np.array_equal(legacy, np.random.get_state()[1])\n\
             assert some.is_view and picked.is_view and few.is_view and disk.isbacked",
        )
        .await;
    kernel.run("disk.file.close()").await;
    assert_no_map_files(dir.path());
}

/// `plotted(name, obj, gene)` writes the value `sc.pl.umap` gives each cell,
/// found by the place it draws the cell at.
const PY_PLOTTED: &str = r#"
def plotted(name, obj, gene, **how):
    drawn = sc.pl.umap(obj, color=gene, show=False, **how).collections[0]
    at = [tuple(p) for p in np.asarray(drawn.get_offsets(), dtype="float32")]
    values = dict(zip(at, np.ma.filled(drawn.get_array().astype("f8"), np.nan)))
    expect(name, [values[tuple(p)] for p in obj.obsm["X_umap"]])
    import matplotlib.pyplot as plt; plt.close("all")
"#;

/// Beside what the object holds, what `sc.pl.umap` itself gives each cell.
#[tokio::test]
async fn an_anndata_gene_has_the_values_scanpys_own_plot_shows() {
    let dir = common::tempdir().unwrap();
    let Some(mut kernel) = start_anndata(dir.path()).await else {
        return;
    };
    kernel
        .run("try:\n    import matplotlib; matplotlib.use('agg')\n    import scanpy as sc\nexcept ImportError:\n    cellmap_available = False")
        .await;
    if !kernel.has_package("scanpy").await {
        return;
    }
    kernel
        .run(&format!(
            r#"_expected = {:?}
{PY_CELLS}{PY_PLOTTED}
for g in genes:
    if g != "score":  # scanpy takes the obs column of that name
        plotted(f"raw-{{g}}", adata, g)
        plotted(f"counts-{{g}}", whole, g, layer="counts")
for g in ["LYZ", "CD3E", "MS4A1"]:
    plotted(f"x-{{g}}", adata, g, use_raw=False)
plotted("some", adata[adata.obs["score"] > 2].copy(), "LYZ")
some = adata[adata.obs["score"] > 2].copy()
"#,
            dir.path().to_str().unwrap()
        ))
        .await;
    let counts = CellMapMatrix::Layer {
        name: "counts".into(),
    };
    let (adata, whole) = (vec!["adata".to_string()], vec!["whole".to_string()]);
    for gene in ["CD3E", "MS4A1", "PPBP", "OR4F5", "LYZ", "HLA-DRA"] {
        let first = kernel.describe(&adata).await.matrices[0].matrix.clone();
        let values = kernel.gene(&adata, gene, &first).await;
        assert!(
            same(&values, &expected(dir.path(), &format!("raw-{gene}"))),
            "{gene}"
        );
        let values = kernel.gene(&whole, gene, &counts).await;
        assert!(
            same(&values, &expected(dir.path(), &format!("counts-{gene}"))),
            "{gene}"
        );
    }
    for gene in ["LYZ", "CD3E", "MS4A1"] {
        let values = kernel.gene(&adata, gene, &CellMapMatrix::X).await;
        assert!(
            same(&values, &expected(dir.path(), &format!("x-{gene}"))),
            "{gene} in X"
        );
    }
    let some = kernel
        .gene(&["some".into()], "LYZ", &CellMapMatrix::Raw)
        .await;
    assert!(same(&some, &expected(dir.path(), "some")));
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

/// IRkernel lets go of the requests queued behind one that fails, quiet
/// reads among them: one object that is gone must not keep the maps of the
/// others from being read after a run.
#[tokio::test]
async fn a_map_is_read_beside_one_whose_object_is_gone() {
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
sce <- SingleCellExperiment::SingleCellExperiment(assays = list(counts = counts))
SingleCellExperiment::reducedDim(sce, "UMAP") <- pos
"#
        ))
        .await;
    let describe = |path: &str| {
        kernel
            .client
            .call::<CellMapDescription>(Call::CellmapDescribe {
                session: kernel.session.clone(),
                path: vec![path.into()],
            })
    };
    let execute = |code: &str, quiet: bool| {
        kernel.client.call::<RunStarted>(Call::Execute {
            session: kernel.session.clone(),
            code: code.into(),
            cell: None,
            quiet,
            by: None,
            quarto_text: None,
            chunk_lines: None,
        })
    };
    for round in 0..5 {
        // One that is gone, and another pane's quiet run that fails.
        let (gone, failed, first, second) = tokio::join!(
            describe("gone"),
            execute("stop('of another pane')", true),
            describe("sce"),
            describe("sce")
        );
        let why = gone.unwrap_err().to_string();
        assert!(why.contains("no variable named gone"), "{why}");
        failed.unwrap();
        for there in [first, second] {
            let there = there.unwrap_or_else(|why| panic!("round {round}: {why}"));
            assert_eq!(there.cells, 4);
        }
    }
    // Nor may it take the user's own code with it.
    let (gone, run) = tokio::join!(describe("gone"), execute("mine <- 1", false));
    assert!(gone.is_err());
    run.unwrap();
    kernel.run("stopifnot(mine == 1)").await;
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

/// R writes the count of an object of exactly 100,000 cells as 1e+05,
/// which the daemon couldn't read: neither its map nor a gene showed.
#[tokio::test]
async fn a_seurat_object_of_a_round_number_of_cells_shows() {
    let dir = common::tempdir().unwrap();
    let Some(mut kernel) = Kernel::start(dir.path(), &["ark", "ir", "irkernel"]).await else {
        return;
    };
    if !kernel.has_r("SeuratObject").await {
        return;
    }
    kernel
        .run(
            r#"n <- 100000L
x <- Matrix::sparseMatrix(i = rep(1:2, n / 2), j = seq_len(n), x = as.double(seq_len(n)), dims = c(2L, n),
  dimnames = list(c("CD3E", "LYZ"), paste0("PBMC-", seq_len(n))))
seu <- suppressWarnings(SeuratObject::CreateSeuratObject(x))
seu[["umap"]] <- SeuratObject::CreateDimReducObject(key = "UMAP_", assay = "RNA",
  embeddings = matrix(as.double(seq_len(2 * n)), n, dimnames = list(colnames(x), c("UMAP_1", "UMAP_2"))))"#,
        )
        .await;
    let seu = vec!["seu".to_string()];
    let points: CellMapPoints = kernel
        .client
        .call(kernel.points_call(&seu, "umap", [1, 2]))
        .await
        .unwrap();
    assert_eq!((points.cells, points.missing), (100_000, 0));
    let values = kernel
        .gene(&seu, "LYZ", &seurat_layer("RNA", "counts"))
        .await;
    assert_eq!(values[..4], [0.0, 2.0, 0.0, 4.0]);
    assert_eq!(kernel.cell_names(&seu).await[99_999], "PBMC-100000");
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
    // While the session runs code, a gene and the genes' names are refused.
    let run = kernel.execute("answer <- readline('continue? ')").await;
    kernel.event(&run, EVENT_INPUT_REQUEST).await;
    for call in [
        kernel.gene_call(&sce, "LYZ", None, &logcounts, None),
        Call::CellmapGenes {
            session: kernel.session.clone(),
            path: sce.clone(),
            matrix: logcounts.clone(),
        },
    ] {
        assert!(matches!(
            kernel.client.call::<Value>(call).await,
            Err(ClientError::Remote(ref message)) if message == CELLMAP_BUSY
        ));
    }
    kernel.client.input(&kernel.session, "yes").await.unwrap();
    kernel.event(&run, EVENT_RUN_FINISHED).await;
    assert_no_map_files(dir.path());
}

/// Matrices that stay on disk: Seurat's with BPCells, and an HDF5 file
/// behind a SingleCellExperiment.
#[tokio::test]
async fn a_gene_is_read_from_a_matrix_kept_on_disk() {
    let dir = common::tempdir().unwrap();
    let Some(mut kernel) = Kernel::start(dir.path(), &["ark", "ir", "irkernel"]).await else {
        return;
    };
    let start = format!(
        ".expected <- {:?}\n{R_EXPECT}{R_CELLS}",
        dir.path().to_str().unwrap()
    );
    let bpcells = kernel.finds_r("BPCells").await && kernel.finds_r("Seurat").await;
    let hdf5 = kernel.finds_r("HDF5Array").await && kernel.finds_r("SingleCellExperiment").await;
    let lacks = |here: bool, what: &str, names: &str| match here {
        true => {}
        false if bpcells || hdf5 => skips::part(what, skips::r_packages(names)),
        false => skips::test(skips::r_packages(names)),
    };
    lacks(bpcells, "Seurat's with BPCells", "BPCells or Seurat");
    lacks(hdf5, "HDF5", "HDF5Array or SingleCellExperiment");
    if bpcells {
        kernel
            .run(&format!(
                r#"{start}suppressPackageStartupMessages(library(Seurat))
disk <- BPCells::write_matrix_dir(as(counts, "dgCMatrix"), file.path(.expected, "bp"))
seu <- CreateSeuratObject(disk)
seu <- NormalizeData(seu, verbose = FALSE)
seu[["umap"]] <- CreateDimReducObject(embeddings = pos, key = "UMAP_", assay = "RNA")
stopifnot(inherits(LayerData(seu, "data"), "IterableMatrix"))
for (g in genes) {{
  p <- suppressWarnings(FeaturePlot(seu, paste0("rna_", g)))[[1]]$data
  .expect(paste0("bp-", g), setNames(p[[4]], rownames(p)), cells)
}}
last <- names(warnings())"#
            ))
            .await;
        let (seu, data) = (vec!["seu".to_string()], seurat_layer("RNA", "data"));
        for gene in ["CD3E", "PPBP", "OR4F5", "LYZ"] {
            let values = kernel.gene(&seu, gene, &data).await;
            let own = expected(dir.path(), &format!("bp-{gene}"));
            assert!(same(&values, &own), "{gene}: {values:?} not {own:?}");
        }
        kernel
            .run("stopifnot(identical(last, names(warnings())))")
            .await;
    }
    if hdf5 {
        kernel
            .run(&format!(
                r#"{start}suppressPackageStartupMessages(library(SingleCellExperiment))
h5 <- HDF5Array::writeHDF5Array(as.matrix(log1p(counts)), file.path(.expected, "cells.h5"), "x")
dimnames(h5) <- dimnames(counts)
sce <- SingleCellExperiment(assays = list(logcounts = h5), reducedDims = list(UMAP = pos))
for (g in genes) .expect(paste0("h5-", g), log1p(counts[g, ]), cells)"#
            ))
            .await;
        for gene in ["CD3E", "PPBP", "OR4F5", "LYZ"] {
            let values = kernel
                .gene(&["sce".into()], gene, &assay("logcounts"))
                .await;
            assert!(same(&values, &expected(dir.path(), &format!("h5-{gene}"))));
        }
    }
    assert_no_map_files(dir.path());
}

/// PBMC3k (10x Genomics, 2,700 human blood cells) through Seurat's own
/// steps: 40 genes, common, rare and absent, against `FeaturePlot`.
#[tokio::test]
async fn forty_pbmc3k_genes_have_the_values_seurats_own_plot_shows() {
    let Some(matrix) = std::env::var_os("SANDHILL_PBMC3K_MATRIX") else {
        skips::test(skips::data("PBMC3k", "SANDHILL_PBMC3K_MATRIX"));
        return;
    };
    let dir = common::tempdir().unwrap();
    let Some(mut kernel) = Kernel::start(dir.path(), &["ark", "ir", "irkernel"]).await else {
        return;
    };
    if !kernel.has_r("Seurat").await {
        return;
    }
    kernel
        .run(&format!(
            r#"suppressPackageStartupMessages(library(Seurat)); .expected <- {:?}
{R_EXPECT}
seu <- CreateSeuratObject(Read10X({:?}))
seu <- NormalizeData(seu, verbose = FALSE)
cells <- colnames(seu)
# Two components are enough to put the cells somewhere.
set.seed(1); pos <- matrix(rnorm(2 * ncol(seu)), ncol = 2, dimnames = list(cells, c("UMAP_1", "UMAP_2")))
seu[["umap"]] <- CreateDimReducObject(embeddings = pos, key = "UMAP_", assay = "RNA")
in_cells <- Matrix::rowSums(LayerData(seu, "counts") > 0)
ranked <- names(sort(in_cells))
picked <- unique(c("CD3E", "MS4A1", "LYZ", "PPBP", "MALAT1", "FCGR3A", "NKG7", "GNLY",
  ranked[in_cells[ranked] == 0][1:6], ranked[in_cells[ranked] == 1][1:6],
  ranked[round(seq(1, length(ranked), length.out = 20))]))
p <- FeaturePlot(seu, paste0("rna_", picked), combine = FALSE)
for (i in seq_along(picked)) .expect(sprintf("gene-%02d", i), setNames(p[[i]]$data[[4]], rownames(p[[i]]$data)), cells)
writeLines(picked, file.path(.expected, "picked"))
"#,
            dir.path().to_str().unwrap(),
            matrix.to_str().unwrap()
        ))
        .await;
    let picked = std::fs::read_to_string(dir.path().join("picked")).unwrap();
    let (seu, data) = (vec!["seu".to_string()], seurat_layer("RNA", "data"));
    assert_eq!(kernel.matrices(&seu).await[0], (data.clone(), 32_738));
    let (mut absent, mut compared) = (0, 0);
    for (i, gene) in picked.lines().enumerate() {
        let values = kernel.gene(&seu, gene, &data).await;
        let own = expected(dir.path(), &format!("gene-{:02}", i + 1));
        assert_eq!(values.len(), 2_700);
        assert!(same(&values, &own), "{gene}");
        absent += usize::from(values.iter().all(|v| *v == 0.0));
        compared += 1;
    }
    assert!(
        compared >= 38 && absent >= 6,
        "{compared} genes, {absent} in no cell"
    );
    eprintln!("compared {compared} PBMC3k genes with FeaturePlot, {absent} of them in no cell");
}

/// The same cells through scanpy, against `sc.pl.umap`: from `raw`, which it
/// plots from, and from the scaled X beside it.
#[tokio::test]
async fn forty_pbmc3k_genes_have_the_values_scanpys_own_plot_shows() {
    let Some(matrix) = std::env::var_os("SANDHILL_PBMC3K_MATRIX") else {
        skips::test(skips::data("PBMC3k", "SANDHILL_PBMC3K_MATRIX"));
        return;
    };
    let dir = common::tempdir().unwrap();
    let Some(mut kernel) = start_anndata(dir.path()).await else {
        return;
    };
    kernel
        .run("try:\n    import matplotlib; matplotlib.use('agg')\n    import scanpy as sc\nexcept ImportError:\n    cellmap_available = False")
        .await;
    if !kernel.has_package("scanpy").await {
        return;
    }
    kernel
        .run(&format!(
            r#"_expected = {:?}
{PY_CELLS}{PY_PLOTTED}
pbmc = sc.read_10x_mtx({:?}, cache=False)
pbmc.var_names_make_unique()
sc.pp.normalize_total(pbmc, target_sum=1e4); sc.pp.log1p(pbmc)
pbmc.raw = pbmc.copy()
in_cells = np.asarray((pbmc.X > 0).sum(axis=0)).ravel()
order = np.argsort(in_cells, kind="stable")
pick = [pbmc.var_names.get_loc(g) for g in
        ["CD3E", "MS4A1", "LYZ", "PPBP", "MALAT1", "FCGR3A", "NKG7", "GNLY"]]
pick += order[in_cells[order] == 0][:6].tolist() + order[in_cells[order] == 1][:6].tolist()
pick += order[np.linspace(0, len(order) - 1, 20).round().astype(int)].tolist()
picked = list(dict.fromkeys(pbmc.var_names[pick]))
pbmc = pbmc[:, picked].copy(); sc.pp.scale(pbmc, max_value=10)
# Two components are enough to put the cells somewhere.
pbmc.obsm["X_umap"] = np.random.default_rng(1).normal(size=(pbmc.n_obs, 2)).astype("float32")
for i, g in enumerate(picked):
    plotted(f"raw-{{i}}", pbmc, g)
    plotted(f"x-{{i}}", pbmc, g, use_raw=False)
with open(f"{{_expected}}/picked", "w") as f:
    f.write("\n".join(picked))
"#,
            dir.path().to_str().unwrap(),
            matrix.to_str().unwrap()
        ))
        .await;
    let picked = std::fs::read_to_string(dir.path().join("picked")).unwrap();
    let pbmc = vec!["pbmc".to_string()];
    let genes = picked.lines().count() as u64;
    assert_eq!(
        kernel.matrices(&pbmc).await,
        [(CellMapMatrix::Raw, 32_738), (CellMapMatrix::X, genes)]
    );
    let (mut absent, mut compared) = (0, 0);
    for (i, gene) in picked.lines().enumerate() {
        let values = kernel.gene(&pbmc, gene, &CellMapMatrix::Raw).await;
        assert_eq!(values.len(), 2_700);
        assert!(
            same(&values, &expected(dir.path(), &format!("raw-{i}"))),
            "{gene}"
        );
        let scaled = kernel.gene(&pbmc, gene, &CellMapMatrix::X).await;
        assert!(
            same(&scaled, &expected(dir.path(), &format!("x-{i}"))),
            "{gene} in X"
        );
        absent += usize::from(values.iter().all(|v| *v == 0.0));
        compared += 1;
    }
    assert!(
        compared >= 38 && absent >= 6,
        "{compared} genes, {absent} in no cell"
    );
    eprintln!("compared {compared} PBMC3k genes with sc.pl.umap, {absent} of them in no cell");
}

/// The made-up matrix whose genes are timed: `SANDHILL_CELLMAP_CELLS` cells
/// (100,000 when unset), each with `SANDHILL_CELLMAP_GENES` genes (1,000)
/// of twice as many.
fn timed(what: &str, unset: usize) -> usize {
    std::env::var(what).map_or(unset, |n| n.parse().unwrap())
}

fn timed_cells() -> usize {
    timed("SANDHILL_CELLMAP_CELLS", 100_000)
}

fn timed_genes() -> usize {
    timed("SANDHILL_CELLMAP_GENES", 1_000)
}

async fn time_genes(kernel: &Kernel, path: &str, matrix: &CellMapMatrix, what: &str) {
    let path = vec![path.to_string()];
    let mut took = Vec::new();
    for gene in ["GENE5", "GENE100", "GENE400"] {
        let started = Instant::now();
        let place = CellMapPlace {
            embedding: kernel.describe(&path).await.embeddings[0].name.clone(),
            components: [1, 2],
        };
        let described = started.elapsed();
        let started = Instant::now();
        let answer: CellMapValues = kernel
            .client
            .call(kernel.gene_call(&path, gene, None, matrix, Some(place)))
            .await
            .unwrap();
        let read = started.elapsed();
        let (bytes, _) = download(&kernel.client, &answer.transfer).await;
        assert_eq!(bytes.len(), timed_cells() * 8);
        took.push(format!(
            "{:.2} s ({:.2} s with the transfer; describe {:.2} s)",
            read.as_secs_f64(),
            started.elapsed().as_secs_f64(),
            described.as_secs_f64()
        ));
    }
    eprintln!(
        "a gene of {} cells with {} genes each, {what}: {}",
        timed_cells(),
        timed_genes(),
        took.join(", ")
    );
}

#[tokio::test]
#[ignore = "times one gene of a large made-up matrix in a real R kernel"]
async fn time_one_gene_in_r() {
    let dir = common::tempdir().unwrap();
    let Some(mut kernel) = Kernel::start(dir.path(), &["ark", "ir", "irkernel"]).await else {
        return;
    };
    if !kernel.has_r("SeuratObject").await || !kernel.has_r("SingleCellExperiment").await {
        return;
    }
    let (cells, genes) = (timed_cells(), timed_genes());
    let run = kernel
        .execute(&format!(
            r#"suppressPackageStartupMessages({{library(SeuratObject); library(SingleCellExperiment)}})
n <- {cells}L; k <- {genes}L; m <- 2L * k
i <- rep.int(seq.int(1L, m, by = 2L) - 1L, n) + rep(rep_len(0:1, n), each = k)
x <- new("dgCMatrix", i = as.integer(i), p = as.integer(seq(0, by = k, length.out = n + 1)), x = as.double(i %% 7 + 1), Dim = c(m, n),
  Dimnames = list(paste0("GENE", seq_len(m)), paste0("CELL-", seq_len(n)))); rm(i)
pos <- matrix(as.double(seq_len(2 * n)), n, dimnames = list(colnames(x), c("UMAP_1", "UMAP_2")))
seu <- CreateSeuratObject(x); LayerData(seu, "data") <- x
seu[["umap"]] <- CreateDimReducObject(embeddings = pos, key = "UMAP_", assay = "RNA")
sce <- SingleCellExperiment(assays = list(logcounts = x), reducedDims = list(UMAP = pos)); rm(x); invisible(gc())
"#
        ))
        .await;
    let done = tokio::time::timeout(Duration::from_secs(400), async {
        loop {
            let event = kernel.client.next_event().await.unwrap();
            if event.msg_type == EVENT_RUN_FINISHED && event.run.as_deref() == Some(&run.run) {
                return serde_json::from_value::<RunFinished>(event.content).unwrap();
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(done.status, "ok");
    time_genes(&kernel, "seu", &seurat_layer("RNA", "data"), "Seurat").await;
    time_genes(&kernel, "sce", &assay("logcounts"), "SingleCellExperiment").await;
}

#[tokio::test]
#[ignore = "times one gene of a large made-up matrix in a real Python kernel"]
async fn time_one_gene_in_python() {
    let dir = common::tempdir().unwrap();
    let Some(mut kernel) = start_anndata(dir.path()).await else {
        return;
    };
    let (cells, genes) = (timed_cells(), timed_genes());
    kernel
        .run(&format!(
            r#"n, m, k = {cells}, {genes} * 2, {genes}
i = (np.tile(np.arange(0, m, 2, dtype="int32"), n).reshape(n, k) + (np.arange(n) % 2)[:, None].astype("int32")).reshape(-1)
x = sparse.csr_matrix(((i % 7 + 1).astype("float32"), i, np.arange(n + 1, dtype="int64") * k), shape=(n, m)); del i
adata = ad.AnnData(x, obs=pd.DataFrame(index=[f"CELL-{{c}}" for c in range(n)]), var=pd.DataFrame(index=[f"GENE{{g}}" for g in range(1, m + 1)]))
adata.obsm["X_umap"] = np.arange(2 * n, dtype="float32").reshape(n, 2)
"#
        ))
        .await;
    time_genes(&kernel, "adata", &CellMapMatrix::X, "AnnData by cells").await;
    kernel.run("adata.X = adata.X.tocsc()").await;
    time_genes(&kernel, "adata", &CellMapMatrix::X, "AnnData by genes").await;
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
