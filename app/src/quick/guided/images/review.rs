//! sandhill-imaging's review before it is made (Juanjose, 2026-12-01,
//! questions 485, 486 and 491; drawn as `r-mac`, `r-server` and
//! `v-review`): what it installs and each licence, the graphics-chip line
//! (question 473), the size and time from the pin (measured on Apple
//! silicon, estimates for Linux), the tool, where it goes and the command.
//! Shown in Your images the first time, and in a microscope file's tab
//! from Files.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{ImagingReview, PlannedPackage, ReadsToolsState, SystemStats};

use crate::look;
use crate::quick::guided::reads::view::{review_box, tick};
use crate::quick::guided::view::{prose, row, t};
use crate::quick::single_cell::python::download::decimal_size;
use crate::quick::view::{gp, line, small_button};
use crate::welcome::widgets::Kind;

/// What the review shows.
pub struct ReviewPage<'a> {
    pub review: &'a ImagingReview,
    /// "This Mac" or the server's name.
    pub device: &'a str,
    pub server: bool,
    pub stats: Option<&'a SystemStats>,
    pub show_command: bool,
    pub show_all: bool,
    pub allow_node: bool,
}

pub type Act = Rc<dyn Fn()>;

pub struct ReviewActions {
    pub command: Act,
    pub all: Act,
    pub allow: Rc<dyn Fn(bool)>,
}

/// The packages the review names first, each line with what it is for.
const NAMED: [(&[&str], &str); 8] = [
    (&["python"], ""),
    (&["tifffile", "imagecodecs"], "TIFF and OME-TIFF"),
    (&["czifile"], "Zeiss .czi"),
    (&["liffile"], "Leica .lif, .lof, .xlef"),
    (&["nd2"], "Nikon .nd2, without Nikon’s software"),
    (&["oirfile", "oiffile"], "Olympus .oir"),
    (&["zarr", "ome-zarr"], "large pictures, read level by level"),
    (&["scipy", "scikit-image"], "the quality checks"),
];

/// A licence as the review says it: "BSD-3" for BSD-3-Clause.
pub fn short_licence(id: &str) -> String {
    match id {
        "BSD-3-Clause" => "BSD-3".into(),
        "BSD-2-Clause" => "BSD-2".into(),
        "Python-2.0" | "PSF-2.0" => "PSF".into(),
        other => other.into(),
    }
}

fn find<'a>(review: &'a ImagingReview, name: &str) -> Option<&'a PlannedPackage> {
    review
        .tools
        .pinned_packages
        .iter()
        .chain(review.tools.plan.packages.iter())
        .find(|p| p.name.eq_ignore_ascii_case(name))
}

/// "Python 3.12", "tifffile 2026.11.26".
fn named_version(review: &ImagingReview, name: &str) -> Option<String> {
    let p = find(review, name)?;
    let version = p.version.clone().unwrap_or_default();
    if name == "python" {
        let short: Vec<&str> = version.split('.').take(2).collect();
        return Some(format!("Python {}", short.join(".")));
    }
    Some(format!("{} {version}", p.name).trim().to_string())
}

fn licence_of(review: &ImagingReview, names: &[&str]) -> String {
    let mut seen: Vec<String> = Vec::new();
    for name in names {
        if let Some(id) = review.licences.get(*name) {
            let short = short_licence(id);
            if !seen.contains(&short) {
                seen.push(short);
            }
        }
    }
    seen.join(", ")
}

/// The named lines: (what, licence). A pin without a package skips it.
pub fn named_lines(review: &ImagingReview) -> Vec<(String, String)> {
    NAMED
        .iter()
        .filter_map(|(names, purpose)| {
            let present: Vec<&str> = names
                .iter()
                .copied()
                .filter(|n| find(review, n).is_some())
                .collect();
            if present.is_empty() {
                return None;
            }
            let versions: Vec<String> = present
                .iter()
                .filter_map(|n| named_version(review, n))
                .collect();
            let what = crate::quick::guided::reads::pipeline::words::listed(&versions);
            let purpose = if present.contains(&"oiffile") {
                format!("{purpose}, .oib, .oif")
            } else {
                (*purpose).to_string()
            };
            let what = if purpose.is_empty() {
                what
            } else {
                format!("{what}: {purpose}")
            };
            Some((what, licence_of(review, &present)))
        })
        .collect()
}

