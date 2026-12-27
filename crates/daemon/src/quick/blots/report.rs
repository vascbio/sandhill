//! A Western blot's part of the report (`docs/design/western-qpcr-plan.md`,
//! section 9; phase 4): each step's explanation; the pictures' methods
//! paragraph (the imager and its software where the files carry them, the
//! bit depth, how the lanes and bands were found and which were fixed by
//! hand, the background and its setting, the faint mark, the antibodies,
//! what one sample is, the display range of every strip); the warnings
//! that stay; the blot for a figure; the uncropped blots; and what the
//! journals ask, ticked against this analysis.

use std::collections::BTreeSet;

use sandhill_proto::{
    BlotBackground, BlotDivide, BlotRole, GuidedAnalysis, GuidedBlots, GuidedStatus, GuidedStepId,
    ImageSampleUnit, blot_band_names,
};

use super::super::bench_samples;
use super::record::{and_list, measured, number_word};

/// What each step does, under its heading.
pub(crate) fn explanation(id: GuidedStepId) -> Option<&'static str> {
    Some(match id {
        GuidedStepId::Blots => {
            "Sandhill read each picture as the imager saved it: its size, bit depth, the brightest pixel and how many pixels sat at the top value. Pictures saved for a figure (8-bit, colour, JPEG) were set aside, since their brightness was changed; every number below comes from the imager's own pixels."
        }
        GuidedStepId::Lanes => {
            "The lanes were found from each membrane's column brightness, or placed by hand, and each was said to hold a sample, the marker, nothing, or a lane not used. Every picture of a membrane shares its lanes."
        }
        GuidedStepId::Samples => {
            "This step says what one sample is (an independent experiment, an animal, a person) and which group each belongs to. Lanes are not replicates: the same sample loaded twice is averaged first."
        }
        GuidedStepId::Bands => {
            "Each band was clicked in one lane and followed into every other, even where the gel leans. Its number is its volume: its brightness above the background, added up over its box from the dip above the peak to the dip below it. Bands with pixels at the camera's top value, and faint ones, are marked."
        }
        GuidedStepId::Normalise => {
            "No two lanes hold exactly the same amount of protein, so each band is divided by its own lane's loading control: total protein when it was on the membrane, else one housekeeping protein with its checks. The figures show the loading control in each lane, and the housekeeping protein against total protein: in step, the dots follow the dashed line."
        }
        GuidedStepId::CompareGroups => {
            "One value for each sample, the lanes of one sample averaged first, compared between the groups on the log2 scale where a blot's noise is even. With more than one blot, each blot's own level is taken out (the experiment as a block), and the figure shows each blot divided by its own average. The reference group keeps its own spread around 1."
        }
        _ => return None,
    })
}

fn unit_words(unit: Option<ImageSampleUnit>) -> &'static str {
    match unit {
        Some(ImageSampleUnit::Animal) => "an animal",
        Some(ImageSampleUnit::Person) => "a person",
        Some(ImageSampleUnit::IndependentExperiment) => {
            "an independent experiment (cells grown and treated on their own)"
        }
        None => "a sample as Your samples lists it",
    }
}

fn thousands(x: f64) -> String {
    let n = x.round() as i64;
    let digits = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// The software the pictures name, else "the imager's software".
fn imagers(blots: &GuidedBlots) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for p in blots.pictures.iter().filter(|p| measured(blots, p)) {
        let s = p.software.trim();
        if !s.is_empty() && !seen.iter().any(|x| x == s) {
            seen.push(s.to_string());
        }
    }
    seen
}

