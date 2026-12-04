//! Made-up cells for trying the map without a session: a PBMC-like
//! AnnData of human blood cells (T, B and NK cells, monocytes, dendritic
//! cells and platelets), its answers made byte for byte as the daemon's
//! `cellmap_*` calls send them (`docs/protocol.md`), so the tab reads them
//! as it reads a real session's. Only the check aid opens one
//! (`cellmap made-up N`).

use sandhill_proto::{
    CellMapColumn, CellMapColumnKind, CellMapDescription, CellMapEmbedding, CellMapFingerprint,
    CellMapObject,
};

use super::cells::SplitMix;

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

/// What `cellmap_describe` says of `n` made-up cells.
pub fn describe(n: usize) -> CellMapDescription {
    let fingerprint = |shape: [u64; 2]| CellMapFingerprint {
        cells: n as u64,
        shape,
        sample_hash: format!("made-up-{n}"),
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
pub fn points(n: usize, embedding: &str, [a, b]: [u32; 2]) -> Vec<u8> {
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

/// `cellmap_names`' bytes: a JSON list of 10x-style barcodes.
pub fn names(n: usize) -> Vec<u8> {
    let mut rng = SplitMix(0xBA4C ^ n as u64);
    let bases = *b"ACGT";
    let names: Vec<String> = (0..n)
        .map(|_| {
            let mut code: String = (0..14)
                .map(|_| bases[(rng.next_u64() & 3) as usize] as char)
                .collect();
            code.push_str("-1");
            code
        })
        .collect();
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
        let names: Vec<Option<String>> = serde_json::from_slice(&names(n)).unwrap();
        assert_eq!(names.len(), n);
        assert!(
            names[0]
                .as_ref()
                .is_some_and(|s| s.ends_with("-1") && s.len() == 16)
        );
    }
}
