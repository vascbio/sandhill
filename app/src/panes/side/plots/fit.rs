use std::{collections::HashSet, time::Duration};

use nsh_core::prelude::*;
use sandhill_proto::PlotRedraw;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::Item;
use crate::plot_window::redraw;
use crate::{
    settings,
    workbench::{Workbench, data_url},
};

/// The size the newest plot in Plots is shown at. As drawn, the default
/// (Juanjose, 2026-12-04), shows the picture its session drew and never
/// asks for it again; Fit and a fixed size have it drawn again at their
/// size once the pane settles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub(super) enum Sizing {
    #[default]
    Drawn,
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
            Self::Drawn => "As drawn".into(),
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

    /// The size, in inches and dpi, to have the newest plot drawn again at
    /// in a pane of `room` points; none As drawn, which never asks, or in
    /// a pane too small to draw in.
    fn redraw_inches(self, room: (f32, f32)) -> Option<(f64, f64, u32)> {
        let (w, h, dpi) = match self {
            Self::Drawn => return None,
            _ if room.0 < 80.0 || room.1 < 80.0 => return None,
            Self::Fit => (f64::from(room.0) / 96.0, f64::from(room.1) / 96.0, 144),
            Self::Fixed { width, height, dpi } => (width, height, dpi),
        };
        let dpi = f64::from(dpi).min(1400.0 / w.max(h)).max(36.0) as u32;
        Some((w, h, dpi))
    }

    pub fn fields(self) -> [String; 3] {
        let (w, h, dpi) = match self {
            Self::Drawn | Self::Fit => (7.0, 5.0, 300),
            Self::Fixed { width, height, dpi } => (width, height, dpi),
        };
        [w.to_string(), h.to_string(), dpi.to_string()]
    }

    pub fn read(wb: &Workbench) -> Self {
        let project = wb.project_path().unwrap_or_default();
        Self::from_saved(&settings::side_preference("plotSizing")[&wb.host][&project])
    }

    /// A project's saved entry, which Export's sizes share (with no
    /// `mode`): Fit or a fixed size only where one was picked, so a choice
    /// saved before As drawn was the default stays; As drawn otherwise.
    fn from_saved(saved: &Value) -> Self {
        match saved["mode"].as_str() {
            Some("fit") => Self::Fit,
            Some("fixed") => match serde_json::from_value(saved.clone()) {
                Ok(Self::Fixed { width, height, dpi }) => {
                    Self::fixed(width, height, dpi).unwrap_or_default()
                }
                _ => Self::default(),
            },
            _ => Self::default(),
        }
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
    /// How many times the newest plot was asked to be drawn again, for
    /// the checks.
    pub redraws: Signal<u32>,
    revision: Signal<u64>,
    cannot: Signal<HashSet<String>>,
}

impl Default for Fit {
    fn default() -> Self {
        Self {
            sizing: signal(Sizing::default()),
            room: signal((0.0, 0.0)),
            displayed: signal(None),
            changing: signal(false),
            error: signal(None),
            fields: signal(Sizing::default().fields()),
            redraws: signal(0),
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
        if sizing == Sizing::Drawn {
            self.revision.update(|n| *n += 1);
            self.show_as_drawn();
        }
        self.sizing.set(sizing);
        self.changing.set(false);
        self.error.set(None);
        sizing.write(wb);
    }

    /// The picture as its session drew it, not one drawn again; left alone
    /// when it already shows, so a resize doesn't rebuild it.
    fn show_as_drawn(&self) {
        if self.displayed.with_untracked(Option::is_some) {
            self.displayed.set(None);
        }
    }

    pub fn preview(&self, wb: &Workbench, item: Item, room: (f32, f32), sizing: Sizing) {
        // First, so a redraw still waiting for the pane to settle is
        // dropped whatever the size is now.
        self.revision.update(|n| *n += 1);
        let stamp = self.revision.get_untracked();
        let key = item.key();
        let Some(inches) = sizing.redraw_inches(room) else {
            if sizing == Sizing::Drawn {
                self.show_as_drawn();
            }
            return;
        };
        if self.cannot.with_untracked(|all| all.contains(&key)) {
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
            fit.redraws.update(|n| *n += 1);
            let result = daemon
                .call_in_order::<PlotRedraw>(redraw(&item, None, "png", inches, true, false))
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

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::Sizing;

    /// A pane of 640 × 480 points, large enough to draw in.
    const ROOM: (f32, f32) = (640.0, 480.0);

    #[test]
    fn plots_show_as_drawn_by_default_and_ask_for_no_redraw() {
        assert_eq!(Sizing::default(), Sizing::Drawn);
        assert_eq!(Sizing::default().label(), "As drawn");
        for room in [ROOM, (80.0, 80.0), (2000.0, 1400.0), (10.0, 10.0)] {
            assert_eq!(Sizing::Drawn.redraw_inches(room), None, "{room:?}");
        }
    }

    #[test]
    fn fit_and_a_fixed_size_still_redraw() {
        let (w, h, dpi) = Sizing::Fit.redraw_inches(ROOM).unwrap();
        assert_eq!((w, h), (640.0 / 96.0, 480.0 / 96.0));
        assert_eq!(dpi, 144);
        let fixed = Sizing::fixed(7.0, 5.0, 300).unwrap();
        assert_eq!(fixed.redraw_inches(ROOM), Some((7.0, 5.0, 200)));
        // A pane too small to draw in waits, as before.
        assert_eq!(Sizing::Fit.redraw_inches((79.0, 480.0)), None);
    }

    #[test]
    fn a_saved_choice_stays_and_no_choice_is_as_drawn() {
        let fixed = Sizing::fixed(3.5, 3.0, 300).unwrap();
        // Export's own sizes share the entry, without a `mode`.
        let export = json!({"unit": "in", "exportDpi": 300, "widthIn": 7.0, "heightIn": 5.0});
        let cases = [
            (Value::Null, Sizing::Drawn),
            (json!({}), Sizing::Drawn),
            (export.clone(), Sizing::Drawn),
            (json!({"mode": "drawn"}), Sizing::Drawn),
            (
                json!({"mode": "fit", "unit": "in", "exportDpi": 300}),
                Sizing::Fit,
            ),
            (
                json!({"mode": "fixed", "width": 3.5, "height": 3.0, "dpi": 300, "unit": "cm"}),
                fixed,
            ),
            // Out of range, as a hand-edited file might be.
            (
                json!({"mode": "fixed", "width": 500.0, "height": 3.0, "dpi": 300}),
                Sizing::Drawn,
            ),
            (json!({"mode": "elsewhere"}), Sizing::Drawn),
        ];
        for (saved, sizing) in cases {
            assert_eq!(Sizing::from_saved(&saved), sizing, "{saved}");
        }
        // Each choice reads back as written, over Export's keys too.
        for sizing in [Sizing::Drawn, Sizing::Fit, fixed] {
            let mut entry = export.as_object().unwrap().clone();
            entry.extend(json!(sizing).as_object().unwrap().clone());
            assert_eq!(Sizing::from_saved(&Value::Object(entry)), sizing);
        }
    }
}
