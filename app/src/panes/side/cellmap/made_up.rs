//! Made-up cells for trying the map without a session: a PBMC-like
//! AnnData of human blood cells (T, B and NK cells, monocytes, dendritic
//! cells and platelets), its answers made byte for byte as the daemon's
//! `cellmap_*` calls send them (`docs/protocol.md`), so the tab reads them
//! as it reads a real session's. Only the check aid opens one
//! (`cellmap made-up N`) or a test.

use std::cell::{Cell, RefCell};
use std::time::Duration;

use sandhill_proto::{
    CellMapColumn, CellMapColumnKind, CellMapDescription, CellMapEmbedding, CellMapFingerprint,
    CellMapGeneNames, CellMapInSession, CellMapMatrix, CellMapMatrixInfo, CellMapObject,
    CellMapPlace, CellMapSend, CellMapSource,
};

use super::cells::SplitMix;
use super::fetch::Failure;
use super::reads::Colouring;

/// The cell types, in PBMC3k's proportions (2,638 cells), with where each
/// sits on the UMAP and on the first principal components.
const TYPES: [(&str, u32, [f64; 2], [f64; 2]); 8] = [
    ("CD4 T cells", 1151, [-4.0, 3.0], [-6.0, 1.0]),
    ("CD14 monocytes", 480, [6.0, -2.0], [9.0, 2.0]),
    ("B cells", 342, [-1.0, -8.0], [-3.0, -6.0]),
    ("CD8 T cells", 308, [-6.5, 6.5], [-7.0, 3.5]),
    ("FCGR3A monocytes", 162, [8.5, 1.5], [11.0, 4.5]),
    ("NK cells", 154, [-8.0, 9.0], [-8.5, 6.0]),
    ("Dendritic cells", 28, [4.0, -5.0], [6.0, -2.0]),
    ("Platelets", 13, [1.0, 9.5], [1.0, 9.0]),
];

/// scanpy's default colours for the first eight values, as `uns` keeps
/// them after a first plot.
const SCANPY: [&str; 8] = [
    "#1f77b4", "#ff7f0e", "#279e68", "#d62728", "#aa40fc", "#8c564b", "#e377c2", "#b5bd61",
];

/// The columns: two categories (one with its own colours) and two numbers.
const COLUMNS: [&str; 4] = ["cell_type", "leiden", "n_genes_by_counts", "pct_counts_mt"];

/// The genes, with how much of each the cell types have (in the order of
/// [`TYPES`]) and the share of their cells that have any: markers people
/// know, a gene in every cell, one in the platelets alone, two that share a
/// name, and one that no cell has.
const GENES: [(&str, [f64; 8], f64); 12] = [
    ("MALAT1", [5.8, 5.2, 5.6, 5.9, 5.0, 5.7, 5.1, 3.4], 1.0),
    ("CD3E", [2.4, 0.0, 0.0, 2.3, 0.0, 0.3, 0.0, 0.0], 0.8),
    ("CD3D", [2.8, 0.0, 0.1, 2.7, 0.0, 0.2, 0.0, 0.0], 0.85),
    ("CD8A", [0.1, 0.0, 0.0, 2.0, 0.0, 0.1, 0.0, 0.0], 0.6),
    ("MS4A1", [0.0, 0.0, 2.6, 0.0, 0.0, 0.0, 0.1, 0.0], 0.8),
    ("LYZ", [0.6, 4.8, 0.7, 0.6, 3.9, 0.6, 4.2, 0.5], 0.95),
    ("NKG7", [0.2, 0.1, 0.1, 2.6, 0.4, 4.2, 0.0, 0.0], 0.9),
    ("FCGR3A", [0.0, 0.2, 0.0, 0.1, 2.7, 1.8, 0.2, 0.0], 0.8),
    ("PPBP", [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 5.6], 1.0),
    ("TBCE", [0.5, 0.4, 0.5, 0.4, 0.5, 0.4, 0.5, 0.2], 0.2),
    ("TBCE", [0.0, 0.9, 0.0, 0.0, 0.9, 0.0, 0.6, 0.0], 0.3),
    ("OR4F5", [0.0; 8], 0.0),
];

