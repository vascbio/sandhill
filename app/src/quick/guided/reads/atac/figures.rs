//! Read quality figures, drawn from the report's measurements without an R kernel.

use std::{collections::BTreeMap, fmt::Write};

use base64::Engine as _;
use nsh_core::prelude::*;
use sandhill_proto::{AtacQualitySample, D3_GROUPS, NPG_GROUPS};

use crate::guide::figures::{FIGURE_MAX_WIDTH, FIGURE_RATIO};
use crate::look;
use crate::quick::guided::view::{plot_grid, t};
use crate::quick::view::{gp, line};

const LEFT: f64 = 50.;
const TOP: f64 = 32.;
const WIDTH: f64 = 333.;
const HEIGHT: f64 = 215.;
const BOTTOM: f64 = TOP + HEIGHT;

struct Series<'a> {
    sample: &'a AtacQualitySample,
    group: &'a str,
    color: &'static str,
}

pub(super) fn grid(
    samples: &[AtacQualitySample],
    groups: &BTreeMap<&str, &str>,
    has_consensus: bool,
) -> View {
    let groups = samples.iter().map(|sample| {
        let name = sample.sample.as_str();
        groups.get(name).copied().unwrap_or(name)
    });
    let mut colors = BTreeMap::new();
    for group in groups.clone() {
        let i = colors.len();
        colors.entry(group).or_insert(i);
    }
    let palette = if colors.len() <= NPG_GROUPS.len() {
        &NPG_GROUPS
    } else {
        &D3_GROUPS
    };
    let data: Vec<_> = samples
        .iter()
        .zip(groups)
        .map(|(sample, group)| {
            let color = palette[colors[group] % palette.len()];
            Series {
                sample,
                group,
                color,
            }
        })
        .collect();
    let fragment_note = if samples.iter().all(|sample| !sample.paired) {
        "Fragment sizes need paired-end reads."
    } else {
        "Fragment sizes are unavailable."
    };
    let frip_note = if has_consensus {
        "FRiP is unavailable."
    } else {
        "FRiP needs two or more samples with peaks."
    };
    plot_grid(vec![
        chart(
            "Fragment sizes",
            "fragment-sizes",
            profiles(&data, Profile::Fragments),
            fragment_note,
        ),
        chart(
            "Signal around gene starts",
            "gene-starts",
            profiles(&data, Profile::Tss),
            "Signal around gene starts is unavailable.",
        ),
        chart(
            "Usable fragments per sample",
            "usable-fragments",
            bars(&data, Bars::Usable),
            "Usable fragments are unavailable.",
        ),
        chart(
            "FRiP per sample",
            "frip",
            bars(&data, Bars::Frip),
            frip_note,
        ),
    ])
}

/// The grey of a ChIP-seq control, in every figure (plan section 9).
const CONTROL_GREY: &str = "#8c8c8c";

