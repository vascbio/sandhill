//! The Data Explorer against real kernels: a table's rows, filtered and
//! sorted in the kernel, its column summaries, and exporting it as CSV.
//! Each test skips (and says so) when its kernel, or pandas, isn't
//! installed.

use crate::common;

use common::daemon::{TestDaemon, have_kernel, run};

use std::time::Duration;

use sandhill_proto::client::Client;
use sandhill_proto::{
    Call, CellMapMatrix, CellMapSource, CellMapValues, EVENT_RUN_FINISHED, RunStarted, TableCopy,
    TableCopyLabels, TableFilter, TableRows, TableSort, TableSummary, skips,
};
use serde_json::{Value, json};

const TIMEOUT: Duration = Duration::from_secs(90);

async fn rows(
    client: &Client,
    session: &str,
    path: &[&str],
    offset: u64,
    sort: &[TableSort],
    filters: &[TableFilter],
) -> TableRows {
    let path: Vec<String> = path.iter().map(|s| s.to_string()).collect();
    tokio::time::timeout(
        TIMEOUT,
        client.table_rows(session, &path, offset, None, sort, filters, ""),
    )
    .await
    .expect("reading the table timed out")
    .unwrap_or_else(|e| panic!("reading {path:?} failed: {e}"))
}

fn filter(column: u32, op: &str, values: &[&str]) -> TableFilter {
    TableFilter {
        column,
        op: op.into(),
        values: values.iter().map(|s| s.to_string()).collect(),
    }
}

fn column(rows: &TableRows, i: usize) -> Vec<Value> {
    rows.values.iter().map(|r| r[i].clone()).collect()
}

/// A small human differential-expression table. Run the exact expression
/// the app copies, and compare its rows with the kernel's filter result.
async fn check_numeric_tails(client: &mut Client, session: &str, r: bool) {
    let source = if r {
        "genes <- c('CRISPLD2', 'FKBP5', 'CXCL8', 'IL6', 'HPRT1', 'TSC22D3', 'ZBTB16', 'DUSP1')
res <- data.frame(gene = genes, log2FoldChange = c(-2, -1, -0.75, -0.5, 0, 1, 1.4, NA), row.names = genes)
res_matrix <- as.matrix(res['log2FoldChange'])"
    } else {
        "genes = ['CRISPLD2', 'FKBP5', 'CXCL8', 'IL6', 'HPRT1', 'TSC22D3', 'ZBTB16', 'DUSP1']
res = pd.DataFrame({'gene': genes, 'log2FoldChange': pd.array([-2, -1, -0.75, -0.5, 0, 1, 1.4, None], dtype='Float64')}, index=genes)
res_matrix = res[['log2FoldChange']].to_numpy(dtype='float64', na_value=np.nan)"
    };
    run(client, session, source, None, None).await;
    let whole = rows(client, session, &["res"], 0, &[], &[]).await;
    let cases = [
        (
            vec![filter(1, TableFilter::NOT_BETWEEN, &["-0.5", "1"])],
            vec!["CRISPLD2", "FKBP5", "CXCL8", "ZBTB16"],
        ),
        (
            vec![filter(1, TableFilter::ABS_GREATER, &["1"])],
            vec!["CRISPLD2", "ZBTB16"],
        ),
        (
            vec![
                filter(1, TableFilter::ABS_GREATER, &["1"]),
                filter(0, "!=", &["CRISPLD2"]),
            ],
            vec!["ZBTB16"],
        ),
    ];
    for (i, (filters, labels)) in cases.into_iter().enumerate() {
        let kept = rows(client, session, &["res"], 0, &[], &filters).await;
        assert_eq!(kept.labels, labels);
        let code = sandhill_daemon::tables::filters_as_code(
            r,
            &whole.code,
            whole.matrix,
            &whole.columns,
            &filters,
        )
        .unwrap();
        let name = format!("copied_{i}");
        run(client, session, &format!("{name} = {code}"), None, None).await;
        let copied = rows(client, session, &[&name], 0, &[], &[]).await;
        assert_eq!(copied.labels, kept.labels);
        assert_eq!(copied.values, kept.values);
    }

    let limits = [filter(0, TableFilter::NOT_BETWEEN, &["-0.5", "1"])];
    let matrix = rows(client, session, &["res_matrix"], 0, &[], &[]).await;
    assert!(matrix.matrix);
    let kept = rows(client, session, &["res_matrix"], 0, &[], &limits).await;
    let code = sandhill_daemon::tables::filters_as_code(
        r,
        &matrix.code,
        matrix.matrix,
        &matrix.columns,
        &limits,
    )
    .unwrap();
    run(
        client,
        session,
        &format!("copied_matrix = {code}"),
        None,
        None,
    )
    .await;
    let copied = rows(client, session, &["copied_matrix"], 0, &[], &[]).await;
    assert_eq!(copied.labels, kept.labels);
    assert_eq!(copied.values, kept.values);

    for op in [TableFilter::NOT_BETWEEN, TableFilter::ABS_GREATER] {
        let error = client
            .table_rows(
                session,
                &["res".into()],
                0,
                None,
                &[],
                &[filter(0, op, &["1"])],
                "",
            )
            .await
            .unwrap_err();
        assert!(
            error.to_string().contains("needs a number column"),
            "{error}"
        );
    }

    if !r {
        run(
            client,
            session,
            "integer_scores = pd.DataFrame({'score': pd.array([-(2**63), -1, None], dtype='Int64')})",
            None,
            None,
        )
        .await;
        let filters = [filter(0, TableFilter::ABS_GREATER, &["1"])];
        let kept = rows(client, session, &["integer_scores"], 0, &[], &filters).await;
        assert_eq!(kept.values, [[json!(i64::MIN)]]);
    }
}