/// Made-up cells and the session they are in, as a test sets it.
#[derive(Debug, Default)]
pub struct MadeUp {
    pub cells: usize,
    /// The session runs code: it answers nothing.
    pub busy: Cell<bool>,
    /// How long each answer takes.
    pub takes: Cell<Duration>,
    /// Goes up when a run changes the values, or moves the cells.
    pub values: Cell<u32>,
    pub layout: Cell<u32>,
    /// Genes and columns that a run took out of the object.
    pub without: RefCell<Vec<String>>,
    /// Whether a run removed the object.
    pub removed: Cell<bool>,
    /// Goes up when a run gives the cells other names.
    pub names: Cell<u32>,
    /// Each name is two cells'.
    pub shared: Cell<bool>,
    /// The session's variables beside the object, and its folder's files.
    pub variables: RefCell<Vec<String>>,
    pub files: RefCell<Vec<String>>,
    /// Its Python has no matplotlib.
    pub bare: Cell<bool>,
    /// The code sent to it, the last at the end.
    pub sent: RefCell<Vec<CellMapSend>>,
}

impl PartialEq for MadeUp {
    fn eq(&self, other: &Self) -> bool {
        self.cells == other.cells
    }
}

/// The object as it is in one moment, for making its bytes elsewhere.
#[derive(Clone, Debug)]
pub struct Now {
    pub cells: usize,
    values: u32,
    layout: u32,
    named: u32,
    shared: bool,
    without: Vec<String>,
}

impl MadeUp {
    pub fn new(cells: usize) -> Self {
        MadeUp {
            cells: cells.max(1),
            ..MadeUp::default()
        }
    }

    /// Waits as long as an answer takes; refused while the session is busy.
    pub async fn answer(&self) -> Result<(), Failure> {
        if self.busy.get() {
            return Err(Failure::Busy);
        }
        if !self.takes.get().is_zero() {
            nsh_core::prelude::timer(self.takes.get()).await;
        }
        if self.removed.get() {
            return Err(Failure::Removed);
        }
        Ok(())
    }

    pub fn now(&self) -> Now {
        Now {
            cells: self.cells,
            values: self.values.get(),
            layout: self.layout.get(),
            named: self.names.get(),
            shared: self.shared.get(),
            without: self.without.borrow().clone(),
        }
    }

    pub fn names_hash(&self) -> String {
        let (named, shared) = (self.names.get(), self.shared.get());
        format!("names {} {named} {shared}", self.cells)
    }

    /// What code about some of the cells needs to know.
    pub fn object(&self) -> CellMapInSession {
        let mut variables = vec!["pbmc".to_string()];
        variables.extend(self.variables.borrow().iter().cloned());
        CellMapInSession {
            code: "pbmc".into(),
            on_disk: false,
            folder: "/made-up".into(),
            variables,
            reserved: ["list", "pbmc"].map(String::from).to_vec(),
            columns: COLUMNS.map(String::from).to_vec(),
            reserved_columns: Vec::new(),
            packages: if self.bare.get() {
                Default::default()
            } else {
                [("matplotlib".to_string(), "3.11.2".to_string())].into()
            },
            keys: Default::default(),
            sparse: false,
        }
    }

    /// Takes code as the daemon does: only for the cells and values it has,
    /// and never over a name in use unless told to. The run's id.
    pub fn send(
        &self,
        place: &CellMapPlace,
        (positions, names): (&str, &str),
        send: CellMapSend,
    ) -> Result<String, Failure> {
        if positions != self.positions_hash(place) || names != self.names_hash() {
            return Err(Failure::Changed);
        }
        let hash = |source: &CellMapSource| self.values_hash(&Colouring::of(source));
        if send.values.iter().any(|v| hash(&v.source) != v.hash) {
            return Err(Failure::Recoloured);
        }
        let object = self.object();
        let used = if send.column {
            &object.columns
        } else {
            &object.variables
        };
        if used.contains(&send.name) && !send.replace {
            return Err(Failure::Used);
        }
        let mut sent = self.sent.borrow_mut();
        sent.push(send);
        Ok(format!("run {}", sent.len()))
    }

