use std::{collections::HashSet, time::Duration};

use nsh_core::prelude::*;
use sandhill_proto::PlotRedraw;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Item, save::redraw};
use crate::{
    settings,
    workbench::{Workbench, data_url},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub(super) enum Sizing {
    #[default]
    Fit,
    Fixed {
        width: f64,
        height: f64,
        dpi: u32,
    },
}

impl Sizing {
    pub fn label(self) -> String {
        match self {
            Self::Fit => "Fit".into(),
            Self::Fixed { width, height, .. } => format!("{width}×{height}"),
        }
    }

    pub fn fixed(width: f64, height: f64, dpi: u32) -> Option<Self> {
        ((0.5..=100.0).contains(&width)
            && (0.5..=100.0).contains(&height)
            && (36..=2400).contains(&dpi)
            && width * f64::from(dpi) <= 30_000.0
            && height * f64::from(dpi) <= 30_000.0)
            .then_some(Self::Fixed { width, height, dpi })
    }

    fn inches(self, room: (f32, f32)) -> (f64, f64, u32) {
        let (w, h, dpi) = match self {
            Self::Fit => (f64::from(room.0) / 96.0, f64::from(room.1) / 96.0, 144),
            Self::Fixed { width, height, dpi } => (width, height, dpi),
        };
        let dpi = f64::from(dpi).min(1400.0 / w.max(h)).max(36.0) as u32;
        (w, h, dpi)
    }

    pub fn fields(self) -> [String; 3] {
        let (w, h, dpi) = match self {
            Self::Fit => (7.0, 5.0, 300),
            Self::Fixed { width, height, dpi } => (width, height, dpi),
        };
        [w.to_string(), h.to_string(), dpi.to_string()]
    }

    pub fn read(wb: &Workbench) -> Self {
        let project = wb.project_path().unwrap_or_default();
        let saved = settings::side_preference("plotSizing")[&wb.host][&project].clone();
        let Ok(Self::Fixed { width, height, dpi }) = serde_json::from_value(saved) else {
            return Self::Fit;
        };
        Self::fixed(width, height, dpi).unwrap_or_default()
    }

    pub fn write(self, wb: &Workbench) {
        let project = wb.project_path().unwrap_or_default();
        let mut stored = settings::side_preference("plotSizing");
        if !stored.is_object() {
            stored = json!({});
        }
        let mut entry = stored[&wb.host][&project]
            .as_object()
            .cloned()
            .unwrap_or_default();
        if let Some(size) = json!(self).as_object() {
            entry.extend(size.clone());
        }
        stored[&wb.host][&project] = Value::Object(entry);
        settings::save_side_preference("plotSizing", stored);
    }
}

#[derive(Clone)]
pub(super) struct Fit {
    pub sizing: Signal<Sizing>,
    pub room: Signal<(f32, f32)>,
    pub displayed: Signal<Option<(String, String)>>,
    pub changing: Signal<bool>,
    pub error: Signal<Option<String>>,
    pub fields: Signal<[String; 3]>,
    revision: Signal<u64>,
    cannot: Signal<HashSet<String>>,
}

impl Default for Fit {
    fn default() -> Self {
        Self {
            sizing: signal(Sizing::Fit),
            room: signal((0.0, 0.0)),
            displayed: signal(None),
            changing: signal(false),
            error: signal(None),
            fields: signal(Sizing::Fit.fields()),
            revision: signal(0),
            cannot: signal(HashSet::new()),
        }
    }
}

impl Fit {
    pub fn reset(&self) {
        self.revision.update(|n| *n += 1);
        self.cannot.update(HashSet::clear);
        self.displayed.set(None);
        self.changing.set(false);
    }

    pub fn set(&self, wb: &Workbench, sizing: Sizing) {
        self.sizing.set(sizing);
        self.changing.set(false);
        self.error.set(None);
        sizing.write(wb);
    }

    pub fn preview(&self, wb: &Workbench, item: Item, room: (f32, f32), sizing: Sizing) {
        self.revision.update(|n| *n += 1);
        let stamp = self.revision.get_untracked();
        let key = item.key();
        if room.0 < 80.0 || room.1 < 80.0 || self.cannot.with_untracked(|all| all.contains(&key)) {
            return;
        }
        let Some(daemon) = wb.daemon() else {
            return;
        };
        let fit = self.clone();
        wb.task(async move {
            timer(Duration::from_millis(400)).await;
            if fit.revision.get_untracked() != stamp {
                return;
            }
            let result = daemon
                .call_in_order::<PlotRedraw>(redraw(
                    &item,
                    None,
                    "png",
                    sizing.inches(room),
                    true,
                    false,
                ))
                .await;
            if fit.revision.get_untracked() != stamp {
                return;
            }
            if let Ok(reply) = result {
                if let Some(png) = reply.png {
                    fit.displayed.set(Some((key, data_url("image/png", &png))));
                } else if !reply.can {
                    fit.cannot.update(|all| {
                        all.insert(key);
                    });
                }
            }
        });
    }
}