/// The same table in either language, and what both must show of it:
/// `text` is what the text column's type may be called, `types` the rest.
async fn check_meta(client: &Client, session: &str, code: &str, text: &[&str], types: [&str; 3]) {
    let all = rows(client, session, &["meta"], 0, &[], &[]).await;
    assert_eq!((all.total, all.rows, all.width), (5, 5, 4));
    assert_eq!(all.code, code);
    assert!(!all.matrix);
    let names: Vec<&str> = all.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["cell", "cluster", "n_genes", "pct"]);
    let kinds: Vec<&str> = all.columns.iter().map(|c| c.kind.as_str()).collect();
    assert_eq!(kinds, ["text", "category", "number", "number"]);
    let detail: Vec<&str> = all.columns.iter().map(|c| c.kind_detail.as_str()).collect();
    assert!(text.contains(&detail[0]), "{detail:?}");
    assert_eq!(detail[1..], types);
    assert_eq!(
        all.labels,
        ["AAAC-1", "AAAC-2", "AAAC-3", "AAAC-4", "AAAC-5"]
    );
    assert_eq!(
        column(&all, 2),
        [json!(812), json!(1043), json!(655), Value::Null, json!(990)]
    );
    assert_eq!(
        all.values[1],
        [json!("b\tB"), json!("1"), json!(1043), json!(4.25)]
    );

    // pct < 5 and cluster in 0, 1; most genes first.
    let filters = [filter(3, "<", &["5"]), filter(1, "in", &["0", "1"])];
    let sort = [TableSort {
        column: 2,
        descending: true,
    }];
    let kept = rows(client, session, &["meta"], 0, &sort, &filters).await;
    assert_eq!((kept.total, kept.rows), (5, 3));
    assert_eq!(kept.labels, ["AAAC-2", "AAAC-1", "AAAC-3"]);
    let page = rows(client, session, &["meta"], 1, &sort, &filters).await;
    assert_eq!(page.labels, ["AAAC-1", "AAAC-3"]);
    assert_eq!(page.offset, 1);
    // Missing values sort last either way.
    let up = rows(
        client,
        session,
        &["meta"],
        0,
        &[TableSort {
            column: 2,
            descending: false,
        }],
        &[],
    )
    .await;
    assert_eq!(
        up.labels,
        ["AAAC-3", "AAAC-1", "AAAC-5", "AAAC-2", "AAAC-4"]
    );
    let missing = rows(
        client,
        session,
        &["meta"],
        0,
        &[],
        &[filter(2, "missing", &[])],
    )
    .await;
    assert_eq!(missing.labels, ["AAAC-4"]);
    let text = rows(
        client,
        session,
        &["meta"],
        0,
        &[],
        &[filter(0, "contains", &["b"])],
    )
    .await;
    assert_eq!(text.labels, ["AAAC-2"]);
    let between = rows(
        client,
        session,
        &["meta"],
        0,
        &[],
        &[filter(3, "between", &["1", "4.25"])],
    )
    .await;
    assert_eq!(between.labels, ["AAAC-1", "AAAC-2", "AAAC-4"]);

    let summary = tokio::time::timeout(
        TIMEOUT,
        client.table_summary(session, &["meta".into()], &[], ""),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(summary.rows, 5);
    let genes = &summary.columns[2];
    assert_eq!((genes.missing, genes.distinct), (1, Some(4)));
    assert_eq!(
        (genes.min, genes.max, genes.median),
        (Some(655.0), Some(1043.0), Some(901.0))
    );
    assert_eq!(genes.histogram.iter().sum::<u64>(), 4);
    let clusters = &summary.columns[1];
    let top: Vec<(&str, u64)> = clusters
        .top
        .iter()
        .map(|t| (t.value.as_str(), t.count))
        .collect();
    assert_eq!(top, [("0", 2), ("1", 2), ("2", 1)]);
    let kept = tokio::time::timeout(
        TIMEOUT,
        client.table_summary(session, &["meta".into()], &filters, ""),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(kept.rows, 3);
    assert_eq!(kept.columns[3].max, Some(4.25));

    let dir = common::tempdir().unwrap();
    let file = dir.path().join("out/meta.csv");
    let written = tokio::time::timeout(
        TIMEOUT,
        client.table_export(
            session,
            &["meta".into()],
            &sort,
            &filters,
            file.to_str().unwrap(),
            "",
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(written.mtime_ms > 0);
    let csv = std::fs::read_to_string(&file).unwrap();
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines.len(), 4, "{csv}");
    assert!(
        lines[1].starts_with("\"AAAC-2\"") || lines[1].starts_with("AAAC-2"),
        "{csv}"
    );

    assert!(
        rows_error(client, session, &["nope"])
            .await
            .contains("no variable named nope")
    );
    // Reading tables leaves nothing in the session's history.
    let history = client.history(session, 0, None).await.unwrap();
    assert!(
        history
            .events
            .iter()
            .all(|e| !e.content.to_string().contains("sandhill")),
        "{:#?}",
        history.events
    );
}

/// A table of 1,200 columns, `wide[i, j]` being `i * 1200 + j` from 0:
/// every column is listed, and cells and summaries come a block of columns
/// at a time.
async fn check_wide(client: &Client, session: &str, last: &str) {
    let read = |column_offset: u32, cells_only: bool| {
        client.call::<TableRows>(Call::TableRows {
            session: session.into(),
            path: vec!["wide".into()],
            offset: 0,
            limit: None,
            sort: vec![],
            filters: vec![],
            search: String::new(),
            columns: None,
            column_offset,
            column_limit: None,
            cells_only,
        })
    };
    let first = read(0, false).await.unwrap();
    assert_eq!((first.width, first.columns.len()), (1200, 1200));
    assert_eq!(first.columns[1199].name, last);
    assert_eq!(first.values[0].len(), 100);
    let end = read(1150, true).await.unwrap();
    assert!(end.columns.is_empty());
    assert_eq!(end.column_offset, 1150);
    let want: Vec<Value> = (1150..1200).map(|j| json!(2400 + j)).collect();
    assert_eq!(end.values[2], want);
    // Projection preserves requested order and original identities, for
    // both real R and Python kernels using this shared check.
    let projected: TableRows = client
        .call(Call::TableRows {
            session: session.into(),
            path: vec!["wide".into()],
            offset: 0,
            limit: Some(3),
            sort: vec![],
            filters: vec![],
            search: String::new(),
            columns: Some(vec![1199, 2, 0]),
            column_offset: 0,
            column_limit: None,
            cells_only: false,
        })
        .await
        .unwrap();
    assert_eq!(projected.column_indices, Some(vec![1199, 2, 0]));
    assert_eq!(projected.columns.len(), 3);
    assert_eq!(projected.columns[0].name, last);
    assert_eq!(
        projected.values[2],
        vec![json!(3599), json!(2402), json!(2400)]
    );
    let empty: TableRows = client
        .call(Call::TableRows {
            session: session.into(),
            path: vec!["wide".into()],
            offset: 0,
            limit: Some(1),
            sort: vec![],
            filters: vec![],
            search: String::new(),
            columns: Some(vec![]),
            column_offset: 0,
            column_limit: None,
            cells_only: false,
        })
        .await
        .unwrap();
    assert_eq!(empty.column_indices, Some(vec![]));
    assert!(empty.columns.is_empty());
    assert_eq!(empty.values, vec![Vec::<Value>::new()]);
    let summary: TableSummary = client
        .call(Call::TableSummary {
            session: session.into(),
            path: vec!["wide".into()],
            filters: vec![],
            search: String::new(),
            column_offset: 1190,
            column_limit: None,
        })
        .await
        .unwrap();
    let at: Vec<u32> = summary.columns.iter().map(|c| c.column).collect();
    assert_eq!(at, (1190..1200).collect::<Vec<_>>());
    let last = summary.columns.last().unwrap();
    assert_eq!((last.min, last.max), (Some(1199.0), Some(3599.0)));
}

/// Search is evaluated in the live kernel over full values and every
/// column, including columns omitted from the returned page.
async fn check_search(client: &mut Client, session: &str, language: &str) {
    let keyword = "A\"\\\n[.]";
    let literal = serde_json::to_string(keyword).unwrap();
    let code = if language == "r" {
        format!(
            "searched <- data.frame(name = c('Alpha', 'beta', 'gamma', 'alpha', 'Delta', 'none'), category = factor(c('group', 'ALPHA', 'other', 'other', 'other', 'other')), score = c(42L, 12L, 942L, 24L, 6L, 7L), flag = c(TRUE, FALSE, TRUE, FALSE, TRUE, FALSE), day = as.Date(c('2024-01-02', rep('2025-02-03', 5))), note = c('x', 'x', {literal}, 'x', NA, paste0(strrep('x', 510), 'Needle')), row.names = paste0('R', 1:6))"
        )
    } else {
        format!(
            "searched = pd.DataFrame({{'name': ['Alpha', 'beta', 'gamma', 'alpha', 'Delta', 'none'], 'category': pd.Categorical(['group', 'ALPHA', 'other', 'other', 'other', 'other']), 'score': [42, 12, 942, 24, 6, 7], 'flag': [True, False, True, False, True, False], 'day': pd.to_datetime(['2024-01-02'] + ['2025-02-03'] * 5), 'note': ['x', 'x', {literal}, 'x', None, 'x' * 510 + 'Needle']}}, index=[f'R{{i}}' for i in range(1, 7)])"
        )
    };
    run(client, session, &code, None, None).await;
    let path = vec!["searched".into()];
    for (search, labels) in [
        ("aLpHa", vec!["R1", "R2", "R4"]),
        ("42", vec!["R1", "R3"]),
        ("TRUE", vec!["R1", "R3", "R5"]),
        ("2024-01", vec!["R1"]),
        (keyword, vec!["R3"]),
        ("[.]", vec!["R3"]),
        ("needle", vec!["R6"]),
        ("no match", vec![]),
        ("", vec!["R1", "R2", "R3", "R4", "R5", "R6"]),
    ] {
        let result = client
            .table_rows(session, &path, 0, None, &[], &[], search)
            .await
            .unwrap();
        assert_eq!(result.total, 6);
        assert_eq!(result.rows, labels.len() as u64, "{language}: {search:?}");
        assert_eq!(result.labels, labels, "{language}: {search:?}");
    }
    let filters = vec![filter(2, ">", &["20"])];
    let sort = vec![TableSort {
        column: 2,
        descending: true,
    }];
    let page: TableRows = client
        .call(Call::TableRows {
            session: session.into(),
            path: path.clone(),
            offset: 1,
            limit: Some(1),
            sort: sort.clone(),
            filters: filters.clone(),
            search: "alpha".into(),
            columns: Some(vec![2]),
            column_offset: 0,
            column_limit: None,
            cells_only: false,
        })
        .await
        .unwrap();
    assert_eq!((page.total, page.rows), (6, 2));
    assert_eq!(page.labels, ["R4"]);
    assert_eq!(page.values, vec![vec![json!(24)]]);
    let summary = client
        .table_summary(session, &path, &filters, "alpha")
        .await
        .unwrap();
    assert_eq!(summary.rows, 2);
    assert_eq!(
        (summary.columns[2].min, summary.columns[2].max),
        (Some(24.0), Some(42.0))
    );
    let literal_summary = client
        .table_summary(session, &path, &[], keyword)
        .await
        .unwrap();
    assert_eq!(literal_summary.rows, 1);
    assert_eq!(literal_summary.columns[2].min, Some(942.0));

    let dir = common::tempdir().unwrap();
    let file = dir.path().join("search.csv");
    client
        .table_export(
            session,
            &path,
            &sort,
            &filters,
            file.to_str().unwrap(),
            "alpha",
        )
        .await
        .unwrap();
    let csv = std::fs::read_to_string(&file).unwrap();
    let lines: Vec<_> = csv.lines().collect();
    assert_eq!(lines.len(), 3, "{csv}");
    assert!(
        lines[1].starts_with("\"R1\"") || lines[1].starts_with("R1,"),
        "{csv}"
    );
    assert!(
        lines[2].starts_with("\"R4\"") || lines[2].starts_with("R4,"),
        "{csv}"
    );
    let export = |replace_mtime_ms| Call::TableExportFile {
        session: session.into(),
        path: path.clone(),
        sort: sort.clone(),
        filters: filters.clone(),
        search: "alpha".into(),
        file: file.to_str().unwrap().into(),
        replace_mtime_ms,
    };
    let blocked = client
        .call::<sandhill_proto::FileWritten>(export(None))
        .await
        .unwrap_err();
    assert!(blocked.to_string().contains(sandhill_proto::EXISTS_ERROR));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), csv);
    let times: Vec<sandhill_proto::FileStat> = client
        .call(Call::StatFiles {
            paths: vec![file.to_str().unwrap().into()],
            pixels: false,
        })
        .await
        .unwrap();
    let mtime = times[0].mtime_ms.unwrap();
    let blocked = client
        .call::<sandhill_proto::FileWritten>(export(Some(mtime - 1)))
        .await
        .unwrap_err();
    assert!(blocked.to_string().contains(sandhill_proto::CONFLICT_ERROR));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), csv);
    client
        .call::<sandhill_proto::FileWritten>(export(Some(mtime)))
        .await
        .unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), csv);
    client
        .table_export(session, &path, &[], &[], file.to_str().unwrap(), keyword)
        .await
        .unwrap();
    let csv = std::fs::read_to_string(&file).unwrap();
    assert!(csv.contains("gamma") && csv.contains("942"), "{csv}");
    assert!(!csv.contains("Alpha") && !csv.contains("Delta"), "{csv}");

    // A subsequent request reads the changed live object, not a UI-side cache.
    let update = if language == "r" {
        "searched$name[1] <- 'changed'"
    } else {
        "searched.loc['R1', 'name'] = 'changed'"
    };
    run(client, session, update, None, None).await;
    let changed = client
        .table_rows(session, &path, 0, None, &[], &[], "alpha")
        .await
        .unwrap();
    assert_eq!(changed.labels, ["R2", "R4"]);
    for keyword in ["NA", "nan"] {
        let missing = client
            .table_rows(session, &path, 0, None, &[], &[], keyword)
            .await
            .unwrap();
        assert_eq!(
            missing.rows, 0,
            "{language}: missing values matched {keyword:?}"
        );
    }
    let matrix = client
        .table_rows(session, &["m".into()], 0, None, &[], &[], "6")
        .await
        .unwrap();
    assert_eq!(matrix.rows, 1);
    assert_eq!(matrix.values, vec![vec![json!(2), json!(4), json!(6)]]);
    let empty = if language == "r" {
        "no_columns <- data.frame(row.names = c('R1', 'R2'))"
    } else {
        "no_columns = pd.DataFrame(index=['R1', 'R2'])"
    };
    run(client, session, empty, None, None).await;
    for (search, expected) in [("", 2), ("anything", 0)] {
        let empty = client
            .table_rows(session, &["no_columns".into()], 0, None, &[], &[], search)
            .await
            .unwrap();
        assert_eq!((empty.total, empty.width, empty.rows), (2, 0, expected));
    }
}