    pub fn positions_hash(&self, place: &CellMapPlace) -> String {
        format!("{} {place:?} {}", self.cells, self.layout.get())
    }

    pub fn values_hash(&self, colouring: &Colouring) -> String {
        format!("{} {colouring:?} {}", self.cells, self.values.get())
    }

    pub fn describe(&self) -> CellMapDescription {
        let mut described = describe(self.cells);
        described
            .columns
            .retain(|c| !self.without.borrow().contains(&c.name));
        for e in &mut described.embeddings {
            e.fingerprint.sample_hash = format!("made-up-{}-{}", self.cells, self.layout.get());
        }
        described
    }
}

impl Now {
    /// `cellmap_points`' bytes. A run that moved the cells turned the map.
    pub fn points(&self, embedding: &str, components: [u32; 2]) -> Vec<u8> {
        let mut bytes = points(self.cells, embedding, components);
        if self.layout % 2 == 1 {
            for number in bytes.as_chunks_mut::<4>().0 {
                *number = (-f32::from_le_bytes(*number)).to_le_bytes();
            }
        }
        bytes
    }

    /// `cellmap_names`' bytes.
    pub fn names(&self) -> Vec<u8> {
        names(self.cells, self.named, self.shared)
    }

    /// `cellmap_values`' bytes, and their kind; none for what the object
    /// doesn't have.
    pub fn values(&self, colouring: &Colouring) -> Option<(CellMapColumnKind, Vec<u8>)> {
        if self.without.iter().any(|w| w == colouring.name()) {
            return None;
        }
        match colouring {
            Colouring::Column { name } => values(self.cells, name),
            Colouring::Gene { name, nth, matrix } => {
                let counts = matrix != &CellMapMatrix::Raw;
                gene(self.cells, name, *nth, counts, self.values)
                    .map(|bytes| (CellMapColumnKind::Number, bytes))
            }
        }
    }
}

/// `cellmap_genes`' names.
pub fn genes() -> CellMapGeneNames {
    CellMapGeneNames {
        names: GENES.iter().map(|g| Some(g.0.to_string())).collect(),
        symbols: None,
    }
}

/// A gene's value in each cell: log-normalised, or the counts behind it.
/// After `runs` runs that changed the values, there is less of each.
fn gene(n: usize, name: &str, nth: Option<u32>, counts: bool, runs: u32) -> Option<Vec<u8>> {
    let (k, (_, levels, share)) = GENES
        .iter()
        .enumerate()
        .filter(|(_, g)| g.0 == name)
        .nth(nth.unwrap_or(1).max(1) as usize - 1)?;
    let mut rng = SplitMix(0x6E4E ^ n as u64 ^ ((k as u64) << 32));
    let mut out = Vec::with_capacity(n * 8);
    for t in types(n) {
        let (z, _) = rng.normal_pair();
        let has = rng.next() < *share;
        let v = if has && levels[t] > 0.0 {
            (levels[t] + 0.45 * z).max(0.05) / f64::from(runs + 1)
        } else {
            0.0
        };
        let v = if counts { v.exp_m1().round() } else { v };
        out.extend_from_slice(&v.to_le_bytes());
    }
    Some(out)
}