/// The pictures' paragraph of the methods.
pub(crate) fn methods(analysis: &GuidedAnalysis) -> Option<String> {
    let blots = analysis.blots.as_deref()?;
    let used: Vec<_> = blots
        .pictures
        .iter()
        .filter(|p| measured(blots, p))
        .collect();
    if used.is_empty() {
        return None;
    }
    let depths: BTreeSet<u32> = used.iter().map(|p| p.stored_bits).collect();
    let depth = and_list(
        &depths
            .iter()
            .map(|d| format!("{d}-bit"))
            .collect::<Vec<_>>(),
    );
    let membranes = blots.membranes.len();
    let mut text = format!(
        "Western blots were imaged and saved as {} {depth} {} pictures of {} {}",
        number_word(used.len()),
        if used.iter().any(|p| p.colour != "grey") {
            "colour"
        } else {
            "grey"
        },
        number_word(membranes.max(1)),
        if membranes == 1 {
            "membrane"
        } else {
            "membranes"
        }
    );
    let imagers = imagers(blots);
    if imagers.is_empty() {
        text.push_str(" (the files do not name the imager's software).");
    } else {
        text.push_str(&format!(
            " (the files name their software: {}).",
            and_list(&imagers)
        ));
    }
    text.push_str(&format!(
        " Sandhill {} read every number from the imager's own pixels.",
        env!("CARGO_PKG_VERSION")
    ));
    if blots.edits.only_picture {
        text.push_str(" The only pictures were saved for display, with their brightness changed, so the numbers are rough.");
    }
    let found: u32 = blots.membranes.iter().map(|m| m.found).sum();
    let lanes: usize = blots.membranes.iter().map(|m| m.lanes.len()).sum();
    let by_hand = blots.membranes.iter().filter(|m| m.by_hand).count();
    text.push_str(&format!(
        " Lanes were found from the column brightness of each membrane ({found} found{}), {lanes} in all.",
        match by_hand {
            0 => String::new(),
            1 => ", one membrane's placed by hand".into(),
            n => format!(", {}'s placed by hand", number_word(n)),
        }
    ));
    let fixed = blots.fixes.len();
    text.push_str(&format!(
        " Each band was clicked in one lane and followed into the others; its box ran from the dip above its peak to the dip below{}.",
        match fixed {
            0 => String::new(),
            1 => "; one box was moved by hand".into(),
            n => format!("; {} boxes were moved by hand", number_word(n)),
        }
    ));
    let mut wholes: Vec<String> = Vec::new();
    for a in blots.asks.iter().filter(|a| a.whole) {
        let name = sandhill_proto::blot_band_names(blots, &a.picture)
            .into_iter()
            .find(|(b, _)| *b == a.band)
            .map(|(_, n)| n)
            .unwrap_or_default();
        if !name.is_empty() && !wholes.contains(&name) {
            wholes.push(name);
        }
    }
    if !wholes.is_empty() {
        text.push_str(&format!(
            " For {}, chosen by hand, the box was the whole band instead, out to where it falls back to a tenth of its height above the background.",
            super::record::and_list(&wholes)
        ));
    }
    text.push_str(&match (blots.background, blots.radius) {
        (BlotBackground::UnderProfile, Some(r)) => format!(
            " The background was a ball of radius {} pixels rolled under each lane's profile across its middle four fifths, the bands bridged first; each band's volume is its brightness above it, summed over the box.",
            r.round() as i64
        ),
        (BlotBackground::UnderProfile, None) => " The background was a ball rolled under each lane's profile; each band's volume is its brightness above it, summed over the box.".into(),
        (BlotBackground::AroundBox, _) => " The background was the median of a 3-pixel border above and below each box; each band's volume is its brightness above it, summed over the box.".into(),
    });
    if blots.bands.iter().any(|b| b.faint) {
        text.push_str(" Bands under three times the noise, or under a tenth of the same band in its strongest lane, were marked faint.");
    }
    if !blots.totals.is_empty() {
        text.push_str(" Total protein was each whole lane above the ground between the lanes.");
    }
    let antibodies: Vec<String> = blots
        .edits
        .antibodies
        .iter()
        .map(|a| {
            let mut parts = vec![a.protein.clone()];
            for (label, value) in [
                ("", &a.maker),
                ("catalogue ", &a.catalogue),
                ("lot ", &a.lot),
                ("RRID ", &a.rrid),
                ("", &a.dilution),
            ] {
                if !value.trim().is_empty() {
                    parts.push(format!("{label}{}", value.trim()));
                }
            }
            parts.join(", ")
        })
        .collect();
    if !antibodies.is_empty() {
        text.push_str(&format!(" Antibodies: {}.", antibodies.join("; ")));
    }
    // A lane has no reason of its own: what is left out is a sample.
    for said in bench_samples::left_out_methods(&blots.samples, "lane", |_| Vec::new()) {
        text.push_str(&format!(" {said}"));
    }
    text.push_str(&format!(
        " One sample was {}; the statistics use one value for each sample.",
        unit_words(blots.samples.unit)
    ));
    if let Some(f) = &blots.figure {
        let ranges: Vec<String> = f
            .strips
            .iter()
            .map(|s| {
                format!(
                    "{} {} to {}",
                    s.protein,
                    thousands(s.low),
                    thousands(s.high)
                )
            })
            .collect();
        text.push_str(&format!(
            " In the blot for a figure each strip was shown with one linear range applied to every pixel, with no gamma: {}.",
            and_list(&ranges)
        ));
    }
    Some(text)
}

