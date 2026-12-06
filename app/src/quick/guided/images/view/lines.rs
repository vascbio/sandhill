//! What Positive cells and Positive areas share on their lines' page: the
//! marker pills, Set from and the group names switch above the histogram,
//! the footer's sentence and buttons, and the small words both use.

use std::collections::BTreeMap;

use nsh_core::prelude::*;
use sandhill_proto::CellThresholdMethod;

use super::super::area_facts::AreaLine;
use super::super::cells::LineDraft;
use super::super::facts::MarkerLine;
use super::super::words;
use super::{Act, Actions, Page, plain_bar, toggle};
use crate::look;
use crate::quick::guided::count;
use crate::quick::guided::view::{column, row, t};
use crate::quick::view::{gp, line, pill, small_button};
use crate::welcome::widgets::Kind;
use crate::workbench::Workbench;

/// What makes one step's lines page its own.
pub(super) struct Step {
    /// The start of its test ids: "positive", "areas".
    pub(super) id: &'static str,
    /// Otsu's Set from pill, the end of its test id, and how the footer
    /// says a line came from it.
    pub(super) otsu: (&'static str, &'static str, &'static str),
    /// Beside the group names switch.
    pub(super) note: &'static str,
    /// The footer's ask while a line isn't set, after "Set CD31’s line: ".
    pub(super) ask: &'static str,
    pub(super) show: fn(&Workbench, usize),
    /// The line given back to its source.
    pub(super) reset: fn(&Workbench, u32),
    pub(super) hide: fn(&Workbench, bool),
}

/// A marker's line as both steps have it.
pub(super) struct Line<'a> {
    pub(super) label: &'a str,
    pub(super) channel: u32,
    pub(super) suggestion: Option<f64>,
    pub(super) method: CellThresholdMethod,
    pub(super) weak: bool,
}

impl<'a> From<&'a MarkerLine> for Line<'a> {
    fn from(l: &'a MarkerLine) -> Self {
        Line {
            label: &l.label,
            channel: l.channel,
            suggestion: l.suggestion,
            method: l.method,
            weak: l.weak,
        }
    }
}

impl<'a> From<&'a AreaLine> for Line<'a> {
    fn from(l: &'a AreaLine) -> Self {
        Line {
            label: &l.label,
            channel: l.channel,
            suggestion: l.suggestion,
            method: l.method,
            weak: l.weak,
        }
    }
}

/// Marker pills, Set from, and the group names switch.
pub(super) fn controls(
    a: &Actions,
    s: &Step,
    lines: &[Line],
    shown: usize,
    drafts: &BTreeMap<u32, LineDraft>,
    hidden: bool,
) -> View {
    let p = gp();
    let id = s.id;
    let mut pills = row().gap(px(look::GAP_4));
    for (i, l) in lines.iter().enumerate() {
        let show = s.show;
        let pick = a.cells.act(move |wb| show(wb, i));
        pills = pills
            .child(pill(l.label, i == shown, move || pick()).test_id(&format!("{id}-marker-{i}")));
    }
    let l = &lines[shown];
    let by_eye = drafts.contains_key(&l.channel);
    let (channel, back) = (l.channel, s.reset);
    let reset = a.cells.act(move |wb| back(wb, channel));
    let control = l.method == CellThresholdMethod::Control && l.suggestion.is_some();
    let otsu = l.method == CellThresholdMethod::Otsu && l.suggestion.is_some();
    let reset2 = reset.clone();
    let (otsu_label, otsu_id, _) = s.otsu;
    let from = row()
        .gap(px(look::GAP_4))
        .child(t("Set from"))
        .child(
            pill("The control", control && !by_eye, move || {
                if control {
                    reset()
                }
            })
            .test_id(&format!("{id}-from-control")),
        )
        .child(
            pill(otsu_label, otsu && !by_eye, move || {
                if otsu {
                    reset2()
                }
            })
            .test_id(&format!("{id}-from-{otsu_id}")),
        )
        .child(pill("By eye", by_eye, || {}).test_id(&format!("{id}-by-eye")));
    let hide = s.hide;
    let flip = a.cells.with(move |wb, on: bool| hide(wb, on));
    column()
        .gap(px(look::GAP_6))
        .child(
            row()
                .child(t("Marker").w(px(110.0)).flex_none())
                .child(pills)
                .child(view().w(px(16.0)))
                .child(from),
        )
        .child(
            row()
                .child(view().w(px(110.0)).flex_none())
                .child(toggle(
                    hidden,
                    "Group names hidden",
                    &format!("{id}-hide-groups"),
                    move |on| flip(on),
                ))
                .child(t("Group names hidden"))
                .child(line(s.note, p.muted)),
        )
}

/// The footer's sentence once lines are saved.
pub(super) fn saved(n: usize) -> String {
    match n {
        1 => "The line is saved".into(),
        2 => "Both lines saved".into(),
        n => format!("All {n} lines saved"),
    }
}