async fn rows_error(client: &Client, session: &str, path: &[&str]) -> String {
    let path: Vec<String> = path.iter().map(|s| s.to_string()).collect();
    client
        .table_rows(session, &path, 0, None, &[], &[], "")
        .await
        .expect_err("reading should fail")
        .to_string()
}

/// The values of category, text and yes-or-no columns in a plot's order,
/// over all rows (look refresh step 30): a factor's levels in use (an
/// unused one left out), text sorted, FALSE before TRUE; none for numbers,
/// for 25 values, or for one value per row; and a filter changes nothing.
async fn check_levels(client: &mut Client, session: &str, flags: [&str; 2]) {
    let levels = |summary: &TableSummary| -> Vec<Vec<String>> {
        summary.columns.iter().map(|c| c.levels.clone()).collect()
    };
    let want = |flags: [&str; 2]| -> Vec<Vec<String>> {
        let v = |xs: &[&str]| xs.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        vec![
            v(&["b", "a", "c"]),
            v(&["x", "y", "z"]),
            v(&flags),
            vec![],
            vec![],
            vec![],
        ]
    };
    let all = tokio::time::timeout(
        TIMEOUT,
        client.table_summary(session, &["lv".into()], &[], ""),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(all.rows, 30);
    // A missing value in the first row of the first three takes no place.
    assert_eq!(levels(&all), want(flags));
    let missing: Vec<u64> = all.columns.iter().take(3).map(|c| c.missing).collect();
    assert_eq!(missing, [1, 1, 1]);
    let filtered = tokio::time::timeout(
        TIMEOUT,
        client.table_summary(session, &["lv".into()], &[filter(1, "=", &["x"])], ""),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(filtered.rows, 10);
    assert_eq!(
        levels(&filtered),
        want(flags),
        "a filter never changes them"
    );
}

#[tokio::test]
async fn r_tables_are_read_filtered_sorted_and_exported() {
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
        "meta <- data.frame(cell = c('a', 'b\tB', 'c', 'd', 'e'), cluster = factor(c('0', '1', '0', '2', '1')), n_genes = c(812L, 1043L, 655L, NA, 990L), pct = c(1.5, 4.25, 0.5, 2, 7.75), row.names = paste0('AAAC-', 1:5))\nm <- matrix(1:6, 2)\nfit <- list(tab = data.frame(x = 1:3), n = 3L)\nwide <- as.data.frame(matrix(seq_len(3600) - 1L, 3, byrow = TRUE))",
        None,
        None,
    )
    .await;
    let all = client
        .list_variables(&session, &[])
        .await
        .unwrap()
        .variables;
    let table = |name: &str| all.iter().find(|v| v.name == name).unwrap().table;
    assert!(table("meta") && table("m") && !table("fit"));
    check_meta(&client, &session, "meta", &["chr"], ["fct", "int", "dbl"]).await;
    run(
        &mut client,
        &session,
        "lv <- data.frame(grp = factor(rep(c('a', 'b', 'c'), 10), levels = c('b', 'a', 'c', 'unused')), txt = rep(c('z', 'y', 'x'), 10), flag = rep(c(TRUE, FALSE, TRUE), 10), many = c(sprintf('v%02d', 1:25), sprintf('v%02d', 1:5)), id = sprintf('id%02d', 1:30), n = 1:30, stringsAsFactors = FALSE)\nlv$grp[1] <- NA\nlv$txt[1] <- NA\nlv$flag[1] <- NA",
        None,
        None,
    )
    .await;
    check_levels(&mut client, &session, ["FALSE", "TRUE"]).await;

    let m = rows(&client, &session, &["m"], 0, &[], &[]).await;
    assert!(m.matrix);
    let names: Vec<&str> = m.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["[,1]", "[,2]", "[,3]"]);
    assert_eq!(m.labels, ["1", "2"]);
    assert_eq!(
        m.values,
        [
            [json!(1), json!(3), json!(5)],
            [json!(2), json!(4), json!(6)]
        ]
    );
    let part = rows(&client, &session, &["fit", "tab"], 0, &[], &[]).await;
    assert_eq!((part.code.as_str(), part.rows), ("fit$tab", 3));
    for (path, name) in [(&["fit"][..], "a list"), (&["fit", "n"], "an integer")] {
        let error = rows_error(&client, &session, path).await;
        let said = format!("{name} can't be shown as a table");
        assert!(error.contains(&said), "{error}");
    }
    check_wide(&client, &session, "V1200").await;
    check_search(&mut client, &session, "r").await;
    check_numeric_tails(&mut client, &session, true).await;
    client.shutdown(&session).await.unwrap();
}