fn row(out: &mut String, item: &str, value: &str) {
    let clean = |s: &str| s.replace('|', "/").replace('\n', " ");
    out.push_str(&format!("| {} | {} |\n", clean(item), clean(value)));
}

const BY_HAND: &str = "*To fill in by hand.*";

/// After the steps: the warnings that stay, the blot for a figure, the
/// uncropped blots, and what the journals ask, ticked against this
/// analysis, never guessed.
pub(crate) fn sections(analysis: &GuidedAnalysis, out: &mut String) {
    let Some(blots) = analysis.blots.as_deref() else {
        return;
    };
    let compared = analysis
        .steps
        .iter()
        .find(|s| s.id == GuidedStepId::CompareGroups)
        .filter(|s| matches!(s.status, GuidedStatus::Done | GuidedStatus::Warning));
    let mut lasting: Vec<String> = Vec::new();
    if blots.edits.only_picture {
        lasting.push(sandhill_proto::BLOT_DISPLAY_WARNING.into());
    }
    if blots.bands.iter().any(|b| b.faint) {
        lasting.push("Some bands are faint: under three times the noise, or under a tenth of the same band in its strongest lane. Their numbers may be noise.".into());
    }
    if blots.bands.iter().any(|b| b.saturated > 0) {
        lasting.push(
            "Some bands hold pixels at the camera's top value: their numbers are too low.".into(),
        );
    }
    if !lasting.is_empty() && compared.is_some() {
        out.push_str("## What to keep in mind\n\n");
        for text in &lasting {
            out.push_str(&format!("- **Warning:** {text}\n"));
        }
        out.push('\n');
    }
    if let Some(f) = &blots.figure {
        out.push_str("## The blot for a figure\n\n");
        out.push_str(&format!("![The blot for a figure]({})\n\n", f.png));
        out.push_str(&format!(
            "Cut from the imager's own pictures of membrane {}, each strip with one linear range applied to every pixel. As [PDF]({}) and [TIFF]({}) at the pictures' own resolution.{}\n\n",
            f.membrane,
            f.pdf,
            f.tiff,
            if f.splits.is_empty() {
                " The lanes sit as they sat on the gel.".to_string()
            } else {
                " A line divides lanes that didn't sit side by side on the gel.".to_string()
            }
        ));
        out.push_str("## The uncropped blots\n\n");
        out.push_str(&format!(
            "Every whole picture, its lanes numbered and named, the marker's sizes, unused lanes marked X and the cuts boxed: [{}]({}). The original files with their SHA-256: [{}]({}).\n\n",
            f.uncropped.rsplit('/').next().unwrap_or(&f.uncropped),
            f.uncropped,
            f.originals.rsplit('/').next().unwrap_or(&f.originals),
            f.originals
        ));
    }
    journals(analysis, blots, out);
}