/// The footer while the lines are set: the shown line's value (`value`)
/// or what to do, then Cancel (when `cancel` is given), Next Marker and
/// Save, which takes a click when `may_save` and every line is set.
#[allow(clippy::too_many_arguments)]
pub(super) fn footer(
    a: &Actions,
    s: &Step,
    lines: &[Line],
    shown: usize,
    value: Option<(f64, CellThresholdMethod)>,
    drafts: &BTreeMap<u32, LineDraft>,
    cancel: Option<Act>,
    save: Act,
    may_save: bool,
) -> View {
    let l = &lines[shown];
    let missing: Vec<&str> = lines
        .iter()
        .filter(|l| {
            !drafts.contains_key(&l.channel)
                && (l.suggestion.is_none() || l.weak && l.method == CellThresholdMethod::Otsu)
        })
        .map(|l| l.label)
        .collect();
    let message = match value {
        Some((v, m)) if !missing.contains(&l.label) => {
            let next = lines
                .get(shown + 1)
                .map(|n| format!(" {} is next.", n.label))
                .unwrap_or_default();
            let how = match m {
                CellThresholdMethod::Control => "from the control",
                CellThresholdMethod::Otsu => s.otsu.2,
                CellThresholdMethod::Manual => "set by eye",
            };
            format!("{}: {}, {how}.{next}", l.label, number(v))
        }
        _ => format!("Set {}’s line: {}", l.label, s.ask),
    };
    let id = s.id;
    let mut buttons = Vec::new();
    if let Some(back) = cancel {
        buttons.push(
            small_button("Cancel", Kind::Plain, true, move || back())
                .test_id(&format!("{id}-cancel")),
        );
    }
    if shown + 1 < lines.len() {
        let show = s.show;
        let next = a.cells.act(move |wb| show(wb, shown + 1));
        buttons.push(
            small_button("Next Marker", Kind::Plain, true, move || next())
                .test_id(&format!("{id}-next")),
        );
    }
    buttons.push(
        small_button(
            if lines.len() == 1 {
                "Save the Line"
            } else {
                "Save the Lines"
            },
            Kind::Primary,
            may_save && missing.is_empty(),
            move || save(),
        )
        .test_id(&format!("{id}-save")),
    );
    plain_bar(message, buttons)
}

pub(super) fn pct(v: f64) -> String {
    format!("{:.1}%", v * 100.0)
}

pub(super) fn number(v: f64) -> String {
    if v.abs() >= 100.0 {
        count(v.round() as u64)
    } else {
        words::number(v, 1)
    }
}

/// A line's value typed by hand ("1,250" or "0.8"), when it is a real
/// number: JSON writes infinity and NaN as null, which the daemon can't
/// read, so a typed "inf" would fail every request that carries the line.
pub(super) fn typed_value(text: &str) -> Option<f64> {
    text.trim()
        .replace(',', "")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

/// A marker's colour from Channels (never the accent).
pub(super) fn colour_of(page: &Page, channel: u32) -> AdaptiveColor {
    let ix = channel as usize;
    let chosen = page
        .imaging
        .channel_map
        .get(ix)
        .and_then(|m| m.colour.clone());
    let ch = page.imaging.fields.first().and_then(|f| f.channels.get(ix));
    super::data_colour(&super::channel_colour(ch, chosen.as_deref(), ix))
        .unwrap_or_else(|| look::both(0x2bff4f, 0x2bff4f))
}

#[cfg(test)]
mod tests {
    use super::typed_value;
    use proptest::prelude::*;

    proptest! {
        /// Every value a line's field takes is a real number
        /// (`docs/design/property-tests-plan.md`, section 3.1): whatever is
        /// typed, and a number typed with thousands separators reads as
        /// itself.
        #[test]
        fn a_typed_line_value_is_a_real_number(
            text in prop_oneof![
                prop::sample::select(vec![
                    "inf", "-inf", "+inf", "Infinity", "NaN", "nan", "1e999", "-1e400", "TP53", "",
                ])
                .prop_map(str::to_string),
                "[0-9,.e+-]{0,12}",
                any::<f64>().prop_map(|v| v.to_string()),
            ],
            whole in 0..10_000_000u64,
        ) {
            prop_assert!(typed_value(&text).is_none_or(f64::is_finite));
            let grouped = crate::quick::guided::count(whole);
            prop_assert_eq!(typed_value(&format!(" {grouped} ")), Some(whole as f64));
        }
    }

    #[test]
    fn a_typed_infinity_is_not_a_line() {
        for text in ["inf", "+inf", "-Infinity", "NaN", "1e999"] {
            assert_eq!(typed_value(text), None, "{text}");
        }
        assert_eq!(typed_value("1,250.5"), Some(1250.5));
    }
}