#[tokio::test]
async fn r_table_rows_preserve_small_p_values() {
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
        "result <- data.frame(gene = c('TP53', 'BRCA1'), p_value = c(1.27e-24, 0.05))",
        None,
        None,
    )
    .await;
    let page = rows(&client, &session, &["result"], 0, &[], &[]).await;
    client.shutdown(&session).await.unwrap();
    assert_eq!(
        page.values,
        [
            [json!("TP53"), json!(1.27e-24)],
            [json!("BRCA1"), json!(0.05)],
        ]
    );
}

#[tokio::test]
async fn python_tables_are_read_filtered_sorted_and_exported() {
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
        "try:\n    import pandas as pd\n    has_pandas = True\nexcept ImportError:\n    has_pandas = False",
        None,
        None,
    )
    .await;
    let all = client
        .list_variables(&session, &[])
        .await
        .unwrap()
        .variables;
    if all.iter().find(|v| v.name == "has_pandas").unwrap().summary != "True" {
        skips::test(skips::python_packages("pandas"));
        client.shutdown(&session).await.unwrap();
        return;
    }
    run(
        &mut client,
        &session,
        "import numpy as np\nmeta = pd.DataFrame({'cell': ['a', 'b\\tB', 'c', 'd', 'e'], 'cluster': pd.Categorical(['0', '1', '0', '2', '1']), 'n_genes': pd.array([812, 1043, 655, None, 990], dtype='Int64'), 'pct': [1.5, 4.25, 0.5, 2, 7.75]}, index=[f'AAAC-{i}' for i in range(1, 6)])\nm = np.arange(1, 7).reshape(3, 2).T\nfit = {'tab': pd.DataFrame({'x': [1, 2, 3]}), 'n': 3}\nwide = pd.DataFrame(np.arange(3600).reshape(3, 1200))",
        None,
        None,
    )
    .await;
    let all = client
        .list_variables(&session, &[])
        .await
        .unwrap()
        .variables;
    let table = |name: &str| all.iter().find(|v| v.name == name).unwrap().table;
    assert!(table("meta") && table("m") && !table("fit"));
    // pandas 3 calls text columns "str"; earlier ones, "object".
    check_meta(
        &client,
        &session,
        "meta",
        &["object", "str"],
        ["category", "Int64", "float64"],
    )
    .await;
    run(
        &mut client,
        &session,
        "result = pd.DataFrame({'gene': ['TP53'], 'score': [0.1 + 0.2], 'count': [5560]})",
        None,
        None,
    )
    .await;
    let page = rows(&client, &session, &["result"], 0, &[], &[]).await;
    assert_eq!(
        page.values,
        [[json!("TP53"), json!(0.30000000000000004), json!(5560)]]
    );
    run(
        &mut client,
        &session,
        "lv = pd.DataFrame({'grp': pd.Categorical([None, 'b', 'c'] + ['a', 'b', 'c'] * 9, categories=['b', 'a', 'c', 'unused']), 'txt': [None, 'y', 'x'] + ['z', 'y', 'x'] * 9, 'flag': pd.array([None, False, True] + [True, False, True] * 9, dtype='boolean'), 'many': [f'v{i:02d}' for i in range(1, 26)] + [f'v{i:02d}' for i in range(1, 6)], 'id': [f'id{i:02d}' for i in range(1, 31)], 'n': list(range(1, 31))})",
        None,
        None,
    )
    .await;
    check_levels(&mut client, &session, ["False", "True"]).await;

    let m = rows(&client, &session, &["m"], 0, &[], &[]).await;
    assert!(m.matrix);
    let names: Vec<&str> = m.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["0", "1", "2"]);
    assert_eq!(m.labels, ["0", "1"]);
    assert_eq!(
        m.values,
        [
            [json!(1), json!(3), json!(5)],
            [json!(2), json!(4), json!(6)]
        ]
    );
    let part = rows(&client, &session, &["fit", "tab"], 0, &[], &[]).await;
    assert_eq!((part.code.as_str(), part.rows), ("fit['tab']", 3));
    for (path, name) in [(&["fit"][..], "a dict"), (&["fit", "n"], "an int")] {
        let error = rows_error(&client, &session, path).await;
        let said = format!("{name} can't be shown as a table");
        assert!(error.contains(&said), "{error}");
    }
    check_wide(&client, &session, "1199").await;
    check_search(&mut client, &session, "python").await;
    check_numeric_tails(&mut client, &session, false).await;
    client.shutdown(&session).await.unwrap();
}