/// Every pinned package with its licence, for Show All.
pub fn all_lines(review: &ImagingReview) -> Vec<(String, String)> {
    review
        .tools
        .pinned_packages
        .iter()
        .map(|p| {
            (
                format!("{} {}", p.name, p.version.clone().unwrap_or_default())
                    .trim()
                    .to_string(),
                review
                    .licences
                    .get(&p.name)
                    .map(|l| short_licence(l))
                    .unwrap_or_default(),
            )
        })
        .collect()
}

/// "and the rest of Sandhill’s tested list (numpy, pandas…)".
pub fn rest_line(review: &ImagingReview) -> String {
    let named: Vec<&str> = NAMED.iter().flat_map(|(n, _)| n.iter().copied()).collect();
    let examples: Vec<&str> = ["numpy", "scipy", "pandas", "shapely", "pillow"]
        .into_iter()
        .filter(|n| !named.contains(n) && find(review, n).is_some())
        .collect();
    if examples.is_empty() {
        "and the rest of Sandhill’s tested list".into()
    } else {
        format!(
            "and the rest of Sandhill’s tested list ({}…)",
            examples.join(", ")
        )
    }
}

/// The review's first line.
pub fn head(review: &ImagingReview, device: &str) -> String {
    let python = named_version(review, "python").unwrap_or_else(|| "Python".into());
    if review.tools.plan.state == ReadsToolsState::NeedsRepair {
        return format!(
            "Repair sandhill-imaging on {device}: {python} and the readers for microscope files, at the versions Sandhill tested."
        );
    }
    format!(
        "Make sandhill-imaging on {device}: {python} and the readers for microscope files, at the versions Sandhill tested."
    )
}

pub const WHY: &str = "Why: Your images reads each file’s channels and settings with it, and Image quality checks the pixels. Your own Python and Sandhill’s other environments stay as they are.";
pub const CODECS: &str = "imagecodecs bundles decoders under their own permissive licences; CZI’s JPEG XR decoder is Microsoft’s jxrlib (BSD-2 style). Nothing here is under non-commercial terms.";
pub const TOOL: &str = "Tool: micromamba, from conda-forge only, for Apple silicon and Intel or AMD Linux. Pinned by Sandhill: these versions move only after Sandhill’s tests pass with the new ones, and you see what changed.";

/// The graphics-chip line (question 473).
pub fn chip_line(device: &str, server: bool, stats: Option<&SystemStats>) -> String {
    if server {
        let cores = stats
            .map(|s| format!(" ({} cores)", s.cpu.cores))
            .unwrap_or_default();
        return format!(
            "{device}: reading and checking use its processor{cores}. Find the cells will use the processor too; an NVIDIA card only if you ask, later, with NVIDIA’s licence shown first."
        );
    }
    let chip = stats.and_then(|s| {
        s.gpus
            .first()
            .map(|g| g.name.clone())
            .filter(|n| !n.trim().is_empty() && n != "Apple GPU")
            .or_else(|| (!s.cpu.model.trim().is_empty()).then(|| s.cpu.model.clone()))
    });
    let chip = chip.map(|c| format!(" ({c})")).unwrap_or_default();
    format!(
        "This Mac’s graphics chip{chip} is for finding cells: Find the cells adds PyTorch and InstanSeg’s model then, about 1 GB, asked first. Reading and checking the images use the processor."
    )
}

/// "about 24 seconds", "about 2 minutes".
pub fn duration_words(seconds: f64) -> String {
    let s = seconds.round().max(1.0) as u64;
    if s < 60 {
        format!("about {s} {}", if s == 1 { "second" } else { "seconds" })
    } else {
        let m = (seconds / 60.0).round().max(1.0) as u64;
        format!("about {m} {}", if m == 1 { "minute" } else { "minutes" })
    }
}