/// What `cellmap_describe` says of `n` made-up cells.
fn describe(n: usize) -> CellMapDescription {
    let fingerprint = |shape: [u64; 2]| CellMapFingerprint {
        cells: n as u64,
        shape,
        sample_hash: String::new(),
    };
    let mut labels: Vec<&str> = TYPES.iter().map(|t| t.0).collect();
    labels.sort_unstable();
    CellMapDescription {
        kind: CellMapObject::AnnData,
        cells: n as u64,
        too_large: false,
        embeddings: vec![
            CellMapEmbedding {
                name: "X_pca".into(),
                components: 50,
                fingerprint: fingerprint([n as u64, 50]),
            },
            CellMapEmbedding {
                name: "X_umap".into(),
                components: 2,
                fingerprint: fingerprint([n as u64, 2]),
            },
        ],
        columns: vec![
            CellMapColumn {
                name: COLUMNS[0].into(),
                kind: CellMapColumnKind::Category,
                values: TYPES.len() as u64,
                colors: Some(SCANPY.iter().map(|c| c.to_string()).collect()),
            },
            CellMapColumn {
                name: COLUMNS[1].into(),
                kind: CellMapColumnKind::Category,
                values: TYPES.len() as u64,
                colors: None,
            },
            CellMapColumn {
                name: COLUMNS[2].into(),
                kind: CellMapColumnKind::Number,
                values: n as u64,
                colors: None,
            },
            CellMapColumn {
                name: COLUMNS[3].into(),
                kind: CellMapColumnKind::Number,
                values: n as u64,
                colors: None,
            },
        ],
        has_genes: true,
        matrices: [
            CellMapMatrix::Raw,
            CellMapMatrix::X,
            CellMapMatrix::Layer {
                name: "counts".into(),
            },
        ]
        .map(|matrix| CellMapMatrixInfo {
            matrix,
            genes: GENES.len() as u64,
        })
        .to_vec(),
    }
}

/// Each cell's type, in PBMC3k's proportions, the same for the same `n`.
fn types(n: usize) -> Vec<usize> {
    let total: u32 = TYPES.iter().map(|t| t.1).sum();
    let mut rng = SplitMix(0xB100D ^ n as u64);
    (0..n)
        .map(|_| {
            let mut pick = rng.next() * f64::from(total);
            for (i, t) in TYPES.iter().enumerate() {
                if pick < f64::from(t.1) {
                    return i;
                }
                pick -= f64::from(t.1);
            }
            TYPES.len() - 1
        })
        .collect()
}

/// `cellmap_points`' bytes: f32 pairs for components `[a, b]` (from 1).
fn points(n: usize, embedding: &str, [a, b]: [u32; 2]) -> Vec<u8> {
    let types = types(n);
    let mut rng = SplitMix(0x0E4B ^ n as u64 ^ (u64::from(a) << 8) ^ (u64::from(b) << 16));
    let umap = embedding == "X_umap";
    let mut out = Vec::with_capacity(n * 8);
    for (i, &t) in types.iter().enumerate() {
        let (centre, spread) = if umap {
            (TYPES[t].2, [1.1, 0.8])
        } else {
            (TYPES[t].3, [1.6, 1.4])
        };
        let (dx, dy) = rng.normal_pair();
        let mut xy = [centre[0] + dx * spread[0], centre[1] + dy * spread[1]];
        if !umap {
            // Later components: the types closer together, more noise.
            let fade = 1.0 / f64::from(a.max(b).max(2) - 1);
            xy = xy.map(|v| v * fade);
        }
        // One cell in 500 without a position, as after a filter.
        if i % 500 == 499 {
            xy = [f64::NAN, f64::NAN];
        }
        out.extend_from_slice(&(xy[0] as f32).to_le_bytes());
        out.extend_from_slice(&(xy[1] as f32).to_le_bytes());
    }
    out
}

