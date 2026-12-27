//! How wide the data explorer's columns are: as wide as their titles and
//! what the first rows read hold, measured as they are drawn. A table may
//! have millions of rows and thousands of columns, so only a few texts of
//! each column are measured ([`Sample`](look::columns::Sample)).

use std::borrow::Cow;

use look::columns::{Face, Letters, letters};
use nsh_base::DataTableAlign;

use super::*;

/// The row names' column, among the grid's keys.
pub(super) const ROW_NAMES: &str = "_index";
/// How wide words may make a column by themselves (at the usual text size);
/// numbers and titles always have the room they need.
const WORDS: f32 = 320.0;

/// The cells' text (`ui::grid_classes` and the grid's own size).
fn cells() -> Face {
    Face::sized(look::label()).digits()
}

/// What a cell has on both sides of its text.
fn around() -> f32 {
    2.0 * look::GAP_6
}

/// What titles need, as `ui::pane` draws them.
struct Titles {
    letters: Letters,
    /// The arrow of a sort and the ⋮. The arrow's room is always kept, so
    /// that sorting moves nothing.
    beside: f32,
}

fn titles() -> Titles {
    let arrow = look::columns::words();
    Titles {
        letters: Face::sized(look::label()).weight(500).letters(),
        beside: arrow.width("↓").max(arrow.width("↑"))
            + look::tab_track()
            + 2.0 * (look::GAP_2 + look::GAP_4),
    }
}

impl Titles {
    /// Measured once the column is `read`; thousands of others are waiting.
    fn width(&self, title: &str, read: bool) -> f32 {
        let letters = &self.letters;
        self.beside
            + if read {
                letters.room(title)
            } else {
                letters.width(title)
            }
    }
}

fn words_of(value: &Value) -> Cow<'_, str> {
    match value {
        Value::String(s) => Cow::Borrowed(s),
        other => Cow::Owned(cell_text(other)),
    }
}

impl Table {
    /// The block that came is shown, its columns as wide as it needs.
    pub(super) fn show(&self, page: Buffered) {
        let columns: Vec<_> = (page.columns.iter().copied().map(Some))
            .chain([None])
            .collect();
        if !(columns.iter()).any(|c| self.0.sample.borrow().wants(c)) {
            // Scrolled down: most blocks come this way.
            self.0.page.set(Some(page));
            return;
        }
        self.measuring(&columns, |sample| {
            for (at, col) in page.columns.iter().enumerate() {
                let texts = page.values.iter().filter_map(|row| row.get(at));
                sample.read(cells(), Some(*col), texts.map(words_of));
            }
            let names = page.labels.iter().map(|name| Cow::Borrowed(name.as_str()));
            // Rows without names are numbered up to the last.
            let numbered = page
                .labels
                .first()
                .is_some_and(|l| l.parse::<u64>().is_ok());
            let last = numbered.then(|| self.0.shape.get_untracked().1.to_string());
            sample.read(cells(), None, names.chain(last.map(Cow::Owned)));
            sample.read_all();
        });
        self.0.page.set(Some(page));
    }

    /// A column's least and greatest numbers, which its summary brings,
    /// are among the widest: the first rows may hold neither.
    pub(super) fn measure_ends(&self, summaries: &[ColumnSummary]) {
        let columns: Vec<_> = summaries.iter().map(|c| Some(c.column)).collect();
        self.measuring(&columns, |sample| {
            for summary in summaries {
                let ends = [summary.min, summary.max].into_iter().flatten();
                let said = ends.map(|n| {
                    let said = Value::from(n).to_string();
                    let whole = said.strip_suffix(".0").map(str::to_string);
                    Cow::Owned(whole.unwrap_or(said))
                });
                sample.add(cells(), Some(summary.column), said);
            }
        });
    }

    /// `read` adds to the sample; the grid has its columns again only when
    /// that changed one of `columns`.
    fn measuring(
        &self,
        columns: &[Option<u32>],
        read: impl FnOnce(&mut look::columns::Sample<Option<u32>>),
    ) {
        let s = &self.0;
        let widths = || -> Vec<f32> {
            untracked(|| {
                let titles = titles();
                columns.iter().map(|c| self.width(*c, &titles)).collect()
            })
        };
        let before = widths();
        read(&mut s.sample.borrow_mut());
        if widths() != before {
            s.measured.update(|n| *n += 1);
        }
    }

    /// How wide a column is until it is dragged; `None` is the row names'.
    fn width(&self, column: Option<u32>, titles: &Titles) -> f32 {
        let s = &self.0;
        let widest = s.sample.borrow().widest(cells(), &column);
        let (read, widest) = (widest.is_some(), widest.unwrap_or_default());
        let Some(col) = column else {
            // Room for a million rows' numbers.
            let least = cells().width("1000000");
            return (widest.min(letters(WORDS)).max(least) + around()).ceil();
        };
        s.columns.with(|all| {
            let Some(source) = all.get(col as usize) else {
                return 0.0;
            };
            let most = match source.kind.as_str() {
                "number" => f32::MAX,
                _ => letters(WORDS),
            };
            (widest.min(most) + around())
                .max(titles.width(&source.name, read))
                .max(letters(64.0))
                .ceil()
        })
    }

