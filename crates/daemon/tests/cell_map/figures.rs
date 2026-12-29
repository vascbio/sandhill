//! Save as Figure in a real R or Python session: the figure's own dots are
//! the map's, each cell at its place, in its colour and in the order the
//! map draws them; nothing stays behind in the session; and a figure of an
//! object that changed is never drawn.

use sandhill_daemon::cellmap::figure::{Colour, Figure, Picked, code, mixed};
use sandhill_daemon::cellmap::pick::{CellSet, Listed};
use sandhill_proto::{
    BLOB_KEY, CELLMAP_CHANGED, CELLMAP_NAME_USED, CELLMAP_RECOLOURED, CellMapPickFile, CellMapSend,
    CellMapValuesSeen,
};

use super::picks::Seen;
use super::*;

/// The map's number scale (`colour::steps` of the app).
const SCALE: [(f64, &str); 8] = [
    (0.0, "#D4D4D4"),
    (0.25, "#AABFBA"),
    (0.5, "#7FAAA1"),
    (0.75, "#509689"),
    (0.9, "#2E897A"),
    (0.95, "#1E8576"),
    (0.98, "#0F8373"),
    (1.0, "#008171"),
];
const GROUPS: [&str; 6] = [
    "#D93A21", "#1F8FB0", "#00856F", "#3C5488", "#B8562F", "#6B76A8",
];

/// What a figure is asked to show.
#[derive(Clone)]
struct Ask<'a> {
    path: &'a str,
    embedding: &'a str,
    by: Option<CellMapSource>,
    hidden: &'a [&'a str],
    part: Option<[f64; 4]>,
    names: bool,
    picked: Option<CellSet>,
    /// Packages the session is taken not to have.
    without: &'a [&'a str],
}

impl<'a> Ask<'a> {
    fn of(path: &'a str, embedding: &'a str, by: Option<CellMapSource>) -> Self {
        Ask {
            path,
            embedding,
            by,
            hidden: &[],
            part: None,
            names: false,
            picked: None,
            without: &[],
        }
    }
}

fn column(name: &str) -> Option<CellMapSource> {
    Some(CellMapSource::Column { name: name.into() })
}

fn gene(name: &str, nth: Option<u32>, matrix: CellMapMatrix) -> Option<CellMapSource> {
    Some(CellMapSource::Gene {
        name: name.into(),
        nth,
        matrix,
    })
}

/// A dot: its place, its colour, and whether the cell is picked.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Dot {
    at: [f32; 2],
    colour: [f64; 3],
    picked: bool,
}

/// What the map was sent: every cell's place and its value.
struct Map {
    points: Vec<[f32; 2]>,
    values: Values,
    /// The colouring read, and the column of the names on the map when that
    /// is another one.
    seen: Vec<CellMapValuesSeen>,
}

enum Values {
    One,
    Groups(Vec<i32>, Vec<String>),
    Numbers(Vec<f64>, f64, f64),
}

fn rgb(hex: &str) -> [f64; 3] {
    let v = u32::from_str_radix(&hex[1..], 16).unwrap();
    [v >> 16, v >> 8 & 255, v & 255].map(f64::from)
}

/// The scale's colour at `t`, between its two nearest steps.
fn on_scale(t: f64) -> [f64; 3] {
    let t = t.clamp(0.0, 1.0);
    let i = SCALE.iter().rposition(|(at, _)| *at <= t).unwrap();
    let ((from, a), (to, b)) = (SCALE[i], SCALE[(i + 1).min(SCALE.len() - 1)]);
    let (a, b) = (rgb(a), rgb(b));
    let share = if to > from {
        (t - from) / (to - from)
    } else {
        0.0
    };
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * share)
}

const MISSING: &str = "#DEDEDE";
const MISSING_NUMBER: &str = "#ECECEC";