/// ChIP-seq's four figures (drawn as `quality-ctcf` and `quality-k27`):
/// the fingerprint and the strand cross-correlation, controls in grey,
/// then reads in peaks and usable reads against ENCODE's lines.
pub(super) fn chip_grid(
    samples: &[AtacQualitySample],
    groups: &BTreeMap<&str, &str>,
    wide: bool,
) -> View {
    let mut colors = BTreeMap::new();
    for sample in samples.iter().filter(|s| s.control.is_none()) {
        let name = sample.sample.as_str();
        let group = groups.get(name).copied().unwrap_or(name);
        let i = colors.len();
        colors.entry(group).or_insert(i);
    }
    let palette = if colors.len() <= NPG_GROUPS.len() {
        &NPG_GROUPS
    } else {
        &D3_GROUPS
    };
    let data: Vec<_> = samples
        .iter()
        .map(|sample| match sample.control {
            Some(kind) => Series {
                sample,
                group: kind.label(),
                color: CONTROL_GREY,
            },
            None => {
                let name = sample.sample.as_str();
                let group = groups.get(name).copied().unwrap_or(name);
                Series {
                    sample,
                    group,
                    color: palette[colors[group] % palette.len()],
                }
            }
        })
        .collect();
    // Samples after controls, so each colour is drawn over the grey.
    let mut drawn: Vec<&Series<'_>> = data.iter().filter(|s| s.sample.control.is_some()).collect();
    drawn.extend(data.iter().filter(|s| s.sample.control.is_none()));
    let samples_only: Vec<Series<'_>> = data
        .iter()
        .filter(|s| s.sample.control.is_none())
        .map(|s| Series {
            sample: s.sample,
            group: s.group,
            color: s.color,
        })
        .collect();
    plot_grid(vec![
        chart(
            "Fingerprint",
            "fingerprint",
            fingerprint(&drawn),
            "The fingerprint is unavailable.",
        ),
        chart(
            "Strand cross-correlation",
            "cross-correlation",
            cross_correlation(&drawn),
            "The cross-correlation is unavailable.",
        ),
        chart(
            "Reads in peaks",
            "reads-in-peaks",
            bars(&samples_only, Bars::ChipFrip),
            "Reads in peaks need the merged peaks.",
        ),
        chart(
            "Usable reads",
            "usable-reads",
            bars(&data, Bars::ChipUsable { wide }),
            "Usable reads are unavailable.",
        ),
    ])
}

/// CUT&RUN's and CUT&Tag's four figures (`docs/design/chip-cut-plan.md`,
/// section 9; drawn as `quality-cuttag` and `quality-cutrun`, approved on
/// 2026-12-09): fragment sizes, duplicates, fragments in peaks, and usable
/// fragments, or the spike-in's share when one was named.
pub(super) fn cut_grid(
    samples: &[AtacQualitySample],
    groups: &BTreeMap<&str, &str>,
    cut_run: bool,
    mark: bool,
    spike: bool,
) -> View {
    let mut colors = BTreeMap::new();
    for sample in samples.iter().filter(|s| s.control.is_none()) {
        let name = sample.sample.as_str();
        let group = groups.get(name).copied().unwrap_or(name);
        let i = colors.len();
        colors.entry(group).or_insert(i);
    }
    let palette = if colors.len() <= NPG_GROUPS.len() {
        &NPG_GROUPS
    } else {
        &D3_GROUPS
    };
    let data: Vec<_> = samples
        .iter()
        .map(|sample| match sample.control {
            Some(kind) => Series {
                sample,
                group: kind.label(),
                color: CONTROL_GREY,
            },
            None => {
                let name = sample.sample.as_str();
                let group = groups.get(name).copied().unwrap_or(name);
                Series {
                    sample,
                    group,
                    color: palette[colors[group] % palette.len()],
                }
            }
        })
        .collect();
    let samples_only: Vec<Series<'_>> = data
        .iter()
        .filter(|s| s.sample.control.is_none())
        .map(|s| Series {
            sample: s.sample,
            group: s.group,
            color: s.color,
        })
        .collect();
    plot_grid(vec![
        chart(
            "Fragment sizes",
            "fragment-sizes",
            profiles(&samples_only, Profile::CutFragments),
            "Fragment sizes are unavailable.",
        ),
        chart(
            "Duplicates",
            "duplicates",
            bars(&data, Bars::Duplicates { cut_run }),
            "Duplicates are unavailable.",
        ),
        chart(
            "Fragments in peaks",
            "fragments-in-peaks",
            bars(&samples_only, Bars::CutFrip { mark }),
            "Fragments in peaks need the merged peaks.",
        ),
        if spike {
            chart(
                "Spike-in share",
                "spike-in-share",
                bars(&data, Bars::SpikeShare),
                "The spike-in’s reads are unavailable.",
            )
        } else {
            chart(
                "Usable fragments",
                "usable-fragments",
                bars(&data, Bars::CutUsable),
                "Usable fragments are unavailable.",
            )
        },
    ])
}