    /// The grid's columns, `#` first.
    pub(super) fn make_columns(&self) -> Vec<DataTableColumn> {
        let s = &self.0;
        s.measured.get();
        let dragged = s.dragged.borrow();
        let titles = titles();
        let plain = Face::sized(look::label()).letters();
        let mut index = DataTableColumn::default();
        index.key = ROW_NAMES.into();
        index.title = Some("#".into());
        index.width = Some(px(dragged
            .row_names
            .unwrap_or_else(|| self.width(None, &titles))));
        // What a double click on the edge leaves around the text, which nsh
        // measures with narrow 1s.
        let ones = "1".repeat(10);
        let narrower = cells().width(&ones) - plain.width(&ones);
        index.fit_padding = Some(px(around() + narrower.max(0.0)));
        // Row names can be part of a block (Q607, 2026-12-04).
        index.selectable = Some(true);
        index.fixed = true.into();
        index.align = DataTableAlign::End;
        let mut result = vec![index];
        let ordered = self.shown_columns(true);
        s.columns.with(|cols| {
            s.view.with(|view| {
                for col in ordered {
                    let source = &cols[col as usize];
                    let mut spec = DataTableColumn::default();
                    spec.key = col.to_string().into();
                    spec.title = Some(source.name.clone().into());
                    spec.fixed = view.pinned.contains(&col).into();
                    let width = dragged.columns.get(&col).copied();
                    spec.width = Some(px(width.unwrap_or_else(|| self.width(Some(col), &titles))));
                    let beside = titles.width(&source.name, false) - plain.width(&source.name);
                    spec.fit_padding = Some(px(beside.max(around())));
                    spec.align = if source.kind == "number" {
                        DataTableAlign::End
                    } else {
                        DataTableAlign::Start
                    };
                    result.push(spec);
                }
            })
        });
        result
    }

