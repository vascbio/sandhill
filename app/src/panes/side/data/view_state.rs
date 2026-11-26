use std::collections::{BTreeMap, BTreeSet};

use sandhill_proto::{TableColumn, TableFilter, TableSort};
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, PartialEq)]
pub(super) struct ViewState {
    pub sort: Vec<TableSort>,
    pub filters: Vec<TableFilter>,
    pub pinned: Vec<u32>,
    pub hidden: BTreeSet<u32>,
    pub widths: BTreeMap<u32, f32>,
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
    pub fn from_live(view: &ViewState, columns: &[TableColumn]) -> Self {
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
            widths: view
                .widths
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

    pub fn to_live(&self, columns: &[TableColumn]) -> ViewState {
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
        ViewState {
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
                    Some(TableFilter {
                        column: at(&n.name, n.key.column)?,
                        ..n.key.clone()
                    })
                })
                .collect(),
            hidden: self.hidden.iter().filter_map(column).collect(),
            pinned: self.pinned.iter().filter_map(column).collect(),
            widths: self
                .widths
                .iter()
                .filter_map(|n| Some((at(&n.name, n.key.column)?, n.key.width)))
                .collect(),
        }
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