/// Legend order for ChIP-seq: the groups, then the controls' grey.
fn legend_order<'a>(drawn: &[&'a Series<'a>]) -> Vec<&'a Series<'a>> {
    let mut out: Vec<&Series<'_>> = drawn
        .iter()
        .copied()
        .filter(|s| s.sample.control.is_none())
        .collect();
    out.extend(drawn.iter().copied().filter(|s| s.sample.control.is_some()));
    out
}

fn fingerprint(drawn: &[&Series<'_>]) -> Option<String> {
    let traces: Vec<_> = drawn
        .iter()
        .filter(|s| s.sample.fingerprint.len() > 1)
        .collect();
    if traces.is_empty() {
        return None;
    }
    let x = |v: f64| LEFT + v.clamp(0., 1.) * WIDTH;
    let mut plot = Plot::start(1.);
    for series in &traces {
        let mut path = String::new();
        for (i, &(bins, reads)) in series.sample.fingerprint.iter().enumerate() {
            let command = if i == 0 { 'M' } else { 'L' };
            let _ = write!(
                path,
                "{command}{:.2},{:.2}",
                x(bins),
                plot.y(reads.clamp(0., 1.))
            );
        }
        let _ = write!(
            plot.svg,
            r#"<path d="{path}" fill="none" stroke="{}" stroke-width="1.3" stroke-opacity=".9"/>"#,
            series.color
        );
    }
    for i in 0..=4 {
        let v = f64::from(i) / 4.;
        plot.label(x(v), BOTTOM + 15., &format!("{}%", i * 25), "middle");
    }
    plot.label(
        LEFT + WIDTH / 2.,
        BOTTOM + 34.,
        "Genome, from the emptiest places to the fullest",
        "middle",
    );
    let legend = legend_order(&traces.iter().map(|s| **s).collect::<Vec<_>>());
    Some(plot.finish(
        &legend,
        "Share of the sample’s reads",
        [(0., "0".into()), (0.5, "50%".into()), (1., "100%".into())],
    ))
}

fn cross_correlation(drawn: &[&Series<'_>]) -> Option<String> {
    let traces: Vec<_> = drawn
        .iter()
        .filter(|s| s.sample.cross_correlation.len() > 1)
        .collect();
    if traces.is_empty() {
        return None;
    }
    let high = traces
        .iter()
        .flat_map(|s| s.sample.cross_correlation.iter().map(|&(shift, _)| shift))
        .max()
        .unwrap_or(400)
        .clamp(100, 500);
    let values = || {
        traces.iter().flat_map(|s| {
            s.sample
                .cross_correlation
                .iter()
                .filter(move |&&(shift, v)| (0..=high).contains(&shift) && v.is_finite())
                .map(|&(_, v)| v)
        })
    };
    let low_value = values().fold(f64::INFINITY, f64::min);
    let high_value = values().fold(f64::NEG_INFINITY, f64::max);
    if !low_value.is_finite() || high_value <= low_value {
        return None;
    }
    let span = (high_value - low_value) * 1.1;
    let x = |shift: i32| LEFT + f64::from(shift) / f64::from(high) * WIDTH;
    let mut plot = Plot::start(span);
    for series in &traces {
        let mut path = String::new();
        let mut first = true;
        for &(shift, v) in &series.sample.cross_correlation {
            if !(0..=high).contains(&shift) || !v.is_finite() {
                continue;
            }
            let command = if first { 'M' } else { 'L' };
            first = false;
            let _ = write!(
                path,
                "{command}{:.2},{:.2}",
                x(shift),
                plot.y(v - low_value)
            );
        }
        let _ = write!(
            plot.svg,
            r#"<path d="{path}" fill="none" stroke="{}" stroke-width="1.3" stroke-opacity=".9"/>"#,
            series.color
        );
    }
    let step = if high > 300 { 100 } else { 50 };
    for shift in (0..=high).step_by(step as usize) {
        plot.label(x(shift), BOTTOM + 15., &shift.to_string(), "middle");
    }
    plot.label(
        LEFT + WIDTH / 2.,
        BOTTOM + 34.,
        "Shift between the two strands (bases)",
        "middle",
    );
    let legend = legend_order(&traces.iter().map(|s| **s).collect::<Vec<_>>());
    let ticks = (0..=2).map(|i| {
        let offset = span / 1.1 * f64::from(i) / 2.;
        (offset, format!("{:.3}", low_value + offset))
    });
    Some(plot.finish(&legend, "Correlation", ticks))
}

fn chart(title: &str, id: &str, figure: Option<String>, note: &str) -> View {
    let p = gp();
    let mut frame = view()
        .w_full()
        .max_w(px(FIGURE_MAX_WIDTH))
        .aspect_ratio(FIGURE_RATIO)
        .items_center()
        .justify_center()
        .rounded(px(look::CONTROL_RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .overflow_hidden();
    if let Some(svg) = figure
        && let Ok(png) = crate::media::rasterize_svg_bytes(svg.as_bytes())
    {
        let url = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(png)
        );
        frame = frame.child(
            image(url)
                .w_full()
                .h_full()
                .object_fit(ResizeMode::Contain)
                .label(title.to_owned()),
        );
    } else {
        frame = frame.child(line(note, p.muted).px(px(look::GAP_8)).text_center());
    }
    view()
        .w_full()
        .items_center()
        .gap(px(look::GAP_2))
        .test_id(&format!("atac-figure-{id}"))
        .child(frame)
        .child(t(title).text_center())
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

struct Plot {
    svg: String,
    max: f64,
}

impl Plot {
    fn start(max: f64) -> Self {
        Self {
            svg: String::from(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="800" height="600" viewBox="0 0 400 300" font-family="Helvetica Neue, Arial, sans-serif" font-size="10"><rect width="400" height="300" fill="#fff"/>"##,
            ),
            max,
        }
    }

    fn y(&self, value: f64) -> f64 {
        BOTTOM - value / self.max * HEIGHT
    }

    fn label(&mut self, x: f64, y: f64, text: &str, anchor: &str) {
        let _ = write!(
            self.svg,
            r#"<text x="{x:.2}" y="{y:.2}" text-anchor="{anchor}">{}</text>"#,
            escape(text)
        );
    }

    fn finish(
        mut self,
        data: &[&Series<'_>],
        ylabel: &str,
        ticks: impl IntoIterator<Item = (f64, String)>,
    ) -> String {
        let _ = write!(
            self.svg,
            r#"<rect x="{LEFT}" y="{TOP}" width="{WIDTH}" height="{HEIGHT}" fill="none" stroke="black" stroke-width=".8"/><text transform="translate(12,{}) rotate(-90)" text-anchor="middle" font-size="11">{}</text>"#,
            TOP + HEIGHT / 2.,
            escape(ylabel)
        );
        for (value, label) in ticks {
            let y = self.y(value);
            let _ = write!(self.svg, r#"<path d="M46 {y:.2}H{LEFT}" stroke="black"/>"#);
            self.label(43., y + 3., &label, "end");
        }
        let mut legend = Vec::new();
        let mut x = LEFT;
        for series in data {
            if legend.contains(&series.group) {
                continue;
            }
            let name: String = series.group.chars().take(22).collect();
            let width = 26. + name.chars().count() as f64 * 5.8;
            if x + width > LEFT + WIDTH {
                break;
            }
            legend.push(series.group);
            let _ = write!(
                self.svg,
                r#"<rect x="{x:.2}" y="10" width="9" height="9" fill="{}"/>"#,
                series.color
            );
            self.label(x + 13., 19., &name, "start");
            x += width;
        }
        self.svg.push_str("</svg>");
        self.svg
    }
}

#[derive(Clone, Copy)]
enum Profile {
    Fragments,
    /// CUT&RUN and CUT&Tag: the 120-base line and one nucleosome shaded.
    CutFragments,
    Tss,
}

fn profiles<'a>(data: &'a [Series<'a>], kind: Profile) -> Option<String> {
    let (low, high) = match kind {
        Profile::Fragments | Profile::CutFragments => (0., 600.),
        Profile::Tss => (-2000., 2000.),
    };
    let x = |value| LEFT + (value - low) / (high - low) * WIDTH;
    let mut traces = Vec::new();
    for series in data {
        let points: Vec<_> = match kind {
            Profile::Fragments | Profile::CutFragments => {
                let peak = series
                    .sample
                    .fragment_sizes
                    .iter()
                    .map(|&(_, n)| n)
                    .max()
                    .unwrap_or_default();
                if peak == 0 {
                    continue;
                }
                series
                    .sample
                    .fragment_sizes
                    .iter()
                    .map(|&(i, n)| (f64::from(i), n as f64 / peak as f64))
                    .collect()
            }
            Profile::Tss => series
                .sample
                .tss_profile
                .iter()
                .map(|&(i, n)| (f64::from(i), n))
                .collect(),
        };
        let points: Vec<_> = points
            .into_iter()
            .filter(|&(i, n)| (low..=high).contains(&i) && n.is_finite() && n >= 0.)
            .collect();
        if !points.is_empty() {
            traces.push((series, points));
        }
    }
    if traces.is_empty() {
        return None;
    }
    let max = match kind {
        Profile::Fragments | Profile::CutFragments => 1.3,
        Profile::Tss => {
            traces
                .iter()
                .flat_map(|(_, p)| p.iter().map(|&(_, n)| n))
                .fold(1., f64::max)
                * 1.1
        }
    };
    let mut plot = Plot::start(max);
    if matches!(kind, Profile::Fragments | Profile::CutFragments) {
        let shaded: &[(f64, f64, &str)] = if matches!(kind, Profile::CutFragments) {
            &[(0., 120., "under 120"), (147., 294., "one nucleosome")]
        } else {
            &[
                (0., 100., "nucleosome-free"),
                (147., 294., "one nucleosome"),
            ]
        };
        for &(a, b, label) in shaded {
            let left = x(a);
            let width = x(b) - left;
            let _ = write!(
                plot.svg,
                r##"<rect x="{left:.2}" y="{TOP}" width="{width:.2}" height="{HEIGHT}" fill="#f1f1f1"/>"##
            );
            plot.label(left + width / 2., TOP + 11., label, "middle");
        }
    }
    for (series, points) in &traces {
        let mut path = String::new();
        for (i, &(pos, signal)) in points.iter().enumerate() {
            let command = if i == 0 { 'M' } else { 'L' };
            let _ = write!(path, "{command}{:.2},{:.2}", x(pos), plot.y(signal));
        }
        let _ = write!(
            plot.svg,
            r#"<path d="{path}" fill="none" stroke="{}" stroke-width="1.3" stroke-opacity=".9"/>"#,
            series.color
        );
    }
    let data: Vec<_> = traces.iter().map(|(series, _)| *series).collect();
    let (x_label, y_label, x_ticks, ticks) = match kind {
        Profile::Fragments | Profile::CutFragments => (
            "Fragment length (bases)",
            "Fragments (scaled)",
            (0..=6)
                .map(|i| (f64::from(i * 100), (i * 100).to_string()))
                .collect::<Vec<_>>(),
            vec![(0., "0".into()), (0.5, "0.5".into()), (1., "1".into())],
        ),
        Profile::Tss => (
            "Distance from the gene start",
            "Mean signal (reads per million)",
            (-2..=2)
                .map(|i| {
                    (
                        f64::from(i * 1000),
                        if i == 0 {
                            "start".into()
                        } else {
                            format!("{i} kb")
                        },
                    )
                })
                .collect(),
            (0..=4)
                .map(|i| {
                    let value = max * f64::from(i) / 4.;
                    (value, format!("{value:.1}"))
                })
                .collect(),
        ),
    };
    for (value, label) in x_ticks {
        plot.label(x(value), BOTTOM + 15., &label, "middle");
    }
    plot.label(LEFT + WIDTH / 2., BOTTOM + 34., x_label, "middle");
    Some(plot.finish(&data, y_label, ticks))
}

#[derive(Clone, Copy)]
enum Bars {
    Usable,
    Frip,
    /// ChIP-seq: each read once in the antibody's merged peaks.
    ChipFrip,
    /// ChIP-seq: usable reads against ENCODE's 20 million (45 for a wide
    /// mark), controls in grey.
    ChipUsable {
        wide: bool,
    },
    /// CUT&RUN and CUT&Tag: Picard's duplicates, the 20% line for CUT&RUN.
    Duplicates {
        cut_run: bool,
    },
    /// Fragments in the merged peaks, the 20% line for a histone mark.
    CutFrip {
        mark: bool,
    },
    /// Usable fragments against 3 and 1 million.
    CutUsable,
    /// The share of read pairs from the spike-in, the 0.2% line.
    SpikeShare,
}

fn bars(data: &[Series<'_>], kind: Bars) -> Option<String> {
    let measured: Vec<_> = data
        .iter()
        .map(|series| match kind {
            Bars::Usable => series
                .sample
                .usable_fragments
                .map(|n| n as f64 / 1_000_000.),
            Bars::Frip | Bars::ChipFrip => series.sample.frip.map(|n| n * 100.),
            Bars::ChipUsable { .. } | Bars::CutUsable => series
                .sample
                .usable_fragments
                .map(|n| n as f64 / 1_000_000.),
            Bars::Duplicates { .. } => series.sample.duplicates.map(|n| n * 100.),
            Bars::CutFrip { .. } => series.sample.frip.map(|n| n * 100.),
            Bars::SpikeShare => series.sample.spike_in_share.map(|n| n * 100.),
        })
        .collect();
    if measured.iter().all(Option::is_none) {
        return None;
    }
    let (minimum, ylabel, cuts) = match kind {
        Bars::Usable => {
            let label = if data.iter().all(|row| row.sample.paired) {
                "Usable fragments (millions)"
            } else if data.iter().all(|row| !row.sample.paired) {
                "Usable reads (millions)"
            } else {
                "Usable reads or fragments (millions)"
            };
            (
                35.,
                label,
                [(25., "25 million (ENCODE)"), (10., "10 million")],
            )
        }
        Bars::Frip => (
            50.,
            "Fragments in consensus regions (%)",
            [(30., "30%"), (20., "20%")],
        ),
        Bars::ChipFrip => (40., "Reads in peaks (%)", [(1., "1%"), (1., "")]),
        Bars::ChipUsable { wide: false } => (
            25.,
            "Usable reads (millions)",
            [(20., "20 million (ENCODE)"), (10., "10 million")],
        ),
        Bars::ChipUsable { wide: true } => (
            50.,
            "Usable reads (millions)",
            [(45., "45 million (ENCODE)"), (20., "20 million")],
        ),
        Bars::Duplicates { cut_run } => (
            25.,
            "Duplicates (%)",
            [(20., if cut_run { "20%" } else { "" }), (20., "")],
        ),
        Bars::CutFrip { mark } => (
            25.,
            "Fragments in peaks (%)",
            [(20., if mark { "20%" } else { "" }), (20., "")],
        ),
        Bars::CutUsable => (
            4.,
            "Usable fragments (millions)",
            [(3., "3 million"), (1., "1 million")],
        ),
        Bars::SpikeShare => (
            1.,
            "Reads from the spike-in (%)",
            [(0.2, "0.2%"), (0.2, "")],
        ),
    };
    let max = measured.iter().flatten().copied().fold(minimum, f64::max);
    let mut plot = Plot::start(max);
    let width = WIDTH / data.len() as f64;
    // Names longer than a bar is wide (ENCODE's GM12878_CTCF_rep1 on the
    // CTCF run, 2026-12-08) slant under it instead of running together.
    let slanted = data
        .iter()
        .any(|series| series.sample.sample.chars().count() as f64 * 5.6 > width);
    let label_every = if slanted {
        data.len().div_ceil(12)
    } else {
        data.len().div_ceil(5)
    };
    for (i, (series, value)) in data.iter().zip(measured).enumerate() {
        let x = LEFT + (i as f64 + 0.2) * width;
        if let Some(value) = value {
            let y = plot.y(value);
            let _ = write!(
                plot.svg,
                r#"<rect x="{x:.2}" y="{y:.2}" width="{:.2}" height="{:.2}" fill="{}"/>"#,
                width * 0.6,
                BOTTOM - y,
                series.color
            );
        }
        if i % label_every == 0 && slanted {
            let name = middle_cut(&series.sample.sample, 18);
            let (lx, ly) = (x + width * 0.3, BOTTOM + 9.);
            let _ = write!(
                plot.svg,
                r#"<text x="{lx:.2}" y="{ly:.2}" font-size="8" text-anchor="end" transform="rotate(-30 {lx:.2} {ly:.2})">{}</text>"#,
                escape(&name)
            );
        } else if i % label_every == 0 {
            // Unslanted, every name fits under its bar: kept whole (the
            // CUT&Tag tutorial's K562_K27me3_rep1 and _rep2 both read
            // K562_K27me3_rep when cut at 15).
            plot.label(
                x + width * 0.3,
                BOTTOM + 15.,
                &series.sample.sample,
                "middle",
            );
        }
    }
    for (value, label) in cuts {
        if label.is_empty() {
            continue;
        }
        let y = plot.y(value);
        let end = LEFT + WIDTH;
        let _ = write!(
            plot.svg,
            r##"<path d="M{LEFT} {y:.2}H{end}" stroke="#777" stroke-dasharray="4 3"/><text x="{}" y="{}" font-weight="700" text-anchor="end" fill="#444" stroke="#fff" stroke-width="2" paint-order="stroke">{label}</text>"##,
            end - 3.,
            y - 4.
        );
    }
    // Small scales (a spike-in's share, a few million fragments) get a
    // tick at each whole number.
    let step = if max <= 10. {
        1
    } else {
        ((max / 50.).ceil() as usize).max(1) * 10
    };
    Some(
        plot.finish(
            &data.iter().collect::<Vec<_>>(),
            ylabel,
            (0..=max as usize)
                .step_by(step)
                .map(|n| (n as f64, n.to_string())),
        ),
    )
}

/// A long name shortened in its middle, so replicates' endings (`_rep1`,
/// `_rep2`) still tell them apart.
fn middle_cut(name: &str, most: usize) -> String {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= most {
        return name.to_owned();
    }
    let tail = (most - 1) / 2;
    let head = most - 1 - tail;
    chars[..head]
        .iter()
        .chain(std::iter::once(&'…'))
        .chain(&chars[chars.len() - tail..])
        .collect()
}

#[cfg(test)]
mod middle_cut_tests {
    #[test]
    fn a_long_name_keeps_its_replicate_number() {
        assert_eq!(
            super::middle_cut("K562_K27me3_rep1", 18),
            "K562_K27me3_rep1"
        );
        let cut = super::middle_cut("GM12878_H3K27me3_input_rep2", 18);
        assert_eq!(cut.chars().count(), 18);
        assert!(
            cut.starts_with("GM12878_") && cut.ends_with("_rep2"),
            "{cut}"
        );
    }
}
