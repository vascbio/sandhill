use sandhill_proto::{TableColumn, TableFilter};

/// The Data Explorer's filters as a runnable expression in the session.
/// Read columns by position as the kernel does, including duplicate names
/// and pandas columns whose labels are numbers.
pub fn filters_as_code(
    r: bool,
    code: &str,
    matrix: bool,
    columns: &[TableColumn],
    filters: &[TableFilter],
) -> Option<String> {
    let table = if !r && matrix {
        format!("__import__('pandas').DataFrame({code})")
    } else {
        code.to_string()
    };
    let mut clauses = Vec::new();
    for filter in filters {
        let column = columns.get(filter.column as usize)?;
        let field = if r {
            let index = u64::from(filter.column) + 1;
            if matrix {
                format!("{table}[, {index}]")
            } else {
                format!("{table}[[{index}]]")
            }
        } else {
            format!("{table}.iloc[:, {}]", filter.column)
        };
        let clause = clause(r, &field, column.kind == "number", filter)?;
        clauses.push(format!("({clause})"));
    }
    if clauses.is_empty() {
        return None;
    }
    let mask = clauses.join(" & ");
    Some(if r {
        format!("{table}[which({mask}), , drop = FALSE]")
    } else {
        format!("{table}.loc[({mask}).fillna(False)]")
    })
}

fn quote(s: &str) -> String {
    serde_json::to_string(s).expect("a string can be written as JSON")
}

fn clause(r: bool, field: &str, numeric: bool, filter: &TableFilter) -> Option<String> {
    let op = filter.op.as_str();
    let arg = |i: usize| filter.values.get(i).map(String::as_str).unwrap_or_default();
    let number = |i| arg(i).parse::<f64>().ok().filter(|v| v.is_finite());
    let value = |i| {
        if numeric && let Some(number) = number(i) {
            // Keep the same double, including for large integer-like
            // literals that Python would otherwise parse as integers.
            format!("{number:?}")
        } else {
            quote(arg(i))
        }
    };
    let present = || {
        if r {
            format!("!is.na({field})")
        } else {
            format!("{field}.notna()")
        }
    };
    let as_text = || {
        if r {
            format!("as.character({field})")
        } else {
            format!("{field}.astype(str)")
        }
    };
    Some(match op {
        "missing" if r => format!("is.na({field})"),
        "missing" => format!("{field}.isna()"),
        "present" => present(),
        "contains" if r => format!(
            "grepl(tolower({}), tolower({}), fixed = TRUE)",
            quote(arg(0)),
            as_text()
        ),
        "contains" => format!(
            "{}.str.contains({}, case=False, regex=False, na=False) & ({})",
            as_text(),
            quote(arg(0)),
            present()
        ),
        "between" => format!("({field} >= {}) & ({field} <= {})", value(0), value(1)),
        TableFilter::NOT_BETWEEN if numeric => {
            format!(
                "({field} < {:?}) | ({field} > {:?})",
                number(0)?,
                number(1)?
            )
        }
        TableFilter::ABS_GREATER if numeric => {
            let limit = number(0)?;
            if r {
                format!("abs({field}) > {limit:?}")
            } else {
                format!("({field} < {:?}) | ({field} > {limit:?})", -limit)
            }
        }
        "in" | "not in" => {
            let values = filter
                .values
                .iter()
                .map(|s| quote(s))
                .collect::<Vec<_>>()
                .join(", ");
            let field = as_text();
            let matches = if r {
                format!("{field} %in% c({values})")
            } else {
                format!("{field}.isin([{values}])")
            };
            let negate = if op == "in" {
                ""
            } else if r {
                "!"
            } else {
                "~"
            };
            format!("{negate}({matches}) & ({})", present())
        }
        "=" | "!=" => {
            let comparison = if op == "=" { "==" } else { "!=" };
            let values = if numeric { field.into() } else { as_text() };
            format!("({values} {comparison} {}) & ({})", value(0), present())
        }
        "<" | "<=" | ">" | ">=" => format!("{field} {op} {}", value(0)),
        _ => return None,
    })
}