impl Kernel {
    async fn map(&self, seen: &Seen, by: Option<&CellMapSource>) -> Map {
        let points: CellMapPoints = self
            .client
            .call(self.points_call(&seen.path, &seen.place.embedding, [1, 2]))
            .await
            .unwrap();
        let bytes = download(&self.client, &points.transfer).await.0;
        let floats = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b));
        let floats: Vec<f32> = floats.collect();
        let points = floats.as_chunks::<2>().0.to_vec();
        let Some(source) = by else {
            return Map {
                points,
                values: Values::One,
                seen: Vec::new(),
            };
        };
        let values: CellMapValues = self
            .client
            .call(Call::CellmapValues {
                session: self.session.clone(),
                path: seen.path.clone(),
                source: source.clone(),
                place: Some(seen.place.clone()),
            })
            .await
            .unwrap();
        let bytes = download(&self.client, &values.transfer).await.0;
        let cells = values.cells as usize;
        let seen = vec![CellMapValuesSeen {
            source: source.clone(),
            hash: values.hash,
        }];
        let values = if values.kind == CellMapColumnKind::Number {
            let values = numbers(&bytes);
            // The map's ends: the 1st and 99th percentiles.
            let mut all: Vec<f64> = values.iter().copied().filter(|v| !v.is_nan()).collect();
            all.sort_by(f64::total_cmp);
            let at = |q: f64| all[((all.len() - 1) as f64 * q).round() as usize];
            Values::Numbers(values, at(0.01), at(0.99))
        } else {
            let (codes, labels) = bytes.split_at(cells * 4);
            let codes = codes.as_chunks::<4>().0.iter();
            Values::Groups(
                codes.map(|b| i32::from_le_bytes(*b)).collect(),
                serde_json::from_slice(labels).unwrap(),
            )
        };
        Map {
            points,
            values,
            seen,
        }
    }

    /// Draws what `ask` says as the app does. The code that ran, and the
    /// dots the map draws for it, in their order.
    async fn figure(&self, ask: &Ask<'_>) -> Result<Drawn, String> {
        let mut seen = self.see(ask.path, ask.embedding).await;
        let has = |name: &String| !ask.without.contains(&name.as_str());
        seen.object.packages.retain(|name, _| has(name));
        let map = self.map(&seen, ask.by.as_ref()).await;
        self.draw(&seen, &map, ask).await
    }

    async fn draw(&self, seen: &Seen, map: &Map, ask: &Ask<'_>) -> Result<Drawn, String> {
        let cells = map.points.len();
        let title = ask.by.as_ref().map(|by| match by {
            CellMapSource::Column { name } | CellMapSource::Gene { name, .. } => name.as_str(),
        });
        let colour = match (&map.values, &ask.by) {
            (Values::One, _) | (_, None) => Colour::One(GROUPS[0].into()),
            (Values::Groups(codes, labels), Some(source)) => Colour::Groups {
                source,
                title: title.unwrap(),
                groups: labels
                    .iter()
                    .zip(GROUPS)
                    .filter(|(label, _)| !ask.hidden.contains(&label.as_str()))
                    .map(|(label, hex)| (label.as_str(), hex.to_string()))
                    .collect(),
                hidden: !ask.hidden.is_empty(),
                missing: codes.contains(&-1).then(|| MISSING.into()),
            },
            (Values::Numbers(values, low, high), Some(source)) => Colour::Numbers {
                source,
                title: title.unwrap(),
                scale: SCALE.map(|(at, c)| (at, c.into())).to_vec(),
                low: *low,
                high: *high,
                below: values.iter().any(|v| v < low),
                above: values.iter().any(|v| v > high),
                said: [format!("{low:.3}"), format!("{high:.3}")],
                missing: values
                    .iter()
                    .any(|v| v.is_nan())
                    .then(|| MISSING_NUMBER.into()),
            },
        };
        let listed = ask.picked.as_ref().map(|p| Listed::new(&seen.names, p));
        let shown = code(&Figure {
            kind: seen.kind,
            object: &seen.object,
            cells: cells as u64,
            place: &seen.place,
            on: "UMAP",
            unplaced: map.points.iter().any(|p| p[0].is_nan()),
            colour,
            part: ask.part,
            shape: 0.8,
            dot: 2.5,
            alpha: 0.9,
            names: if ask.names {
                vec![("CD4 T", [-0.5, 0.25]), ("B \"cells\"", [0.75, -0.125])]
            } else {
                Vec::new()
            },
            picked: listed.as_ref().map(|cells| Picked {
                cells,
                file: "cell_map_cells.txt",
            }),
            function: "cell_map",
        });
        let python = seen.kind == CellMapObject::AnnData;
        let file = listed.filter(Listed::needs_file).map(|l| CellMapPickFile {
            path: format!("{}/cell_map_cells.txt", seen.object.folder),
            cells: ask.picked.as_ref().unwrap().to_base64(),
            lines: l.lines(),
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
                    name: if python { "cell_map" } else { "" }.into(),
                    column: false,
                    replace: false,
                    file,
                    values: map.seen.clone(),
                },
            })
            .await;
        match run {
            Ok(run) => Ok(Drawn {
                run,
                code: shown,
                dots: dots(map, ask),
            }),
            Err(ClientError::Remote(message)) => Err(message),
            Err(other) => panic!("{other:?}"),
        }
    }

    /// Draws, waits for the one plot, and compares its dots with the map's.
    async fn compare(&mut self, ask: &Ask<'_>, folder: &Path) -> Drawn {
        let drawn = self.figure(ask).await.unwrap();
        let (mut plots, mut said) = (0, String::new());
        let done = loop {
            let event = self.client.next_event().await.expect("daemon disconnected");
            if event.run.as_deref() != Some(&drawn.run.run) {
                continue;
            }
            assert_ne!(event.msg_type, "error", "{}\n{}", event.content, drawn.code);
            if event.msg_type == "stream" {
                // A warning may come in pieces.
                said.push_str(event.content["text"].as_str().unwrap());
            }
            plots += u32::from(event.msg_type == "display_data");
            if event.msg_type == EVENT_RUN_FINISHED {
                break event;
            }
        };
        let done: RunFinished = serde_json::from_value(done.content).unwrap();
        assert_eq!((done.status.as_str(), plots), ("ok", 1), "{}", drawn.code);
        // Nothing, or the one thing Seurat says of an assay without some of
        // the cells; IRkernel puts it in quotes.
        let lines = said.lines().map(|line| line.trim_matches([' ', '“', '”']));
        let known = match lines.collect::<Vec<_>>()[..] {
            [] => true,
            ["Warning message:", what] => {
                what.starts_with("Removing ")
                    && what.ends_with(" cells missing data for vars requested")
            }
            _ => false,
        };
        assert!(known, "said {said:?}\n{}", drawn.code);
        let _ = std::fs::remove_file(folder.join("cell_map_cells.txt"));
        let own = self.own_dots(ask, folder).await;
        assert_eq!(own.len(), drawn.dots.len(), "{}", drawn.code);
        for (i, (own, map)) in own.iter().zip(&drawn.dots).enumerate() {
            let near = (0..3).all(|k| (own.colour[k] - map.colour[k]).abs() <= 3.0);
            assert!(
                own.at == map.at && own.picked == map.picked && near,
                "dot {i} is {own:?}, on the map {map:?}\n{}",
                drawn.code
            );
        }
        self.assert_saves(&drawn, ask, folder).await;
        drawn
    }

    /// Saved from the plot window as a PDF, the figure has its dots as a
    /// picture and its words as text.
    async fn assert_saves(&self, drawn: &Drawn, ask: &Ask<'_>, folder: &Path) {
        let plots = self
            .client
            .session_plots(&self.session, None)
            .await
            .unwrap()
            .plots;
        let plot = plots
            .iter()
            .find(|p| p.run == drawn.run.run)
            .expect("the run's plot");
        let image = plot.data.as_object().and_then(|data| {
            data.values()
                .find_map(|v| v[BLOB_KEY].as_str().map(str::to_string))
        });
        let file = folder.join("figure.pdf");
        let _: Value = self
            .client
            .call(Call::RedrawPlot {
                session: self.session.clone(),
                run: plot.run.clone(),
                image,
                index: 0,
                file: Some(file.to_str().unwrap().into()),
                format: "pdf".into(),
                width: 89.0 / 25.4,
                height: 2.8,
                dpi: 300,
                rasterize: false,
                show: false,
            })
            .await
            .unwrap();
        let bytes = std::fs::read(&file).unwrap();
        let has = |what: &[u8]| bytes.windows(what.len()).any(|w| w == what);
        let shapes = ask.without.contains(&"scattermore");
        assert_eq!(has(b"/Image"), !shapes, "{}", drawn.code);
        assert!(has(b"/Font") && bytes.len() < 1_000_000, "{}", bytes.len());
        // A Mac's Helvetica and matplotlib's own font have empty boxes for
        // Chinese names.
        let chinese = ask.by.as_ref() == column("celltype_zh").as_ref();
        if cfg!(target_os = "macos") && chinese {
            assert!(has(b"ArialUnicodeMS"), "{}", drawn.code);
        }
        std::fs::remove_file(&file).unwrap();
    }

    /// The dots of the plot drawn last, as the plot itself has them. A cell
    /// that isn't picked has the colour it fades from.
    async fn own_dots(&mut self, ask: &Ask<'_>, folder: &Path) -> Vec<Dot> {
        let file = folder.join("dots.tsv");
        let python = ask.embedding.starts_with("X_");
        self.run(&if python {
            format!(
                r#"import IPython.core.pylabtools as _tools
_dots = list(_tools._sandhill_figures.values())[-1].axes[0].collections[0]
_at = _dots.get_offsets().filled(np.nan).astype("float32")
_is = np.broadcast_to(_dots.get_facecolors()[:, :3] * 255, (len(_at), 3))
_is = _is[np.isfinite(_at[:, 0])]; _at = _at[np.isfinite(_at[:, 0])]
assert _dots.get_rasterized() and set(_dots.get_facecolors()[:, 3]) == {{0.9}}
# At a journal's column and a page's width, nothing spills over the edge.
for _w, _h in (3.5, 2.8), (7.2, 5), (7, 5.5):
    _dots.figure.set_size_inches(_w, _h)
    _dots.figure.savefig(__import__("io").BytesIO())
    _b = _dots.figure.get_tightbbox()
    assert _b.x0 > -.02 and _b.y0 > -.02 and _b.x1 < _w + .02 and _b.y1 < _h + .02, (_w, _b)
# Nor is a name with dollar signs set as a formula.
from matplotlib.text import Text as _Text
for _t in _dots.figure.findobj(_Text):
    assert _t.get_text().count("$") == _t.get_text().count(r"\$"), _t
with open({file:?}, "w") as _to:
    for _p, _c in zip(_at.tolist(), _is.tolist()):
        print(*map(repr, _p + _c), file=_to)"#
            )
        } else {
            format!(
                r#"local({{
  p <- ggplot2::last_plot()
  dots <- Filter(function(i) any(grepl("Point|Scattermore", class(p$layers[[i]]$geom))), seq_along(p$layers))
  is <- do.call(rbind, lapply(dots, function(i) {{
    d <- ggplot2::layer_data(p, i)
    stopifnot(all(d$alpha == 0.9))
    data.frame(d$x, d$y, t(grDevices::col2rgb(d$colour)), i)
  }}))
  f32 <- function(v) readBin(writeBin(as.double(v), raw(), size = 4L), "double", length(v), size = 4L)
  is[[1L]] <- f32(is[[1L]]); is[[2L]] <- f32(is[[2L]])
  writeLines(do.call(sprintf, c("%.9g %.9g %d %d %d %d", is)), {file:?})
}})"#
            )
        })
        .await;
        let text = std::fs::read_to_string(&file).unwrap();
        let lines: Vec<Vec<f64>> = text
            .lines()
            .map(|l| l.split(' ').map(|v| v.parse().unwrap()).collect())
            .collect();
        let last = lines.last().map_or(0.0, |l| *l.last().unwrap());
        let whole = ask.picked.is_none();
        let picked = ask.picked.as_ref().map_or(0, |p| p.len() as usize);
        let count = lines.len();
        let dot = |(i, l): (usize, &Vec<f64>)| {
            let on = if python {
                i >= count - picked
            } else {
                l[5] == last
            };
            let mut colour = [l[2], l[3], l[4]];
            // Python mixes the paper into the colour itself.
            if python && !on && !whole {
                colour = colour.map(|c| (c - 0.8 * 255.0) / 0.2);
            }
            Dot {
                at: [l[0] as f32, l[1] as f32],
                colour,
                picked: on || whole,
            }
        };
        lines.iter().enumerate().map(dot).collect()
    }
}