/// "About 192 MB to download, 948 MB on disk · 812 GB free · about 24
/// seconds", and whether those are estimates.
pub fn size_line(review: &ImagingReview) -> (String, Option<bool>) {
    let mut parts = Vec::new();
    let estimated = match &review.measurement {
        Some(m) => {
            parts.push(format!(
                "About {} to download, {} on disk",
                decimal_size(m.download_bytes),
                decimal_size(m.installed_bytes)
            ));
            Some(m.estimated)
        }
        None => {
            parts.push(format!(
                "About {} to download",
                decimal_size(review.tools.plan.download_bytes)
            ));
            None
        }
    };
    if let Some(space) = &review.tools.space {
        parts.push(format!("{} free", decimal_size(space.free_bytes)));
    }
    if let Some(m) = &review.measurement {
        parts.push(duration_words(m.seconds));
    }
    (parts.join(" · "), estimated)
}

/// The line under the size: measured, or estimates.
pub fn size_note(estimated: Option<bool>) -> &'static str {
    match estimated {
        Some(false) => "Measured when Sandhill pinned it, on this kind of computer.",
        Some(true) => {
            "Estimates for this kind of computer, from conda-forge’s records, until it is made here."
        }
        None => "Sizes and times are estimates until they are measured on this kind of computer.",
    }
}

/// "Made in Sandhill’s own folder on This Mac, beside its other
/// environments; Check and Repair is on R and Python in Settings."
pub fn place_line(device: &str) -> String {
    format!(
        "Made in Sandhill’s own folder on {device}, beside its other environments; Check and Repair is on R and Python in Settings."
    )
}

/// "Your images are read on This Mac and never sent anywhere."
pub fn privacy_line(device: &str) -> String {
    format!("Your images are read on {device} and never sent anywhere.")
}

pub fn section(title: &str) -> Text {
    let p = gp();
    line(title, p.muted)
        .font_weight(FontWeight::SEMIBOLD)
        .pt(px(look::GAP_4))
}

pub fn package_row(what: String, licence: String) -> View {
    let p = gp();
    view()
        .flex_row()
        .gap(px(look::GAP_6))
        .child(t(what).flex_1().min_w(px(0.0)))
        .child(line(licence, p.muted).flex_none().pl(px(look::GAP_12)))
}