#[allow(clippy::too_many_arguments)]
async fn copy_table(
    client: &Client,
    session: &str,
    path: &[&str],
    offset: u64,
    limit: u32,
    columns: &[u32],
    titles: bool,
    labels: TableCopyLabels,
) -> TableCopy {
    client
        .call(Call::TableCopy {
            session: session.into(),
            path: path.iter().map(|s| s.to_string()).collect(),
            sort: vec![],
            filters: vec![],
            search: String::new(),
            offset,
            limit,
            columns: columns.to_vec(),
            titles,
            labels,
        })
        .await
        .unwrap_or_else(|error| panic!("copying {path:?} failed: {error}"))
}

async fn check_table_copy(client: &mut Client, session: &str, language: &str) {
    let r = language == "R";
    let page = rows(client, session, &["copy_data"], 0, &[], &[]).await;
    assert!(page.named_rows);
    assert_eq!(page.values[1][1].as_str().unwrap().chars().count(), 500);
    let selected: TableCopy = client
        .call(Call::TableCopy {
            session: session.into(),
            path: vec!["copy_data".into()],
            sort: vec![TableSort {
                column: 0,
                descending: true,
            }],
            filters: vec![filter(0, ">=", &["2"])],
            search: "t cELl".into(),
            offset: 1,
            limit: 2,
            columns: vec![4, 1, 3, 2],
            titles: true,
            labels: TableCopyLabels::Named,
        })
        .await
        .unwrap();
    assert_eq!((selected.rows, selected.columns), (2, 5));
    let yes = if r { "TRUE" } else { "True" };
    let no = if r { "FALSE" } else { "False" };
    let infinity = if r { "Inf" } else { "inf" };
    let day = if r {
        "2026-03-01"
    } else {
        "2026-03-01 00:00:00"
    };
    assert_eq!(
        selected.text,
        format!(
            "\tday\tnote\tflag\tvalue\nCD3D\t{day}\t{}\t{no}\t\nCD4\t\t\"a\tb\n\"\"q\"\"\"\t{yes}\t{infinity}",
            "界".repeat(503),
        ),
    );
    let first = copy_table(
        client,
        session,
        &["copy_data"],
        0,
        1,
        &[2],
        false,
        TableCopyLabels::None,
    )
    .await;
    assert_eq!(first.text, if r { "0.3" } else { "0.30000000000000004" });
    let numbers = copy_table(
        client,
        session,
        &["copy_data"],
        3,
        2,
        &[2],
        false,
        TableCopyLabels::None,
    )
    .await;
    assert_eq!(numbers.text, "3.1e-131\n100000");
    let factor = copy_table(
        client,
        session,
        &["copy_data"],
        0,
        1,
        &[5],
        false,
        TableCopyLabels::None,
    )
    .await;
    assert_eq!(factor.text, "T cell");
    let bare = copy_table(
        client,
        session,
        &["copy_data"],
        2,
        1,
        &[1],
        false,
        TableCopyLabels::None,
    )
    .await;
    assert_eq!(bare.text, "a\tb\n\"q\"");
    let blank = copy_table(
        client,
        session,
        &["copy_data"],
        8,
        1,
        &[0],
        true,
        TableCopyLabels::Named,
    )
    .await;
    assert_eq!(
        (blank.rows, blank.columns, blank.text.as_str()),
        (0, 2, "\tscore")
    );
    assert!(
        !rows(client, session, &["automatic"], 0, &[], &[])
            .await
            .named_rows
    );
    let named = copy_table(
        client,
        session,
        &["automatic"],
        0,
        2,
        &[0],
        true,
        TableCopyLabels::Named,
    )
    .await;
    assert_eq!(named.text, "score\n1\n2");
    let shown = copy_table(
        client,
        session,
        &["automatic"],
        1,
        1,
        &[],
        false,
        TableCopyLabels::Shown,
    )
    .await;
    assert_eq!(shown.text, if r { "2" } else { "1" });
    assert!(
        rows(client, session, &["numeric_names"], 0, &[], &[])
            .await
            .named_rows
    );
    let numeric = copy_table(
        client,
        session,
        &["numeric_names"],
        1,
        1,
        &[],
        false,
        TableCopyLabels::Named,
    )
    .await;
    assert_eq!(numeric.text, "102");
    let missing = copy_table(
        client,
        session,
        &["missing_cells"],
        0,
        2,
        &[0, 1],
        false,
        TableCopyLabels::None,
    )
    .await;
    assert_eq!(missing.text, "\t\n\t");
    let limit = Call::TableCopy {
        session: "nonexistent".into(),
        path: vec!["big".into()],
        sort: vec![],
        filters: vec![],
        search: String::new(),
        offset: 0,
        limit: 100_000,
        columns: (0..10).collect(),
        titles: false,
        labels: TableCopyLabels::Shown,
    };
    assert!(
        client
            .call::<TableCopy>(limit)
            .await
            .unwrap_err()
            .to_string()
            .contains("too many cells")
    );

    let started = std::time::Instant::now();
    let big = copy_table(
        client,
        session,
        &["big"],
        0,
        100_000,
        &(0..10).collect::<Vec<_>>(),
        false,
        TableCopyLabels::None,
    )
    .await;
    let elapsed = started.elapsed();
    assert_eq!((big.rows, big.columns), (100_000, 10));
    assert_eq!(big.text.lines().count(), 100_000);
    assert_eq!(
        big.text.lines().next().unwrap(),
        "1\t2\t3\t4\t5\t6\t7\t8\t9\t10"
    );
    assert_eq!(
        big.text.lines().last().unwrap(),
        "999991\t999992\t999993\t999994\t999995\t999996\t999997\t999998\t999999\t1000000"
    );
    eprintln!("{language} 1,000,000-cell table_copy: {elapsed:.3?}");

    client.subscribe(session, None).await.unwrap();
    let pending: RunStarted = client
        .call(Call::Execute {
            session: session.into(),
            code: if r {
                "Sys.sleep(2)"
            } else {
                "import time; time.sleep(2)"
            }
            .into(),
            cell: None,
            by: None,
            quarto_text: None,
            chunk_lines: None,
            quiet: false,
        })
        .await
        .unwrap();
    let copy = client
        .call::<TableCopy>(Call::TableCopy {
            session: session.into(),
            path: vec!["copy_data".into()],
            sort: vec![],
            filters: vec![],
            search: String::new(),
            offset: 0,
            limit: 1,
            columns: vec![0],
            titles: false,
            labels: TableCopyLabels::None,
        })
        .await
        .unwrap_err();
    assert!(copy.to_string().contains("busy"), "{copy}");
    tokio::time::timeout(TIMEOUT, async {
        while let Some(event) = client.next_event().await {
            if event.msg_type == EVENT_RUN_FINISHED && event.run.as_deref() == Some(&pending.run) {
                return;
            }
        }
        panic!("connection closed before the run finished");
    })
    .await
    .unwrap();
    client.unsubscribe(session).await.unwrap();
}