struct Drawn {
    run: RunStarted,
    code: String,
    dots: Vec<Dot>,
}

/// The dots a map draws of what it was sent: in the mixed order, more of a
/// number on top, the cells picked above all others.
fn dots(map: &Map, ask: &Ask<'_>) -> Vec<Dot> {
    let mut order = mixed(map.points.len());
    if let Values::Numbers(values, ..) = &map.values {
        let key = |i: &u32| {
            let v = values[*i as usize];
            if v.is_nan() { f64::NEG_INFINITY } else { v }
        };
        order.sort_by(|a, b| key(a).partial_cmp(&key(b)).unwrap());
    }
    let picked = |i: u32| ask.picked.as_ref().is_none_or(|p| p.has(i as usize));
    let mut dots: Vec<Dot> = order
        .into_iter()
        .filter(|i| map.points[*i as usize][0].is_finite())
        .filter_map(|i| {
            let colour = match &map.values {
                Values::One => rgb(GROUPS[0]),
                Values::Groups(codes, labels) => match codes[i as usize] {
                    -1 => rgb(MISSING),
                    code if ask.hidden.contains(&labels[code as usize].as_str()) => return None,
                    code => rgb(GROUPS[code as usize]),
                },
                Values::Numbers(values, low, high) => {
                    let v = values[i as usize];
                    if v.is_nan() {
                        rgb(MISSING_NUMBER)
                    } else {
                        on_scale((v - low) / (high - low))
                    }
                }
            };
            Some(Dot {
                at: map.points[i as usize],
                colour,
                picked: picked(i),
            })
        })
        .collect();
    dots.sort_by_key(|dot| dot.picked);
    dots
}