/// `cellmap_values`' bytes for column `name`, and its kind.
pub fn values(n: usize, name: &str) -> Option<(CellMapColumnKind, Vec<u8>)> {
    let types = types(n);
    let mut rng = SplitMix(0x7A1E ^ n as u64);
    match name {
        "cell_type" | "leiden" => {
            let labels: Vec<String> = if name == "cell_type" {
                let mut l: Vec<&str> = TYPES.iter().map(|t| t.0).collect();
                l.sort_unstable();
                l.into_iter().map(str::to_string).collect()
            } else {
                (0..TYPES.len()).map(|i| i.to_string()).collect()
            };
            let mut out = Vec::with_capacity(n * 4 + 256);
            for &t in &types {
                let code = if name == "cell_type" {
                    labels.iter().position(|l| l == TYPES[t].0).unwrap_or(0) as i32
                } else {
                    t as i32
                };
                out.extend_from_slice(&code.to_le_bytes());
            }
            out.extend_from_slice(&serde_json::to_vec(&labels).unwrap_or_default());
            Some((CellMapColumnKind::Category, out))
        }
        "n_genes_by_counts" | "pct_counts_mt" => {
            let mut out = Vec::with_capacity(n * 8);
            for &t in &types {
                let (z, _) = rng.normal_pair();
                let v = if name == "n_genes_by_counts" {
                    (700.0 + 120.0 * t as f64 + 180.0 * z).max(200.0).round()
                } else {
                    (2.0 + 0.4 * t as f64 + 0.9 * z).clamp(0.0, 12.0)
                };
                out.extend_from_slice(&v.to_le_bytes());
            }
            Some((CellMapColumnKind::Number, out))
        }
        _ => None,
    }
}

/// `cellmap_names`' bytes: a JSON list of 10x-style barcodes, others after
/// each run that `named` the cells anew.
fn names(n: usize, named: u32, shared: bool) -> Vec<u8> {
    let mut rng = SplitMix(0xBA4C ^ n as u64 ^ (u64::from(named) << 40));
    let bases = *b"ACGT";
    let mut names: Vec<String> = (0..n)
        .map(|_| {
            let mut code: String = (0..14)
                .map(|_| bases[(rng.next_u64() & 3) as usize] as char)
                .collect();
            code.push_str("-1");
            code
        })
        .collect();
    if shared {
        for i in (1..n).step_by(2) {
            names[i] = names[i - 1].clone();
        }
    }
    serde_json::to_vec(&names).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::super::cells::{Points, Values};
    use super::*;

    #[test]
    fn made_up_cells_read_as_a_sessions_do() {
        let n = 2_638;
        let description = describe(n);
        assert_eq!(description.cells, n as u64);
        let points = Points::decode(&points(n, "X_umap", [1, 2]), n as u64).unwrap();
        assert_eq!(points.len(), n);
        assert_eq!(points.missing, 5);
        let (kind, bytes) = values(n, "cell_type").unwrap();
        let Values::Category(c) = Values::decode(&bytes, n as u64, kind).unwrap() else {
            panic!("a category");
        };
        assert_eq!(c.labels.len(), 8);
        assert_eq!(c.counts.iter().sum::<u64>(), n as u64);
        assert!(c.labels.contains(&"NK cells".to_string()));
        let names: Vec<Option<String>> = serde_json::from_slice(&names(n, 0, false)).unwrap();
        assert_eq!(names.len(), n);
        assert!(
            names[0]
                .as_ref()
                .is_some_and(|s| s.ends_with("-1") && s.len() == 16)
        );
        // The genes: a marker in its own cells, one in the platelets alone,
        // one in none.
        let of = |name: &str, nth| {
            let bytes = gene(n, name, nth, false, 0).unwrap();
            match Values::decode(&bytes, n as u64, CellMapColumnKind::Number).unwrap() {
                Values::Number(numbers) => numbers,
                Values::Category(_) => panic!("a gene is a number"),
            }
        };
        let above = |name| of(name, None).above;
        assert!((900..1600).contains(&above("CD3E")), "{}", above("CD3E"));
        assert!((1..26).contains(&above("PPBP")), "{}", above("PPBP"));
        assert_eq!((above("MALAT1"), above("OR4F5")), (n as u64, 0));
        assert_ne!(of("TBCE", Some(1)), of("TBCE", Some(2)));
        assert!(gene(n, "TBCE", Some(3), false, 0).is_none());
    }
}