#[tokio::test]
async fn r_table_copy_and_named_rows() {
    let Some(kernel) = common::any_kernel(&["ark", "ir"]).await else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let mut client = daemon.client().await;
    let session = client.start_session(kernel, None).await.unwrap().id;
    run(&mut client, &session, r#"
copy_data <- data.frame(
  score = c(6L, 5L, 4L, 3L, 2L), note = c("plain", strrep("界", 503), "a\tb\n\"q\"", NA, ""),
  value = c(0.1 + 0.2, NA, Inf, 3.1e-131, 1e+05), flag = c(TRUE, FALSE, TRUE, FALSE, NA),
  day = as.Date(c("2026-03-01", "2026-03-01", NA, NA, NA)),
  group = factor(c("T cell", "T cell", "T cell", "B cell", "B cell")),
  row.names = c("CD3E", "CD3D", "CD4", "MS4A1", "LYZ")
)
automatic <- data.frame(score = 1:2)
numeric_names <- data.frame(score = 1:2, row.names = c(101L, 102L))
missing_cells <- data.frame(missing = c(NA_real_, NaN), note = c(NA_character_, NA_character_))
m <- matrix(c(1, 2), dimnames = list(c("CD3E", "MS4A1"), NULL))
big <- as.data.frame(matrix(seq_len(1e6), nrow = 100000, byrow = TRUE))
names(big) <- c("CD3E", "CD3D", "CD4", "CD8A", "CD8B", "MS4A1", "CD79A", "CD79B", "CD14", "LYZ")
if (requireNamespace("S4Vectors", quietly = TRUE)) s4 <- S4Vectors::DataFrame(automatic, row.names = c("CD3E", "MS4A1"))
if (requireNamespace("tibble", quietly = TRUE)) tib <- tibble::tibble(score = 1:2, gene = list(c("CD3E", "CD3D"), "MS4A1"))
if (requireNamespace("data.table", quietly = TRUE)) dt <- data.table::as.data.table(automatic)
"#, None, None).await;
    check_table_copy(&mut client, &session, "R").await;
    let matrix = copy_table(
        &client,
        &session,
        &["m"],
        0,
        2,
        &[0],
        true,
        TableCopyLabels::Named,
    )
    .await;
    assert_eq!(matrix.text, "\t[,1]\nCD3E\t1\nMS4A1\t2");
    assert!(
        rows(&client, &session, &["m"], 0, &[], &[])
            .await
            .named_rows
    );
    let vars = client
        .list_variables(&session, &[])
        .await
        .unwrap()
        .variables;
    for (name, package, expected, named_rows, columns) in [
        (
            "s4",
            "S4Vectors",
            "\tscore\nCD3E\t1\nMS4A1\t2",
            true,
            vec![0],
        ),
        ("tib", "tibble", "gene\nCD3E, CD3D\nMS4A1", false, vec![1]),
        ("dt", "data.table", "score\n1\n2", false, vec![0]),
    ] {
        if vars.iter().any(|v| v.name == name) {
            assert_eq!(
                rows(&client, &session, &[name], 0, &[], &[])
                    .await
                    .named_rows,
                named_rows
            );
            let copied = copy_table(
                &client,
                &session,
                &[name],
                0,
                2,
                &columns,
                true,
                TableCopyLabels::Named,
            )
            .await;
            assert_eq!(copied.text, expected);
        } else {
            skips::part(name, skips::r_packages(package));
        }
    }
    client.shutdown(&session).await.unwrap();
}

#[tokio::test]
async fn python_table_copy_and_named_rows() {
    if !have_kernel("python3").await {
        return;
    }
    let Some(python) = common::python_with_ipykernel() else {
        return;
    };
    if !common::python_has(&python, &["pandas"]) {
        return;
    }
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let mut client = daemon.client().await;
    let session = client.start_session("python3", None).await.unwrap().id;
    run(&mut client, &session, r#"
import importlib.util
import pandas as pd
import numpy as np
copy_data = pd.DataFrame(dict(
    score=[6, 5, 4, 3, 2], note=["plain", "界" * 503, "a\tb\n\"q\"", None, ""],
    value=[0.1 + 0.2, None, np.inf, 3.1e-131, 1e+05],
    flag=pd.array([True, False, True, False, None], dtype="boolean"),
    day=pd.to_datetime(["2026-03-01", "2026-03-01", None, None, None]),
    group=pd.Categorical(["T cell", "T cell", "T cell", "B cell", "B cell"]),
), index=["CD3E", "CD3D", "CD4", "MS4A1", "LYZ"])
automatic = pd.DataFrame({"score": [1, 2]})
numeric_names = automatic.set_axis(pd.RangeIndex(101, 103))
missing_cells = pd.DataFrame(dict(missing=[None, float("nan")], note=[pd.NA, pd.NaT]))
big = pd.DataFrame(np.arange(1, 1_000_001).reshape(100_000, 10),
    columns=["CD3E", "CD3D", "CD4", "CD8A", "CD8B", "MS4A1", "CD79A", "CD79B", "CD14", "LYZ"])
arr = np.arange(6).reshape(2, 3)
if importlib.util.find_spec("anndata") is not None:
    from anndata import AnnData
    adata = AnnData(X=np.ones((2, 2)),
        obs=pd.DataFrame({"cluster": pd.Categorical(["CD4 T", "B"])}, index=["AAACATACAACCAC-1", "AAACATACATTGCG-1"]),
        var=pd.DataFrame({"gene_id": ["ENSG00000198851", "ENSG00000156738"]}, index=["CD3E", "MS4A1"]))
"#, None, None).await;
    check_table_copy(&mut client, &session, "Python").await;
    let array = copy_table(
        &client,
        &session,
        &["arr"],
        0,
        2,
        &[2, 0],
        true,
        TableCopyLabels::Named,
    )
    .await;
    assert_eq!(array.text, "2\t0\n2\t0\n5\t3");
    assert!(
        !rows(&client, &session, &["arr"], 0, &[], &[])
            .await
            .named_rows
    );
    let vars = client
        .list_variables(&session, &[])
        .await
        .unwrap()
        .variables;
    if vars.iter().any(|v| v.name == "adata") {
        for (key, expected) in [
            (
                "obs",
                "\tcluster\nAAACATACAACCAC-1\tCD4 T\nAAACATACATTGCG-1\tB",
            ),
            (
                "var",
                "\tgene_id\nCD3E\tENSG00000198851\nMS4A1\tENSG00000156738",
            ),
        ] {
            assert!(
                rows(&client, &session, &["adata", key], 0, &[], &[])
                    .await
                    .named_rows
            );
            let copied = copy_table(
                &client,
                &session,
                &["adata", key],
                0,
                2,
                &[0],
                true,
                TableCopyLabels::Named,
            )
            .await;
            assert_eq!(copied.text, expected);
        }
    } else {
        skips::part("AnnData", skips::python_packages("anndata"));
    }
    client.shutdown(&session).await.unwrap();
}

/// What anndata makes of a subset, for a Python that has pandas alone: its
/// classes by their names and the module they say they are from, an X, layers
/// and obsm that are copied whole each time they are asked for, and a raw and
/// an obs that are copied as a subset is made.
const ANNDATA_STAND_IN: &str = r#"
def _anndata():
    from collections.abc import Mapping
    def of_anndata(cls):
        cls.__module__ = "anndata._core.views"
        return cls
    @of_anndata
    class ArrayView(np.ndarray):
        pass
    @of_anndata
    class DataFrameView(pd.DataFrame):
        pass
    def view(value, *index):
        if isinstance(value, pd.DataFrame):
            return DataFrameView(value.iloc[index[0]])
        return np.array(value[np.ix_(*index, *map(np.arange, value.shape[len(index):]))]).view(ArrayView)
    @of_anndata
    class LayersView(Mapping):
        def __init__(self, parent_mapping, subset_idx):
            self.parent_mapping, self.subset_idx = parent_mapping, subset_idx
        def __getitem__(self, key):
            return view(self.parent_mapping[key], *self.subset_idx)
        def __iter__(self):
            return iter(self.parent_mapping)
        def __len__(self):
            return len(self.parent_mapping)
    @of_anndata
    class AnnData:
        is_view, uns = False, {}
        def __init__(self, X, obs, var, layers, obsm):
            self.X, self.obs, self.var, self.layers, self.obsm = X, obs, var, layers, obsm
            self.raw = Raw(X, var)
            self.n_obs, self.n_vars = len(obs), len(var)
        def __getitem__(self, index):
            return Subset(self, *index)
    class Raw:
        def __init__(self, X, var):
            self.X, self.var = X, var
    class Subset(AnnData):
        is_view = True
        def __init__(self, whole, oidx, vidx):
            if whole.is_view:
                whole, oidx, vidx = whole._adata_ref, whole._oidx[oidx], whole._vidx[vidx]
            self.raw = Raw(whole.raw.X[oidx], whole.raw.var)
            self._adata_ref, self._oidx, self._vidx = whole, oidx, vidx
            self.obs, self.var = view(whole.obs, oidx), view(whole.var, vidx)
            self.layers, self.obsm = LayersView(whole.layers, (oidx, vidx)), LayersView(whole.obsm, (oidx,))
            self.n_obs, self.n_vars = len(oidx), len(vidx)
        X = property(lambda self: view(self._adata_ref.X, self._oidx, self._vidx))
        def __sizeof__(self):
            return self.X.nbytes
    Subset.__name__ = "AnnData"
    return of_anndata(AnnData)
"#;

/// The matrix, layers, obs and obsm of a subset of an AnnData open as those
/// of the object it was made from do, though anndata has classes of its own
/// for them. Listing and reading them, and colouring its cell map by a gene,
/// copies only what is shown, and the subset stays one.
#[tokio::test]
async fn an_anndata_subset_opens_without_copying_its_matrices() {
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
        "import importlib.util\nhave = ' '.join(m for m in ('pandas', 'anndata') if importlib.util.find_spec(m))",
        None,
        None,
    )
    .await;
    let variables = async |path: &[&str]| {
        let path: Vec<String> = path.iter().map(|s| s.to_string()).collect();
        let listed = client.list_variables(&session, &path).await.unwrap();
        listed.variables
    };
    let have = variables(&[]).await;
    let have = &have.iter().find(|v| v.name == "have").unwrap().summary;
    if !have.contains("pandas") {
        skips::test(skips::python_packages("pandas"));
        return;
    }
    let mut kinds = vec!["stand_in"];
    if have.contains("anndata") {
        kinds.push("real");
    } else {
        skips::part("a real AnnData", skips::python_packages("anndata"));
    }
    // Fifty rows: the text of a page is made in the kernel too.
    let read = async |path: &[&str], sort: &[TableSort], filters: &[TableFilter]| {
        let path: Vec<String> = path.iter().map(|s| s.to_string()).collect();
        let read = client.table_rows(&session, &path, 0, Some(50), sort, filters, "");
        read.await.unwrap()
    };
    let mut runner = daemon.client().await;
    let code = r#"
import tracemalloc
import numpy as np, pandas as pd
cells, genes = 20_000, 800
counts = np.arange(cells * genes, dtype="float32").reshape(cells, genes)
minus, twice = -counts, counts[:, :400] * 2
def fill(AnnData):
    names = [f"cell{i}" for i in range(cells)]
    return AnnData(X=counts, obs=pd.DataFrame({"n": np.arange(cells), "group": ["T", "B"] * (cells // 2)}, index=names),
        var=pd.DataFrame({"id": np.arange(genes)}, index=[f"gene{i}" for i in range(genes)]),
        layers={"minus": minus}, obsm={"X_pca": twice, "frame": pd.DataFrame({"twice": np.arange(cells) * 2}, index=names)})
rows, columns = np.arange(cells - 1, -1, -2), np.arange(1, genes, 2)
stand_in = fill(_anndata())[rows, columns]
if importlib.util.find_spec("anndata"):
    import anndata
    whole = fill(anndata.AnnData)
    whole.raw = whole
    real = whole[rows, columns]
tracemalloc.start()"#;
    let code = format!("{ANNDATA_STAND_IN}{code}");
    run(&mut runner, &session, &code, None, None).await;

    for kind in kinds {
        let reset = "tracemalloc.reset_peak()\nused = tracemalloc.get_traced_memory()[0]";
        run(&mut runner, &session, reset, None, None).await;
        let all = variables(&[]).await;
        assert!(all.iter().any(|v| v.name == kind && v.children), "{kind}");
        let parts = variables(&[kind]).await;
        for (name, class, summary) in [
            ("X", "ndarray", "10,000 × 400 float32"),
            ("obs", "DataFrame", "10,000 × 2; columns: n, group"),
            ("var", "DataFrame", "400 × 1; columns: id"),
        ] {
            let part = parts.iter().find(|v| v.name == name).unwrap();
            assert!(part.table && part.children, "{kind}: {part:?}");
            assert_eq!((&*part.class, &*part.summary), (class, summary), "{kind}");
        }
        for (of, name) in [("layers", "minus"), ("obsm", "X_pca"), ("obsm", "frame")] {
            let held = variables(&[kind, of]).await;
            let part = held.iter().find(|v| v.name == name).unwrap();
            assert!(part.table && part.children, "{kind}: {part:?}");
        }
        let columns = variables(&[kind, "X"]).await;
        assert_eq!(columns[3].summary, "10,000 float32");
        assert_eq!(
            columns[3].accessor.as_deref(),
            Some(&*format!("{kind}.X[:, 3]"))
        );

        // The subset's first cell is the last of the whole object, and its
        // first gene the second.
        let first = 19_999.0 * 800.0 + 1.0;
        for (path, value) in [
            (vec![kind, "X"], json!(first)),
            (vec![kind, "layers", "minus"], json!(-first)),
            (vec![kind, "obsm", "X_pca"], json!((first - 1.0) * 2.0)),
            (vec![kind, "obsm", "frame"], json!(39_998)),
            (vec![kind, "obs"], json!(19_999)),
            (vec![kind, "var"], json!(1)),
        ] {
            let page = read(&path, &[], &[]).await;
            assert_eq!(page.values[0][0].as_f64(), value.as_f64(), "{path:?}");
            assert_eq!(
                page.named_rows,
                ["obs", "var", "frame"].contains(path.last().unwrap())
            );
        }
        // Sorted, filtered, counted, copied and saved like any table.
        let sort = [TableSort {
            column: 1,
            descending: false,
        }];
        let some = [filter(0, "<", &["8000"])];
        let page = read(&[kind, "X"], &sort, &some).await;
        assert_eq!((page.total, page.rows), (10_000, 5), "{kind}");
        assert_eq!(column(&page, 1), [803.0, 2403.0, 4003.0, 5603.0, 7203.0]);
        assert_eq!(page.labels[0], "9999");
        let path = [kind, "X"].map(String::from);
        let summary = client
            .table_summary(&session, &path, &some, "")
            .await
            .unwrap();
        assert_eq!(summary.columns[0].max, Some(7201.0));
        let copied = copy_table(
            &client,
            &session,
            &[kind, "X"],
            0,
            2,
            &[2, 0],
            true,
            TableCopyLabels::Named,
        )
        .await;
        assert_eq!(copied.text, "2\t0\n15999205\t15999201\n15997605\t15997601");
        let file = dir.path().join(format!("{kind}.csv"));
        client
            .table_export(&session, &path, &sort, &some, file.to_str().unwrap(), "")
            .await
            .unwrap();
        let saved = std::fs::read_to_string(&file).unwrap();
        let lines: Vec<&str> = saved.lines().collect();
        assert_eq!(lines.len(), 6);
        assert!(lines[0].starts_with("0,1,2,") && lines[0].ends_with(",399"));
        assert!(lines[1].starts_with("801.0,803.0,805.0,"), "{}", lines[1]);
        // Nor is a matrix copied that is not a subset's.
        assert_eq!(read(&["counts"], &[], &[]).await.values[1][0], 800);
        // The cell map's colours: the subset's second gene is the fourth.
        let minus = CellMapMatrix::Layer {
            name: "minus".into(),
        };
        for (matrix, sign) in [(CellMapMatrix::X, 1.0), (minus, -1.0)] {
            let gene = CellMapSource::Gene {
                name: "gene3".into(),
                nth: None,
                matrix,
            };
            let values: CellMapValues = client
                .call(Call::CellmapValues {
                    session: session.clone(),
                    path: vec![kind.into()],
                    source: gene,
                    place: None,
                })
                .await
                .unwrap();
            let (bytes, _) = crate::cell_map::download(&client, &values.transfer).await;
            let values = crate::cell_map::numbers(&bytes);
            let last = [values[0], values[1], values[9_999]];
            assert_eq!(values.len(), 10_000, "{kind}");
            assert_eq!(
                last,
                [15_999_203.0, 15_997_603.0, 803.0].map(|n| n * sign),
                "{kind}"
            );
        }
        let after = format!(
            "peak = (tracemalloc.get_traced_memory()[1] - used) // 1_000_000\nstill = {kind}.is_view"
        );
        run(&mut runner, &session, &after, None, None).await;
        let after = variables(&[]).await;
        let value = |name: &str| &after.iter().find(|v| v.name == name).unwrap().summary;
        assert_eq!(value("still"), "True", "{kind}");
        // A matrix of the subset is 16 MB: 10,000 cells and 400 genes. The
        // kernel keeps the code it ran, some 5 MB for all of the above.
        let peak: u32 = value("peak").parse().unwrap();
        assert!(peak < 12, "{kind}: {peak} MB were taken to show a few rows");
    }
}

/// Runs code and returns the events of its run.
async fn run_events(client: &mut Client, session: &str, code: &str) -> Vec<sandhill_proto::Event> {
    client.subscribe(session, None).await.unwrap();
    let started: RunStarted = client
        .call(Call::Execute {
            session: session.into(),
            code: code.into(),
            cell: None,
            quiet: false,
            by: None,
            quarto_text: None,
            chunk_lines: None,
        })
        .await
        .unwrap();
    let mut events = Vec::new();
    loop {
        let event = tokio::time::timeout(TIMEOUT, client.next_event())
            .await
            .expect("timed out waiting for the run")
            .expect("connection closed");
        if event.run.as_deref() != Some(started.run.as_str()) {
            continue;
        }
        let done = event.msg_type == EVENT_RUN_FINISHED;
        events.push(event);
        if done {
            break;
        }
    }
    client.unsubscribe(session).await.unwrap();
    events
}

#[tokio::test]
async fn view_asks_the_app_to_open_the_data_explorer() {
    let installed = common::installed(&["ark", "ir", "python3"]).await;
    let kernels = [
        ("ark", "df <- data.frame(a = 1:3)\nView(df)"),
        ("ir", "df <- data.frame(a = 1:3)\nView(df)"),
        ("python3", "df = {'a': [1, 2, 3]}\n%view df"),
    ]
    .into_iter()
    .filter(|(kernel, _)| installed.contains(kernel));
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let mut client = daemon.client().await;
    for (kernel, code) in kernels {
        let session = client.start_session(kernel, None).await.unwrap().id;
        let events = run_events(&mut client, &session, code).await;
        let views: Vec<&Value> = events
            .iter()
            .filter(|e| e.msg_type == sandhill_proto::EVENT_VIEW)
            .map(|e| &e.content)
            .collect();
        assert_eq!(views, [&json!({"title": "df"})], "{kernel}: {events:?}");
        // Nothing shows in the output, and the run went well.
        assert!(
            events
                .iter()
                .all(|e| !["display_data", "error"].contains(&e.msg_type.as_str())),
            "{kernel}: {events:?}"
        );
        let finished = events.last().unwrap();
        assert_eq!(finished.content["status"], "ok", "{kernel}: {events:?}");
        // The session goes on as before.
        let next = run_events(&mut client, &session, "1 + 1").await;
        assert!(
            next.iter()
                .any(|e| ["execute_result", "display_data"].contains(&e.msg_type.as_str())),
            "{kernel}: {next:?}"
        );
    }
}
