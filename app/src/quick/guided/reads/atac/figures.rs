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
    Tss,
}

fn profiles<'a>(data: &'a [Series<'a>], kind: Profile) -> Option<String> {
    let (low, high) = match kind {
        Profile::Fragments => (0., 600.),
        Profile::Tss => (-2000., 2000.),
    };
    let x = |value| LEFT + (value - low) / (high - low) * WIDTH;
    let mut traces = Vec::new();
    for series in data {
        let points: Vec<_> = match kind {
            Profile::Fragments => {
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
        Profile::Fragments => 1.3,
        Profile::Tss => {
            traces
                .iter()
                .flat_map(|(_, p)| p.iter().map(|&(_, n)| n))
                .fold(1., f64::max)
                * 1.1
        }
    };
    let mut plot = Plot::start(max);
    if matches!(kind, Profile::Fragments) {
        for (a, b, label) in [
            (0., 100., "nucleosome-free"),
            (147., 294., "one nucleosome"),
        ] {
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
        Profile::Fragments => (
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
}

fn bars(data: &[Series<'_>], kind: Bars) -> Option<String> {
    let measured: Vec<_> = data
        .iter()
        .map(|series| match kind {
            Bars::Usable => series
                .sample
                .usable_fragments
                .map(|n| n as f64 / 1_000_000.),
            Bars::Frip => series.sample.frip.map(|n| n * 100.),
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
    };
    let max = measured.iter().flatten().copied().fold(minimum, f64::max);
    let mut plot = Plot::start(max);
    let width = WIDTH / data.len() as f64;
    let label_every = data.len().div_ceil(5);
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
        if i % label_every == 0 {
            let name: String = series.sample.sample.chars().take(15).collect();
            plot.label(x + width * 0.3, BOTTOM + 15., &name, "middle");
        }
    }
    for (value, label) in cuts {
        let y = plot.y(value);
        let end = LEFT + WIDTH;
        let _ = write!(
            plot.svg,
            r##"<path d="M{LEFT} {y:.2}H{end}" stroke="#777" stroke-dasharray="4 3"/><text x="{}" y="{}" font-weight="700" text-anchor="end" fill="#444" stroke="#fff" stroke-width="2" paint-order="stroke">{label}</text>"##,
            end - 3.,
            y - 4.
        );
    }
    let step = ((max / 50.).ceil() as usize).max(1) * 10;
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
