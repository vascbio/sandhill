use std::collections::{BTreeMap, BTreeSet};

use sandhill_proto::{TableColumn, TableFilter, TableSort};
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, PartialEq)]
pub(super) struct ViewState {
    pub sort: Vec<TableSort>,
    pub filters: Vec<TableFilter>,
    pub pinned: Vec<u32>,
    pub hidden: BTreeSet<u32>,
}

/// The widths that were dragged. Kept beside [`ViewState`] and not a signal:
/// the grid shows a drag by itself, and columns made again in the middle of
/// one end it (nsh 0.11).
#[derive(Clone, Default, PartialEq, Debug)]
pub(super) struct Widths {
    /// The row names' column.
    pub row_names: Option<f32>,
    pub columns: BTreeMap<u32, f32>,
}

impl ViewState {
    pub fn order(&self, count: usize) -> Vec<u32> {
        self.pinned
            .iter()
            .copied()
            .chain((0..count as u32).filter(|i| !self.pinned.contains(i)))
            .filter(|i| (*i as usize) < count && !self.hidden.contains(i))
            .collect()
    }
}

/// Same representation as the existing Mac app's saved table views.
#[derive(Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Saved {
    sort: Vec<Named<TableSort>>,
    filters: Vec<Named<TableFilter>>,
    hidden: Vec<Named<Column>>,
    pinned: Vec<Named<Column>>,
    widths: Vec<Named<Width>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    row_names: Option<f32>,
}

#[derive(PartialEq, Serialize, Deserialize)]
struct Named<T> {
    name: String,
    #[serde(flatten)]
    key: T,
}

#[derive(PartialEq, Serialize, Deserialize)]
struct Column {
    column: u32,
}

#[derive(PartialEq, Serialize, Deserialize)]
struct Width {
    column: u32,
    width: f32,
}

impl Saved {
    pub fn from_live(view: &ViewState, widths: &Widths, columns: &[TableColumn]) -> Self {
        let name = |at: u32| columns.get(at as usize).map(|c| c.name.clone());
        let column = |&column: &u32| {
            Some(Named {
                name: name(column)?,
                key: Column { column },
            })
        };
        Self {
            sort: view
                .sort
                .iter()
                .filter_map(|key| {
                    Some(Named {
                        name: name(key.column)?,
                        key: key.clone(),
                    })
                })
                .collect(),
            filters: view
                .filters
                .iter()
                .filter_map(|key| {
                    Some(Named {
                        name: name(key.column)?,
                        key: key.clone(),
                    })
                })
                .collect(),
            hidden: view.hidden.iter().filter_map(column).collect(),
            pinned: view.pinned.iter().filter_map(column).collect(),
            row_names: widths.row_names,
            widths: (widths.columns)
                .iter()
                .filter_map(|(&column, &width)| {
                    Some(Named {
                        name: name(column)?,
                        key: Width { column, width },
                    })
                })
                .collect(),
        }
    }

    pub fn to_live(&self, columns: &[TableColumn]) -> (ViewState, Widths) {
        let at = |name: &str, old: u32| {
            if columns.get(old as usize).is_some_and(|c| c.name == name) {
                return Some(old);
            }
            columns
                .iter()
                .position(|c| c.name == name)
                .map(|i| i as u32)
        };
        let column = |n: &Named<Column>| at(&n.name, n.key.column);
        let mut pinned = BTreeSet::new();
        let widths = Widths {
            row_names: self.row_names,
            columns: (self.widths.iter())
                .filter_map(|n| Some((at(&n.name, n.key.column)?, n.key.width)))
                .collect(),
        };
        let view = ViewState {
            sort: self
                .sort
                .iter()
                .filter_map(|n| {
                    Some(TableSort {
                        column: at(&n.name, n.key.column)?,
                        ..n.key.clone()
                    })
                })
                .collect(),
            filters: self
                .filters
                .iter()
                .filter_map(|n| {
                    let column = at(&n.name, n.key.column)?;
                    if TableFilter::requires_number(&n.key.op)
                        && columns[column as usize].kind != "number"
                    {
                        return None;
                    }
                    Some(TableFilter {
                        column,
                        ..n.key.clone()
                    })
                })
                .collect(),
            hidden: self.hidden.iter().filter_map(column).collect(),
            pinned: self
                .pinned
                .iter()
                .filter_map(column)
                .filter(|index| pinned.insert(*index))
                .collect(),
        };
        (view, widths)
    }
}

pub(super) fn read(project: &str, key: &str) -> Option<Saved> {
    serde_json::from_value(crate::settings::side_preference("tableViews")[project][key].clone())
        .ok()
}

pub(super) fn write(project: &str, key: &str, view: Saved) {
    use serde_json::{Value, json};
    let mut all = crate::settings::side_preference("tableViews");
    if !all.is_object() {
        all = json!({});
    }
    if !all[project].is_object() {
        all[project] = json!({});
    }
    if let Some(tables) = all[project].as_object_mut() {
        if view == Saved::default() {
            tables.remove(key);
        } else {
            tables.insert(
                key.into(),
                serde_json::to_value(view).unwrap_or(Value::Null),
            );
        }
    }
    crate::settings::save_side_preference("tableViews", all);
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn column(name: &str) -> TableColumn {
        TableColumn {
            name: name.into(),
            kind: "number".into(),
            kind_detail: "int".into(),
        }
    }

    #[test]
    fn removing_one_of_two_pinned_columns_with_the_same_name_keeps_one_pin() {
        let original = [column("GAPDH"), column("GAPDH")];
        let view = ViewState {
            pinned: vec![0, 1],
            ..ViewState::default()
        };
        let (restored, _) =
            Saved::from_live(&view, &Widths::default(), &original).to_live(&original[..1]);
        assert_eq!(restored.pinned, vec![0]);
        assert_eq!(restored.order(1), vec![0]);
    }

    proptest! {
        #[test]
        fn restoring_pins_keeps_each_column_at_most_once(
            headings in proptest::collection::vec(prop::sample::select(vec!["TP53", "GAPDH", "ACTB"]), 1..20),
            retained in proptest::collection::vec(any::<bool>(), 1..20),
        ) {
            let original: Vec<_> = headings.iter().map(|name| column(name)).collect();
            let view = ViewState { pinned: (0..original.len() as u32).collect(), ..ViewState::default() };
            let remaining: Vec<_> = original.iter().zip(retained.iter().cycle())
                .filter(|&(_, keep)| *keep)
                .map(|(col, _)| col.clone())
                .collect();
            let (restored, _) = Saved::from_live(&view, &Widths::default(), &original).to_live(&remaining);
            let order = restored.order(remaining.len());
            let unique: BTreeSet<_> = order.iter().collect();
            prop_assert_eq!(order.len(), unique.len(), "original {:?}, keep {:?}", headings, retained);
        }
    }
}