/// 400 cells made up for these tests, with groups whose names need care,
/// values that are missing, and one cell far above the rest.
const PY_FIGURE: &str = r#"
import warnings; warnings.filterwarnings("ignore")
rng = np.random.default_rng(5)
n = 400
genes = ["CD3E", "MS4A1", "TBCE", "TBCE", "OR4F5"]
counts = rng.poisson(1.5, (n, 5)).astype("float32"); counts[7, 0] = 90; counts[:, 4] = 0
logged = np.log1p(counts)
adata = ad.AnnData(sparse.csr_matrix(logged), obs=pd.DataFrame(index=[f"PBMC-{i:03d}" for i in range(n)]), var=pd.DataFrame(index=genes[:2] + ["TBCE", "LINC", "OR4F5"]))
adata.layers["counts"] = counts
adata.obsm["X_umap"] = rng.normal(size=(n, 3)).astype("float64")
adata.obsm["X_sparse"] = sparse.csr_matrix(adata.obsm["X_umap"])
names = ["CD4 T", 'B "cells"', "", "\u03b3\u03b4 T", "$7^"]
adata.obs["group"] = pd.Categorical([names[i] for i in np.sort(rng.integers(0, 5, n))], categories=names)
adata.obs["some"] = adata.obs["group"].where(rng.random(n) > 0.1)
adata.obs["cluster"] = pd.Categorical(rng.integers(0, 4, n))
adata.obs["celltype_zh"] = pd.Categorical(np.array(["内皮细胞", "성유아세포", "CD4 → CD8"])[np.arange(n) * 3 // n])
adata.obs["cost $a$"] = adata.obs["cluster"].cat.rename_categories(["$1$", "2", "_3", "4"])
adata.obs["doublet"] = rng.random(n) > 0.8
adata.obs["score"] = pd.array(rng.normal(size=n), dtype="Float64")
adata.obs.loc[adata.obs_names[:9], "score"] = pd.NA
adata.raw = adata.copy()
adata.raw.var.index = genes
gone = adata.copy(); gone.obsm["X_umap"][3:6] = np.nan
"#;

#[tokio::test]
async fn a_figure_from_python_has_the_maps_own_dots() {
    let dir = common::tempdir().unwrap();
    let work = common::tempdir().unwrap();
    let Some(mut kernel) = start_anndata(dir.path()).await else {
        return;
    };
    if !kernel.has_package("matplotlib").await {
        return;
    }
    kernel
        .run(&format!(
            "import os; os.chdir({:?})\n{PY_FIGURE}\nimport matplotlib.pyplot as _plt\n_plt.plot([1]); _plt.show()\nimport matplotlib\n_was = dict(matplotlib.rcParams)\n\
             np.random.seed(3); _state = np.random.get_state()[1].copy()",
            work.path()
        ))
        .await;
    let before = kernel.variables().await;
    let (raw, x) = (CellMapMatrix::Raw, CellMapMatrix::X);
    let layer = CellMapMatrix::Layer {
        name: "counts".into(),
    };
    let of = |by| Ask::of("adata", "X_umap", by);
    let few = CellSet::of(400, |i| i % 31 == 4);
    let many = CellSet::of(400, |i| i % 3 == 1);
    for ask in [
        of(None),
        of(column("group")),
        of(column("some")),
        of(column("cluster")),
        of(column("cost $a$")),
        of(column("doublet")),
        Ask {
            names: true,
            ..of(column("celltype_zh"))
        },
        of(column("score")),
        of(gene("CD3E", None, raw.clone())),
        of(gene("TBCE", Some(2), raw.clone())),
        of(gene("MS4A1", None, x)),
        of(gene("CD3E", None, layer)),
        Ask {
            hidden: &["CD4 T", ""],
            part: Some([-1.0, 1.5, -0.75, 1.0]),
            names: true,
            ..of(column("some"))
        },
        Ask {
            picked: Some(few.clone()),
            ..of(column("some"))
        },
        Ask {
            picked: Some(many.clone()),
            names: true,
            ..of(gene("CD3E", None, raw))
        },
        Ask {
            picked: Some(many),
            ..of(None)
        },
        Ask::of("gone", "X_umap", column("score")),
        Ask::of("adata", "X_sparse", column("group")),
    ] {
        let drawn = kernel.compare(&ask, work.path()).await;
        assert!(
            drawn.code.lines().all(|l| l.chars().count() <= 100),
            "{}",
            drawn.code
        );
    }
    kernel
        .run(
            "assert dict(matplotlib.rcParams) == _was\n\
             assert np.array_equal(_state, np.random.get_state()[1])\n\
             assert _plt.get_fignums() == []",
        )
        .await;
    assert_eq!(kernel.variables().await, before);
    // What the picked cells were read from is not left where another run
    // would find it, and the map's own files are gone.
    assert_no_map_files(dir.path());
}

const R_FIGURE: &str = r#"
set.seed(5)
n <- 400
genes <- c("CD3E", "MS4A1", "TBCE", "HLA-DRA", "OR4F5")
cells <- sprintf("PBMC-%03d", seq_len(n))
counts <- matrix(rpois(5 * n, 1.5), 5, dimnames = list(genes, cells))
counts["CD3E", 8] <- 90; counts["OR4F5", ] <- 0
pos <- matrix(rnorm(3 * n), n, dimnames = list(cells, paste0("UMAP_", 1:3)))
names <- c("CD4 T", "B \"cells\"", "", "\u03b3\u03b4 T", "7")
group <- factor(sort(sample(names, n, TRUE)), names)
some <- group; some[runif(n) < 0.1] <- NA
score <- rnorm(n); score[1:9] <- NA; score[10] <- Inf
celltype_zh <- factor(sort(sample(c("内皮细胞", "성유아세포", "CD4 → CD8"), n, TRUE)))
"#;

async fn no_leftovers_in_r(kernel: &mut Kernel) {
    kernel
        .run(
            r#".is <- list(search = search(), seed = .Random.seed, options = options(), devices = list(open = length(grDevices::dev.list())))
local(for (i in names(.was)) {
  # IRkernel sets this one for each run.
  if (i == "options") .was[[i]]$try.outFile <- .is[[i]]$try.outFile <- NULL
  same <- function(n) identical(unlist(.was[[i]][n]), unlist(.is[[i]][n]))
  if (!identical(.was[[i]], .is[[i]]))
    stop("the figure changed ", i, ": ", toString(Filter(Negate(same), union(names(.was[[i]]), names(.is[[i]])))))
})"#,
        )
        .await;
}

const R_BEFORE: &str = "\n.was <- NULL; invisible(loadNamespace('ggplot2')); invisible(loadNamespace('ggrastr'))\n\
    print(ggplot2::ggplot()); .was <- list(search = search(), seed = .Random.seed, options = options(), devices = list(open = length(grDevices::dev.list())))";

#[tokio::test]
async fn a_figure_from_seurat_has_the_maps_own_dots() {
    let dir = common::tempdir().unwrap();
    let work = common::tempdir().unwrap();
    let Some(mut kernel) = Kernel::start(dir.path(), &["ark", "ir", "irkernel"]).await else {
        return;
    };
    if !kernel.has_r("Seurat").await || !kernel.has_r("ggrastr").await {
        return;
    }
    kernel
        .run(&format!(
            r#"setwd({:?}); suppressPackageStartupMessages(library(SeuratObject))
{R_FIGURE}
seu <- CreateSeuratObject(as(counts, "CsparseMatrix"))
seu <- Seurat::NormalizeData(seu, verbose = FALSE)
seu <- Seurat::ScaleData(seu, features = c("CD3E", "TBCE"), verbose = FALSE)
seu$group <- group; seu$some <- some; seu$score <- score; seu$plain <- as.character(group)
seu$doublet <- score > 1 & !is.na(score); seu$celltype_zh <- celltype_zh
adt <- counts[c("CD3E", "MS4A1"), rev(cells)[1:250]] * 10
seu[["ADT"]] <- CreateAssay5Object(counts = adt, data = adt / 2)
# In another order than the object's, and without some of its cells.
seu[["umap"]] <- CreateDimReducObject(embeddings = pos[rev(cells), ], key = "UMAP_", assay = "RNA")
seu[["part"]] <- CreateDimReducObject(embeddings = pos[rev(cells)[1:300], ], key = "PART_", assay = "RNA")
split <- seu; split[["RNA"]] <- split(split[["RNA"]], f = rep(c("ctrl", "stim"), n / 2))
{R_BEFORE}"#,
            work.path()
        ))
        .await;
    let before = kernel.variables().await;
    let of = |by| Ask::of("seu", "umap", by);
    let few = CellSet::of(400, |i| i % 31 == 4);
    let many = CellSet::of(400, |i| i % 3 == 1);
    let data = seurat_layer("RNA", "data");
    for ask in [
        of(None),
        of(column("group")),
        of(column("some")),
        of(column("plain")),
        of(column("doublet")),
        of(column("score")),
        of(gene("CD3E", None, data.clone())),
        of(gene("HLA-DRA", None, seurat_layer("RNA", "counts"))),
        of(gene("TBCE", None, seurat_layer("RNA", "scale.data"))),
        of(gene("CD3E", None, seurat_layer("ADT", "data"))),
        Ask::of("split", "umap", gene("CD3E", None, data.clone())),
        Ask::of("seu", "part", column("group")),
        Ask {
            names: true,
            ..of(column("celltype_zh"))
        },
        Ask {
            hidden: &["CD4 T", ""],
            part: Some([-1.0, 1.5, -0.75, 1.0]),
            names: true,
            ..of(column("some"))
        },
        Ask {
            picked: Some(few),
            names: true,
            ..of(column("some"))
        },
        Ask {
            picked: Some(many.clone()),
            ..of(gene("CD3E", None, data.clone()))
        },
        Ask {
            without: &["ggrastr"],
            ..of(column("some"))
        },
        Ask {
            picked: Some(many),
            without: &["ggrastr"],
            ..of(gene("CD3E", None, data))
        },
        Ask {
            without: &["ggrastr", "scattermore"],
            ..of(column("group"))
        },
    ] {
        kernel.compare(&ask, work.path()).await;
    }
    no_leftovers_in_r(&mut kernel).await;
    assert_eq!(kernel.variables().await, before);
    assert_no_map_files(dir.path());
}

#[tokio::test]
async fn a_figure_from_a_single_cell_experiment_has_the_maps_own_dots() {
    let dir = common::tempdir().unwrap();
    let work = common::tempdir().unwrap();
    let Some(mut kernel) = Kernel::start(dir.path(), &["ark", "ir", "irkernel"]).await else {
        return;
    };
    if !kernel.has_r("SingleCellExperiment").await || !kernel.has_r("ggrastr").await {
        return;
    }
    kernel
        .run(&format!(
            r#"setwd({:?}); suppressPackageStartupMessages(library(SingleCellExperiment))
{R_FIGURE}
make <- function(names) {{
  colnames(counts) <- names; rownames(pos) <- names
  sce <- SingleCellExperiment(assays = list(counts = counts, logcounts = log2(counts + 1)), reducedDims = list(UMAP = pos))
  assay(sce, "delayed") <- DelayedArray::DelayedArray(counts) * 2
  sce$group <- group; sce$some <- some; sce$score <- score; sce$runs <- S4Vectors::Rle(group)
  sce
}}
sce <- make(cells)
twins <- sce; rownames(twins)[4] <- "TBCE"
both <- make(rep(cells[1:200], 2))
{R_BEFORE}"#,
            work.path()
        ))
        .await;
    let before = kernel.variables().await;
    let of = |by| Ask::of("sce", "UMAP", by);
    let few = CellSet::of(400, |i| i % 31 == 4);
    let many = CellSet::of(400, |i| i % 3 == 1);
    let logged = assay("logcounts");
    for ask in [
        of(None),
        of(column("group")),
        of(column("runs")),
        of(column("score")),
        of(gene("CD3E", None, logged.clone())),
        of(gene("CD3E", None, assay("delayed"))),
        Ask::of("twins", "UMAP", gene("TBCE", Some(2), logged.clone())),
        Ask {
            hidden: &["7"],
            ..of(column("some"))
        },
        Ask {
            picked: Some(many.clone()),
            ..of(column("some"))
        },
        Ask {
            picked: Some(few),
            ..Ask::of("both", "UMAP", gene("CD3E", None, logged.clone()))
        },
        Ask {
            picked: Some(many),
            ..Ask::of("both", "UMAP", gene("CD3E", None, logged))
        },
    ] {
        kernel.compare(&ask, work.path()).await;
    }
    no_leftovers_in_r(&mut kernel).await;
    assert_eq!(kernel.variables().await, before);
    assert_no_map_files(dir.path());
}

/// Nothing is drawn of an object that has other values, cells or places
/// than the map shows, whose session is busy, or over a name in use.
#[tokio::test]
async fn a_figure_of_a_changed_object_is_refused() {
    let dir = common::tempdir().unwrap();
    let work = common::tempdir().unwrap();
    let Some(mut kernel) = start_anndata(dir.path()).await else {
        return;
    };
    let folder = work.path().to_str().unwrap();
    kernel
        .run(&format!(
            "import os; os.chdir({folder:?})\n{PY_FIGURE}\nkept = adata.copy()"
        ))
        .await;
    let before = kernel.variables().await;
    let of = |by| Ask::of("adata", "X_umap", by);
    let raw = gene("CD3E", None, CellMapMatrix::Raw);
    let many = CellSet::of(400, |i| i % 3 == 1);
    for (change, ask, refused) in [
        (
            "adata.raw.X.data[:] = 1",
            of(raw.clone()),
            CELLMAP_RECOLOURED,
        ),
        ("adata.raw = None", of(raw), CELLMAP_RECOLOURED),
        (
            "adata.obs['group'] = adata.obs['group'].cat.rename_categories({'$7^': '8'})",
            of(column("group")),
            CELLMAP_RECOLOURED,
        ),
        (
            "adata.obs['group'] = adata.obs['group'].to_numpy()[::-1]",
            of(column("group")),
            CELLMAP_RECOLOURED,
        ),
        (
            "del adata.obs['group']",
            of(column("group")),
            CELLMAP_RECOLOURED,
        ),
        (
            "adata.obsm['X_umap'] = adata.obsm['X_umap'] + 1",
            of(column("group")),
            CELLMAP_CHANGED,
        ),
        (
            "adata = adata[::-1].copy()",
            Ask {
                picked: Some(many),
                ..of(None)
            },
            CELLMAP_CHANGED,
        ),
    ] {
        let seen = kernel.see(ask.path, ask.embedding).await;
        let map = kernel.map(&seen, ask.by.as_ref()).await;
        kernel.run(change).await;
        let drawn = kernel.draw(&seen, &map, &ask).await;
        assert_eq!(drawn.err().as_deref(), Some(refused), "{change}");
        kernel.run("adata = kept.copy()").await;
    }
    assert!(!work.path().join("cell_map_cells.txt").exists());
    // The names written on the map can be another column's.
    let ask = of(gene("CD3E", None, CellMapMatrix::Raw));
    let seen = kernel.see(ask.path, ask.embedding).await;
    let mut map = kernel.map(&seen, ask.by.as_ref()).await;
    let names = kernel.map(&seen, column("cluster").as_ref()).await.seen;
    map.seen.extend(names);
    kernel
        .run("adata.obs['cluster'] = adata.obs['cluster'].to_numpy()[::-1]")
        .await;
    let drawn = kernel.draw(&seen, &map, &ask).await;
    assert_eq!(drawn.err().as_deref(), Some(CELLMAP_RECOLOURED));
    kernel.run("adata = kept.copy()").await;
    // Another column's values may change: the figure doesn't show them.
    let ask = of(column("cluster"));
    let seen = kernel.see(ask.path, ask.embedding).await;
    let map = kernel.map(&seen, ask.by.as_ref()).await;
    kernel.run("cell_map = 'mine'").await;
    let used = kernel.draw(&seen, &map, &ask).await;
    assert_eq!(used.err().as_deref(), Some(CELLMAP_NAME_USED));
    kernel
        .run("assert cell_map == 'mine'; del cell_map; adata.obs['score'] = 1")
        .await;
    let run = kernel.execute("import time; time.sleep(3)").await;
    let busy = kernel.draw(&seen, &map, &ask).await;
    assert_eq!(busy.err().as_deref(), Some(CELLMAP_BUSY));
    kernel.event(&run, EVENT_RUN_FINISHED).await;
    assert_eq!(kernel.variables().await, before);
    let drawn = kernel.draw(&seen, &map, &ask).await;
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    assert_no_map_files(dir.path());
}