/// The review's box.
pub fn review_view(page: &ReviewPage, a: &ReviewActions) -> View {
    let p = gp();
    let r = page.review;
    let mut packages = view().pl(px(look::GAP_12)).gap(px(look::GAP_2));
    let lines = if page.show_all {
        all_lines(r)
    } else {
        named_lines(r)
    };
    for (what, licence) in lines {
        packages = packages.child(package_row(what, licence));
    }
    let all = a.all.clone();
    packages = packages.child(
        view()
            .flex_row()
            .gap(px(look::GAP_4))
            .child(line(
                if page.show_all {
                    "Sandhill’s tested list ·".to_string()
                } else {
                    format!("{} ·", rest_line(r))
                },
                p.muted,
            ))
            .child(
                line(
                    if page.show_all {
                        "Show Fewer"
                    } else {
                        "Show All"
                    },
                    p.text,
                )
                .cursor_pointer()
                .test_id("imaging-review-all")
                .on_press(move || all()),
            ),
    );
    let (size, estimated) = size_line(r);
    let command = a.command.clone();
    let mut b = review_box("imaging-review")
        .child(t(head(r, page.device)).font_weight(FontWeight::MEDIUM))
        .child(prose(WHY))
        .child(section("What it installs"))
        .child(packages)
        .child(prose(CODECS))
        .child(section("Graphics chip"))
        .child(crate::quick::guided::reads::view::ok_line(chip_line(
            page.device,
            page.server,
            page.stats,
        )))
        .child(section("In all"))
        .child(t(size).test_id("imaging-review-size"))
        .child(prose(size_note(estimated)))
        .child(prose(TOOL))
        .child(prose(privacy_line(page.device)))
        .child(
            row()
                .child(prose(place_line(page.device)).flex_1().min_w(px(0.0)))
                .child(
                    small_button(
                        if page.show_command {
                            "Hide the Command"
                        } else {
                            "Show the Command"
                        },
                        Kind::Plain,
                        true,
                        move || command(),
                    )
                    .test_id("imaging-review-command"),
                ),
        );
    if page.show_command {
        let commands: Vec<String> = r
            .tools
            .plan
            .steps
            .iter()
            .map(|s| s.command.clone())
            .filter(|c| !c.is_empty())
            .collect();
        b = b.child(
            view()
                .p(px(look::GAP_8))
                .rounded(px(look::CONTROL_RADIUS))
                .bg(p.ink(look::ROW_HOVER))
                .child(
                    text(if commands.is_empty() {
                        "micromamba create, from Sandhill’s tested list".to_string()
                    } else {
                        commands.join("\n")
                    })
                    .font_family(look::mono_family)
                    .text_size(move || px(look::small()))
                    .select_text(),
                ),
        );
    }
    if let Some(tool) = &r.scheduler {
        let allow = a.allow.clone();
        b = b.child(
            row()
                .child(tick(
                    Some(page.allow_node),
                    true,
                    "I'm allowed to run this here",
                    move |on| allow(on),
                ))
                .child(t(format!(
                    "I’m allowed to run this here (this server has {tool}: its login node may be for logging in only)."
                ))),
        );
    }
    for problem in &r.tools.problems {
        b = b.child(line(problem.clone(), p.err));
    }
    b
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::BTreeMap;

    use sandhill_proto::{
        CpuStats, GpuStats, GpuStatus, ImagingMeasurement, ReadsSpace, ReadsToolsPlan,
        ReadsToolsReview,
    };

    use super::*;

    fn package(name: &str, version: &str) -> PlannedPackage {
        PlannedPackage {
            name: name.into(),
            spec: format!("{name}={version}"),
            source: "conda-forge".into(),
            version: Some(version.into()),
        }
    }

    pub(crate) fn review(estimated: bool) -> ImagingReview {
        let pinned = vec![
            package("python", "3.12.16"),
            package("tifffile", "2026.11.26"),
            package("imagecodecs", "2026.11.11"),
            package("czifile", "2026.11.26"),
            package("liffile", "2026.11.12"),
            package("nd2", "0.12.0"),
            package("oirfile", "2026.10.22"),
            package("zarr", "3.4.2"),
            package("numpy", "2.5.5"),
            package("scipy", "1.18.1"),
            package("pandas", "3.1.2"),
        ];
        let licences: BTreeMap<String, String> = [
            ("python", "Python-2.0"),
            ("tifffile", "BSD-3-Clause"),
            ("imagecodecs", "BSD-3-Clause"),
            ("czifile", "BSD-3-Clause"),
            ("liffile", "BSD-3-Clause"),
            ("nd2", "BSD-3-Clause"),
            ("oirfile", "BSD-3-Clause"),
            ("zarr", "MIT"),
            ("numpy", "BSD-3-Clause"),
            ("scipy", "BSD-3-Clause"),
            ("pandas", "BSD-3-Clause"),
        ]
        .into_iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        ImagingReview {
            tools: ReadsToolsReview {
                plan: ReadsToolsPlan {
                    name: "sandhill-imaging".into(),
                    folder: "envs/sandhill-imaging".into(),
                    tool: "Micromamba".into(),
                    state: ReadsToolsState::NotInstalled,
                    packages: Vec::new(),
                    download_bytes: 200_000_000,
                    installed_bytes: 948_114_432,
                    steps: Vec::new(),
                },
                review: Some("token".into()),
                space: Some(ReadsSpace {
                    path: "/".into(),
                    purposes: Vec::new(),
                    free_bytes: 812_000_000_000,
                    reserve_bytes: 0,
                    needed_bytes: 0,
                    enough: true,
                }),
                bytes: 0,
                in_use: false,
                installed: None,
                pinned_packages: pinned,
                differences: Vec::new(),
                problems: Vec::new(),
            },
            licences,
            measurement: Some(if estimated {
                ImagingMeasurement {
                    download_bytes: 246_538_309,
                    installed_bytes: 1_215_980_706,
                    seconds: 31.0,
                    estimated: true,
                }
            } else {
                ImagingMeasurement {
                    download_bytes: 192_228_814,
                    installed_bytes: 948_114_432,
                    seconds: 23.54,
                    estimated: false,
                }
            }),
            scheduler: None,
        }
    }

    #[test]
    fn the_review_names_the_readers_with_their_licences() {
        let r = review(false);
        let lines = named_lines(&r);
        assert_eq!(lines[0], ("Python 3.12".to_string(), "PSF".to_string()));
        assert_eq!(
            lines[1],
            (
                "tifffile 2026.11.26 and imagecodecs 2026.11.11: TIFF and OME-TIFF".to_string(),
                "BSD-3".to_string()
            )
        );
        assert!(
            lines
                .iter()
                .any(|(what, _)| what == "nd2 0.12.0: Nikon .nd2, without Nikon’s software")
        );
        assert!(
            lines
                .iter()
                .any(|(what, l)| what.starts_with("zarr 3.4.2") && l == "MIT")
        );
        assert!(
            lines
                .iter()
                .any(|(what, _)| what == "scipy 1.18.1: the quality checks")
        );
        assert_eq!(
            rest_line(&r),
            "and the rest of Sandhill’s tested list (numpy, pandas…)"
        );
        assert_eq!(
            head(&r, "This Mac"),
            "Make sandhill-imaging on This Mac: Python 3.12 and the readers for microscope files, at the versions Sandhill tested."
        );
    }

    #[test]
    fn sizes_come_from_the_pin_and_linux_says_estimates() {
        let (mac, estimated) = size_line(&review(false));
        assert_eq!(
            mac,
            "About 192 MB to download, 948 MB on disk · 812 GB free · about 24 seconds"
        );
        assert_eq!(
            size_note(estimated),
            "Measured when Sandhill pinned it, on this kind of computer."
        );
        let (linux, estimated) = size_line(&review(true));
        assert!(linux.starts_with("About 247 MB to download, 1.2 GB on disk"));
        assert!(size_note(estimated).starts_with("Estimates"));
        assert_eq!(duration_words(31.0), "about 31 seconds");
        assert_eq!(duration_words(0.6), "about 1 second");
        assert_eq!(duration_words(130.0), "about 2 minutes");
    }

    #[test]
    fn the_chip_line_names_the_mac_s_chip_or_the_server_s_cores() {
        let stats: SystemStats = serde_json::from_value(serde_json::json!({
            "cpu": {"cores": 12, "model": "Apple M3 Pro"},
            "gpus": [{"name": "Apple M3 Pro"}],
            "gpu_status": "available"
        }))
        .unwrap();
        assert_eq!(
            chip_line("This Mac", false, Some(&stats)),
            "This Mac’s graphics chip (Apple M3 Pro) is for finding cells: Find the cells adds PyTorch and InstanSeg’s model then, about 1 GB, asked first. Reading and checking the images use the processor."
        );
        let server = SystemStats {
            cpu: CpuStats {
                percent: None,
                cores: 32,
                model: String::new(),
                load: None,
                temperature_celsius: None,
            },
            gpus: vec![GpuStats {
                name: String::new(),
                percent: None,
                memory_used: None,
                memory_total: None,
                temperature_celsius: None,
            }],
            gpu_status: GpuStatus::Absent,
            ..stats.clone()
        };
        assert!(
            chip_line("lab-server", true, Some(&server))
                .starts_with("lab-server: reading and checking use its processor (32 cores).")
        );
    }

    mod durations {
        use super::super::duration_words;
        use proptest::prelude::*;

        proptest! {
            /// For every duration, the word agrees with the number
            /// (bd635b2f: "about 1 seconds").
            #[test]
            fn the_time_word_agrees_with_the_number(
                seconds in prop_oneof![0.0..200.0f64, any::<f64>()],
            ) {
                let words = duration_words(seconds);
                let parts: Vec<&str> = words.split(' ').collect();
                prop_assert_eq!(parts.len(), 3, "{}", words);
                prop_assert_eq!(parts[0], "about");
                let n: u64 = parts[1].parse().unwrap();
                prop_assert!(n >= 1, "{}", words);
                let one = if parts[2].starts_with("second") { "second" } else { "minute" };
                prop_assert!(parts[2].starts_with(one));
                prop_assert_eq!(parts[2] == one, n == 1, "{}", words);
            }
        }
    }
}