/// "What journals ask, and where it is" (section 9).
fn journals(analysis: &GuidedAnalysis, blots: &GuidedBlots, out: &mut String) {
    out.push_str("## What journals ask, and where it is\n\n");
    out.push_str("Each rule the plan read from the journals' pages (2026-12-08), ticked against this analysis.\n\n| Rule | This analysis |\n|---|---|\n");
    let n = blots.normalise.as_ref();
    let loading_same = n.is_some_and(|n| {
        !n.checks
            .iter()
            .any(|c| c.text.contains("is on another membrane"))
    });
    let loading_names: Vec<String> = n
        .map(|n| n.offered.iter().map(BlotDivide::label).collect())
        .unwrap_or_default();
    row(
        out,
        "Loading controls on the same blot (Nature)",
        &match (n, loading_same) {
            (Some(_), true) if !loading_names.is_empty() => format!(
                "Yes: {}, on the same membrane as the bands.",
                and_list(&loading_names)
            ),
            (Some(_), false) => {
                "No: a loading control is on another membrane; Normalise says which.".into()
            }
            _ => BY_HAND.into(),
        },
    );
    row(
        out,
        "Normalise to total protein whenever possible; a housekeeping protein only with evidence it doesn't change (JBC)",
        &match n.map(|n| &n.divide) {
            Some(BlotDivide::Total) => "Total protein.".into(),
            Some(BlotDivide::Protein(p)) => format!(
                "{p}; its checks against the groups are in Normalise{}.",
                if n.is_some_and(|n| n.offered.contains(&BlotDivide::Total)) {
                    ", beside total protein"
                } else {
                    ""
                }
            ),
            Some(BlotDivide::Nothing) => "Not divided: no loading control.".into(),
            None => BY_HAND.into(),
        },
    );
    let modified: Vec<String> = n
        .map(|n| {
            n.rows
                .iter()
                .filter(|r| r.divided_by != n.divide.label())
                .map(|r| format!("{} by {}", r.protein, r.divided_by))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect()
        })
        .unwrap_or_default();
    row(
        out,
        "A modified protein normalised to its total (JBC)",
        &if modified.is_empty() {
            "No modified protein was measured.".into()
        } else {
            format!("Yes: {}.", and_list(&modified))
        },
    );
    row(
        out,
        "Whether the signal was linear with the amount loaded (JBC)",
        "Not measured: no dilution series was loaded.",
    );
    let kept = blots.samples.rows.iter().filter(|r| r.keep).count();
    row(
        out,
        "The number of independent experiments behind each point, not replicate lanes (EMBO)",
        &format!(
            "{kept} samples, one sample being {}; lanes of one sample averaged first.",
            unit_words(blots.samples.unit)
        ),
    );
    row(
        out,
        "Each point shown when n is under 5 (EMBO)",
        if analysis
            .steps
            .iter()
            .any(|s| s.id == GuidedStepId::CompareGroups && !s.figures.is_empty())
        {
            "Yes: every sample is a dot in each protein's figure."
        } else {
            BY_HAND
        },
    );
    let figure = blots.figure.as_ref();
    row(
        out,
        "Background above and below the bands; cropped panels keep every important band (PLOS ONE, Nature)",
        if figure.is_some() {
            "Yes: each strip keeps as much background again above and below its band."
        } else {
            BY_HAND
        },
    );
    row(
        out,
        "Changes applied to every pixel alike; no lane adjusted alone (JBC)",
        &figure.map_or_else(
            || BY_HAND.to_string(),
            |f| {
                format!(
                    "Yes: one linear range for each strip, no gamma ({}).",
                    and_list(
                        &f.strips
                            .iter()
                            .map(|s| format!(
                                "{} {} to {}",
                                s.protein,
                                thousands(s.low),
                                thousands(s.high)
                            ))
                            .collect::<Vec<_>>()
                    )
                )
            },
        ),
    );
    row(
        out,
        "Splices marked with a line; no splicing between blots (Nature, JBC)",
        &figure.map_or_else(
            || BY_HAND.to_string(),
            |f| {
                if f.splits.is_empty() {
                    "No splice: the lanes sit as on the gel; strips never join membranes.".into()
                } else {
                    format!(
                        "{} dividing {} drawn; strips never join membranes.",
                        f.splits.len(),
                        if f.splits.len() == 1 { "line" } else { "lines" }
                    )
                }
            },
        ),
    );
    row(
        out,
        "Uncropped, unprocessed originals (Nature, PLOS ONE, JCB, eLife)",
        &figure.map_or_else(
            || BY_HAND.to_string(),
            |f| format!("Yes: {} and {}.", f.uncropped, f.originals),
        ),
    );
    row(
        out,
        "Marker positions above and below the bands (JBC)",
        if figure.is_some_and(|f| f.options.markers) {
            "Yes: the taller cut takes in a marker band above and below."
        } else if blots.membranes.iter().any(|m| !m.marker_sizes.is_empty()) {
            "The marker's sizes are at each strip's right; the taller cut is a tick in the figure's Options…."
        } else {
            "No marker sizes were given in Lanes."
        },
    );
    let proteins: BTreeSet<String> = blots
        .pictures
        .iter()
        .filter(|p| measured(blots, p) && p.role != BlotRole::LoadingTotal)
        .flat_map(|p| blot_band_names(blots, &p.id).into_iter().map(|(_, n)| n))
        .collect();
    let listed: BTreeSet<String> = blots
        .edits
        .antibodies
        .iter()
        .filter(|a| !a.catalogue.trim().is_empty() || !a.rrid.trim().is_empty())
        .map(|a| a.protein.clone())
        .collect();
    let missing: Vec<String> = proteins.difference(&listed).cloned().collect();
    row(
        out,
        "Antibodies with their catalogue, lot and RRID (JBC, EMBO)",
        &if proteins.is_empty() {
            BY_HAND.to_string()
        } else if missing.is_empty() {
            "Yes: listed in the methods.".into()
        } else {
            format!(
                "Missing for {}: add them in Your blots (Add the Antibodies…).",
                and_list(&missing)
            )
        },
    );
    out.push('\n');
}