    /// Each column dragged goes back to the width Sandhill gives it. The
    /// grid keeps a drag until it is told otherwise.
    pub(super) fn forget_dragged(&self) {
        let dragged = self.0.dragged.take();
        let Some(grid) = self.0.grid.api::<nsh_base::DataTableApi>() else {
            return;
        };
        for column in untracked(|| self.make_columns()) {
            let was_dragged = match column.key.parse() {
                Ok(col) => dragged.columns.contains_key(&col),
                Err(_) => dragged.row_names.is_some(),
            };
            if was_dragged && let Some(width) = column.width {
                grid.set_column_width(column.key.to_string(), width);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use nsh_core::geometry::{point, size};
    use nsh_core::platform::Os;
    use nsh_engine::EngineConfig;
    use nsh_testing::Headless;
    use serde_json::json;

    use super::*;

    /// Titles over narrow cells, cells under short titles, and a number
    /// with all its digits.
    const COLUMNS: [(&str, &str); 7] = [
        ("gene", "text"),
        ("padj", "number"),
        ("Median genes per cell", "number"),
        ("n", "number"),
        ("p", "number"),
        ("condition", "text"),
        ("treatment", "text"),
    ];

    fn row(at: u32) -> (String, Vec<Value>) {
        let values = vec![
            json!("MIR1302-2HG"),
            json!(0.300_000_000_000_000_04),
            json!(at),
            json!(at * 1000),
            json!(1.27e-24),
            json!("LNCaP_shTP53_R1881_24h_rep1"),
            json!("dexamethasone"),
        ];
        (format!("AAACCTGAGAAACC{:02}-1", at % 100), values)
    }

    /// As many rows as the grid shows, changed by `with`.
    fn block(with: impl Fn(&mut (String, Vec<Value>))) -> Buffered {
        let mut rows: Vec<_> = (0..40).map(row).collect();
        rows.iter_mut().for_each(with);
        let (labels, values) = rows.into_iter().unzip();
        buffered(0, (0..COLUMNS.len() as u32).collect(), labels, values)
    }

    fn wider(row: &mut (String, Vec<Value>)) {
        row.0 = "AAACCTGAGAAACCTG-1_LNCaP".into();
        row.1[3] = json!(1.234_567_890_123_456_7);
    }

    fn summary(column: u32, min: Option<f64>) -> ColumnSummary {
        ColumnSummary {
            column,
            missing: 0,
            distinct: None,
            min,
            max: min.map(|_| 5.0),
            mean: None,
            median: None,
            histogram: Vec::new(),
            top: Vec::new(),
            levels: Vec::new(),
        }
    }

    #[component]
    fn Pane() -> impl IntoElement {
        let wb = Workbench::new("local".into());
        let at = vec!["cells".to_string()];
        let table = Table::new(1, "r".into(), at, None, "r:cells".into());
        let s = &table.0;
        let columns = COLUMNS.map(|(name, kind)| TableColumn {
            name: name.into(),
            kind: kind.into(),
            kind_detail: String::new(),
        });
        s.columns.set(columns.to_vec());
        s.shape.set((2_000_000, 2_000_000));
        // As a table opens: its first column, a summary of each, the rest.
        let mut first = block(|_| {});
        first.columns.truncate(1);
        table.show(first);
        let all = 0..COLUMNS.len() as u32;
        table.measure_ends(&all.map(|c| summary(c, None)).collect::<Vec<_>>());
        table.show(block(|_| {}));
        let button = |id: &str, press: fn(&Table)| {
            let table = table.clone();
            let button = view().w(px(20.0)).h(px(20.0)).test_id(id);
            button.on_press(move || press(&table))
        };
        view()
            .child(
                view()
                    .w(px(1700.0))
                    .h(px(400.0))
                    .child(ui::pane(&wb, &table, signal(None))),
            )
            .child(button("forget", Table::forget_dragged))
            .child(button("scrolled", |table| {
                table.show(block(wider));
            }))
            .child(button("sorted", |table| {
                table.0.sample.borrow_mut().other_rows();
                table.show(block(wider));
            }))
            .child(button("summary", |table| {
                table.measure_ends(&[summary(3, Some(-1_234_567_890_123.0))]);
            }))
    }

    fn config() -> EngineConfig {
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<Pane>());
        config.environment.os = Os::MacOs;
        config.viewport = size(px(1700.0), px(500.0));
        // Two clicks are a double one by this clock, however slow the Mac.
        config.clock = nsh_core::time::Clock::manual(std::time::SystemTime::UNIX_EPOCH);
        config
    }

    fn started() -> Headless {
        let engine = nsh_platform_macos::CoreTextEngine::default;
        let mut app = Headless::start_with_text_engine(config(), engine).unwrap();
        app.wait_for("text:n").unwrap();
        app
    }

    /// Where the columns end.
    fn edges(app: &Headless) -> Vec<f32> {
        let keys = (0..COLUMNS.len()).map(|at| at.to_string());
        ([ROW_NAMES.to_string()].into_iter().chain(keys))
            .map(|key| {
                let handle = app.screen().layout(&format!("id:resize:{key}"));
                handle.unwrap().unwrap().bounds.origin.x.0
            })
            .collect()
    }

    /// Row names, titles and numbers (Juanjose, 2026-12-26): a barcode had
    /// half the room it needs, and a column's was counted in letters.
    #[test]
    fn the_grid_cuts_nothing_at_any_size() {
        crate::quick::guided::whole_tables::nothing_cut(&["id:data-grid"], config);
    }

    /// Rows that are scrolled to move no column, whatever they hold. A sort
    /// may widen one, and so may the greatest number, which its summary has.
    #[test]
    fn columns_stay_while_the_table_scrolls() {
        let mut app = started();
        let first = edges(&app);
        app.press("id:scrolled").unwrap();
        app.wait_for("text:AAACCTGAGAAACCTG-1_LNCaP >> nth=0")
            .unwrap();
        assert_eq!(edges(&app), first);
        app.press("id:sorted").unwrap();
        let sorted = edges(&app);
        assert!(sorted[0] > first[0], "longer row names");
        assert!(
            sorted[4] - sorted[3] > first[4] - first[3],
            "longer numbers"
        );
        assert_eq!(sorted[3] - sorted[2], first[3] - first[2]);
        let mut app = started();
        app.press("id:summary").unwrap();
        let summed = edges(&app);
        assert_eq!(summed[..4], first[..4]);
        assert!(summed[4] > first[4], "-1234567890123 is in some row");
    }

    /// nsh 0.11 ends a drag when it is given the columns again, and each
    /// step of one gave it them: an edge went ten points and stopped. The
    /// row names' edge drags too.
    #[test]
    fn an_edge_drags_all_the_way_and_stays() {
        let mut app = started();
        let first = edges(&app);
        for key in [ROW_NAMES, "1"] {
            let handle = format!("id:resize:{key}");
            app.drag(&handle, point(px(120.0), px(0.0)), Default::default())
                .unwrap();
        }
        let dragged = edges(&app);
        assert_eq!(dragged[0] - first[0], 120.0);
        assert_eq!(dragged[2] - first[2], 240.0);
        // Longer names and numbers don't take a drag back.
        app.press("id:sorted").unwrap();
        assert_eq!(edges(&app)[..3], dragged[..3]);
        // A double click on an edge gives back the room that is needed.
        let handle = "id:resize:2";
        app.drag(handle, point(px(-60.0), px(0.0)), Default::default())
            .unwrap();
        for _ in 0..2 {
            app.drag(handle, Default::default(), Default::default())
                .unwrap();
        }
        let fitted = edges(&app);
        assert!(fitted[3] - fitted[2] >= first[3] - first[2] - 1.0);
        // Reset View's part of it.
        app.press("id:forget").unwrap();
        let reset = edges(&app);
        assert!(reset[0] > first[0] && reset[0] < dragged[0]);
        assert_eq!(reset[2] - reset[1], first[2] - first[1]);
    }
}
