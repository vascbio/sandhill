//! Normalise (`docs/design/western-qpcr-plan.md`, sections 6 and 7; phase
//! 4): each band divided by its own lane's loading control, total protein
//! first, else one housekeeping protein with its checks shown (Q1023); a
//! modified protein by its own total. Every check runs within one
//! membrane, since brightness can't be compared between blots. Writes the
//! lanes' table (`normalised.tsv`), the loading control's (`loading.tsv`,
//! for the step's two figures in R) and one value for each sample and
//! protein (`samples.tsv`), what Compare groups tests, with the experiment
//! as a block when there is more than one blot (Q1024).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Result, ensure};
use sandhill_proto::bench_samples::{GroupNow, group_now};
use sandhill_proto::{
    BLOT_LINEAR_R2, BLOT_LINEAR_SLOPE, BLOTS_LINEAR, BLOTS_LOADING, BLOTS_NORMALISED,
    BLOTS_SAMPLES, BlotDivide, BlotLaneHolds, BlotLaneLoading, BlotLinear, BlotNormalise,
    BlotNormalised, BlotRole, BlotShow, GuidedAnalysis, GuidedBlots, GuidedCheck, GuidedOutcome,
    GuidedStatus, GuidedStepId, QuickRequest, blot_band_names, blot_housekeeping,
};

use super::proteins;
use super::record::{
    advance, and_list, blots_mut, check, done, downstream, index, lanes_words, measured, num,
    number_word, picture_name, read_analysis, revision, write_table,
};
use crate::quick::guided;

/// A lane under half or over twice its membrane's average loading
/// (section 6, a proposal).
const LOW: f64 = 0.5;
const HIGH: f64 = 2.0;
/// Groups whose loading differs by more than this (a proposal).
const FOLLOWS: f64 = 0.2;
/// A housekeeping band under this share of its usual step with total
/// protein has stopped rising.
const FLAT: f64 = 0.8;

/// One protein measured on one picture: a band number with its name.
#[derive(Debug, Clone)]
struct Measure {
    name: String,
    picture: String,
    band: u32,
    membrane: u32,
}

fn squeeze(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_uppercase()
}

/// Every protein measured, each band by its own name; total protein and
/// the pictures not measured are left out.
fn measures(blots: &GuidedBlots) -> Vec<Measure> {
    let mut out = Vec::new();
    for p in blots
        .pictures
        .iter()
        .filter(|p| measured(blots, p) && p.role != BlotRole::LoadingTotal)
    {
        for (band, name) in blot_band_names(blots, &p.id) {
            if blots
                .bands
                .iter()
                .any(|b| b.picture == p.id && b.band == band)
            {
                out.push(Measure {
                    name,
                    picture: p.id.clone(),
                    band,
                    membrane: p.membrane,
                });
            }
        }
    }
    out
}

/// A loading control of one protein: a housekeeping protein's name, or a
/// picture marked as one that names one protein.
fn loading_name(blots: &GuidedBlots, m: &Measure) -> bool {
    blot_housekeeping(&m.name)
        || blots.pictures.iter().any(|p| {
            p.id == m.picture
                && p.role == BlotRole::LoadingProtein
                && sandhill_proto::blot_protein_names(&picture_name(p)).len() <= 1
        })
}

/// One picture for each protein on each membrane: of several exposures,
/// the longest whose bands of it hold no saturated pixel, else the
/// shortest. Returns the measures kept and what was chosen, in words.
fn exposures(blots: &GuidedBlots, all: Vec<Measure>) -> (Vec<Measure>, Vec<String>) {
    let mut groups: BTreeMap<(u32, String), Vec<Measure>> = BTreeMap::new();
    for m in all {
        groups
            .entry((m.membrane, m.name.clone()))
            .or_default()
            .push(m);
    }
    let exposure = |m: &Measure| {
        blots
            .pictures
            .iter()
            .find(|p| p.id == m.picture)
            .and_then(|p| p.exposure)
    };
    let saturated = |m: &Measure| {
        blots
            .bands
            .iter()
            .any(|b| b.picture == m.picture && b.band == m.band && b.saturated > 0)
    };
    let several = groups
        .keys()
        .map(|(m, _)| *m)
        .collect::<BTreeSet<_>>()
        .len()
        > 1;
    let mut kept = Vec::new();
    let mut notes = Vec::new();
    for ((membrane, name), members) in groups {
        if members.len() == 1 {
            kept.extend(members);
            continue;
        }
        let by = |a: &&Measure, b: &&Measure| {
            exposure(a)
                .unwrap_or(0.0)
                .partial_cmp(&exposure(b).unwrap_or(0.0))
                .unwrap_or(std::cmp::Ordering::Equal)
        };
        let clean = members.iter().filter(|m| !saturated(m)).max_by(by);
        let pick = clean
            .or_else(|| members.iter().min_by(by))
            .cloned()
            .expect("several members");
        let on = if several {
            format!(" on membrane {membrane}")
        } else {
            String::new()
        };
        let which = exposure(&pick).map_or_else(
            || {
                blots
                    .pictures
                    .iter()
                    .find(|p| p.id == pick.picture)
                    .map(|p| format!("“{}”", p.file.rsplit('/').next().unwrap_or(&p.file)))
                    .unwrap_or_default()
            },
            |s| format!("the {} one", seconds(s)),
        );
        notes.push(if clean.is_some() {
            format!(
                "{name}: of {} exposures{on}, {which} is used, the longest without a too-bright band.",
                members.len()
            )
        } else {
            format!(
                "{name}: every one of its {} exposures{on} has a too-bright band, so {which}, the shortest, is used.",
                members.len()
            )
        });
        kept.push(pick);
    }
    (kept, notes)
}

/// "30 s", "5 min".
fn seconds(s: f64) -> String {
    if s >= 60.0 && (s / 60.0).fract().abs() < 1e-9 {
        format!("{} min", (s / 60.0) as i64)
    } else if s.fract().abs() < 1e-9 {
        format!("{} s", s as i64)
    } else {
        format!("{s} s")
    }
}

/// A modified protein's own total on the same membrane: "p-AKT" is
/// divided by "AKT" (JBC: "normalized to total levels of the target
/// protein").
fn own_total<'a>(name: &str, names: &'a [String]) -> Option<&'a String> {
    let s = squeeze(name);
    let rest = s
        .strip_prefix("PHOSPHO")
        .or_else(|| s.strip_prefix('P'))
        .filter(|r| !r.is_empty())?;
    names.iter().find(|other| {
        let o = squeeze(other);
        !o.is_empty() && o != s && rest.starts_with(&o)
    })
}

/// A lane's sample and group, when it holds a sample that is kept.
struct LaneOf {
    sample: String,
    group: String,
    experiment: Option<String>,
}

fn lane_of(blots: &GuidedBlots, membrane: u32, lane: u32) -> Option<LaneOf> {
    let l = blots
        .membranes
        .iter()
        .find(|m| m.membrane == membrane)?
        .lanes
        .get(lane as usize)?;
    if l.holds != BlotLaneHolds::Sample || l.sample.trim().is_empty() {
        return None;
    }
    let row = blots
        .samples
        .rows
        .iter()
        .find(|r| r.sample == l.sample.trim())?;
    if !row.keep {
        return None;
    }
    let factor = blots.samples.group_factor.as_deref().unwrap_or("group");
    let group = row
        .factors
        .get(factor)
        .cloned()
        .unwrap_or_else(|| row.sample.clone());
    let experiment = blots
        .samples
        .batch_factor
        .as_deref()
        .and_then(|f| row.factors.get(f))
        .filter(|e| !e.trim().is_empty())
        .cloned();
    Some(LaneOf {
        sample: row.sample.clone(),
        group,
        experiment,
    })
}

/// The groups in Your samples' order.
fn group_order(blots: &GuidedBlots) -> Vec<String> {
    let factor = blots.samples.group_factor.as_deref().unwrap_or("group");
    let mut out: Vec<String> = Vec::new();
    for r in blots.samples.rows.iter().filter(|r| r.keep) {
        let g = r
            .factors
            .get(factor)
            .cloned()
            .unwrap_or_else(|| r.sample.clone());
        if !out.contains(&g) {
            out.push(g);
        }
    }
    out
}

/// The loading controls measured: total protein first, then each
/// housekeeping protein once.
fn offered(blots: &GuidedBlots, kept: &[Measure]) -> Vec<BlotDivide> {
    let mut out = Vec::new();
    if !blots.totals.is_empty() {
        out.push(BlotDivide::Total);
    }
    for m in kept.iter().filter(|m| loading_name(blots, m)) {
        let d = BlotDivide::Protein(m.name.clone());
        if !out.contains(&d) {
            out.push(d);
        }
    }
    out
}

/// The lanes where a protein's band holds saturated pixels.
fn saturated_lanes(blots: &GuidedBlots, kept: &[Measure], name: &str) -> Vec<u32> {
    let mut lanes: BTreeSet<u32> = BTreeSet::new();
    for m in kept.iter().filter(|m| m.name == name) {
        for b in blots
            .bands
            .iter()
            .filter(|b| b.picture == m.picture && b.band == m.band && b.saturated > 0)
        {
            lanes.insert(b.lane);
        }
    }
    lanes.into_iter().collect()
}

/// Sandhill's choice (question 8): total protein when it was measured,
/// else a housekeeping protein whose bands stayed in range, else nothing.
fn suggest(blots: &GuidedBlots, kept: &[Measure], offered: &[BlotDivide]) -> (BlotDivide, String) {
    let proteins: Vec<&String> = offered
        .iter()
        .filter_map(|d| match d {
            BlotDivide::Protein(p) => Some(p),
            _ => None,
        })
        .collect();
    let out_of_range: Vec<(&String, usize)> = proteins
        .iter()
        .map(|p| (*p, saturated_lanes(blots, kept, p).len()))
        .filter(|(_, n)| *n > 0)
        .collect();
    if offered.contains(&BlotDivide::Total) {
        let why = match out_of_range.first() {
            Some((p, n)) => format!(
                "Suggested: {p} ran out of range in {n} {}.",
                if *n == 1 { "lane" } else { "lanes" }
            ),
            None if !proteins.is_empty() => {
                "Suggested: total protein takes in the whole lane, so one protein changing with the treatment can't tilt it.".into()
            }
            None => "Suggested: total protein is on the membrane.".into(),
        };
        return (BlotDivide::Total, why);
    }
    if let Some(p) = proteins
        .iter()
        .find(|p| !out_of_range.iter().any(|(q, _)| q == *p))
    {
        return (
            BlotDivide::Protein((*p).clone()),
            format!("Suggested: no total-protein picture, so {p}, with its checks beside it."),
        );
    }
    if let Some((p, n)) = out_of_range.first() {
        return (
            BlotDivide::Nothing,
            format!(
                "Suggested: nothing. {p} ran out of range in {n} {} and there is no total-protein picture.",
                if *n == 1 { "lane" } else { "lanes" }
            ),
        );
    }
    (
        BlotDivide::Nothing,
        "Suggested: nothing. No loading control was measured: say in Your blots which picture shows total protein or one steady protein.".into(),
    )
}

/// The divisor's volume in a lane: on the same membrane by its lane,
/// else on another membrane by the lane's sample. The second value says
/// it came from another membrane.
fn divisor(
    blots: &GuidedBlots,
    kept: &[Measure],
    divide: &BlotDivide,
    membrane: u32,
    lane: u32,
    sample: &str,
) -> Option<(f64, bool)> {
    let on = |m: u32, l: u32| -> Option<f64> {
        match divide {
            BlotDivide::Total => {
                let total = blots.pictures.iter().find(|p| {
                    p.membrane == m && p.role == BlotRole::LoadingTotal && measured(blots, p)
                })?;
                blots
                    .totals
                    .iter()
                    .find(|t| t.picture == total.id && t.lane == l)
                    .map(|t| t.volume)
            }
            BlotDivide::Protein(name) => {
                let of = kept.iter().find(|x| x.membrane == m && x.name == *name)?;
                blots
                    .bands
                    .iter()
                    .find(|b| b.picture == of.picture && b.band == of.band && b.lane == l)
                    .map(|b| b.volume)
            }
            BlotDivide::Nothing => Some(1.0),
        }
    };
    if let Some(v) = on(membrane, lane) {
        return Some((v, false));
    }
    for m in blots.membranes.iter().filter(|m| m.membrane != membrane) {
        for (l, x) in m.lanes.iter().enumerate() {
            if x.holds == BlotLaneHolds::Sample
                && x.sample.trim() == sample
                && let Some(v) = on(m.membrane, l as u32)
            {
                return Some((v, true));
            }
        }
    }
    None
}

fn log2_mean(values: &[f64]) -> Option<f64> {
    let logs: Vec<f64> = values
        .iter()
        .filter(|v| **v > 0.0 && v.is_finite())
        .map(|v| v.log2())
        .collect();
    (!logs.is_empty()).then(|| logs.iter().sum::<f64>() / logs.len() as f64)
}

fn percent(x: f64) -> String {
    format!("{}%", (x * 100.0).round() as i64)
}

/// "1.4": a ratio as the checks say it.
fn times(x: f64) -> String {
    let v = (x * 10.0).round() / 10.0;
    if v.fract() == 0.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    }
}

/// The step's answer for this choice.
fn compute(
    blots: &GuidedBlots,
    divide: Option<BlotDivide>,
    show: Option<BlotShow>,
    reference: Option<String>,
) -> BlotNormalise {
    let (kept, exposure_notes) = exposures(blots, measures(blots));
    let offered = offered(blots, &kept);
    let (suggested, why) = suggest(blots, &kept, &offered);
    let earlier = blots.normalise.as_ref();
    let there = |d: &BlotDivide| *d == BlotDivide::Nothing || offered.contains(d);
    let kept_choice = divide
        .or_else(|| earlier.and_then(|n| proteins::divide_now(blots, n)))
        .filter(there);
    // One that can't be kept is said, not only changed.
    let not_there = earlier.filter(|_| kept_choice.is_none());
    let not_there = not_there.map(|n| n.divide.label());
    let divide = kept_choice.unwrap_or_else(|| suggested.clone());
    let show = show.or_else(|| earlier.map(|n| n.show)).unwrap_or_default();
    let groups = group_order(blots);
    let samples_now = blots.bench_samples();
    // The control chosen before, under the name its group has now.
    let mut moved = Vec::new();
    let before = earlier.and_then(|n| {
        let was = n.reference.as_ref()?;
        Some(match group_now(&n.samples, &samples_now, was) {
            GroupNow::Renamed(name) => name,
            GroupNow::Others(names) => {
                moved = names;
                was.clone()
            }
            _ => was.clone(),
        })
    });
    let gone = before.clone().filter(|was| !groups.contains(was));
    let reference = reference
        .or(before)
        .filter(|r| groups.contains(r))
        .or_else(|| crate::quick::qpcr::control_guess(&groups));
    let loading_names: BTreeSet<String> = kept
        .iter()
        .filter(|m| loading_name(blots, m))
        .map(|m| m.name.clone())
        .collect();
    let mut proteins: Vec<String> = Vec::new();
    for m in kept.iter().filter(|m| !loading_names.contains(&m.name)) {
        if !proteins.contains(&m.name) {
            proteins.push(m.name.clone());
        }
    }
    let mut warnings: Vec<String> = Vec::new();
    let mut passes: Vec<String> = Vec::new();
    if let Some(was) = not_there {
        let now = match &divide {
            BlotDivide::Nothing => "they aren't divided now".to_string(),
            by => format!("they are divided by {} now", by.label()),
        };
        warnings.push(format!(
            "The bands were divided by {was} before, which isn't one of the loading controls now: {now}."
        ));
    }
    if let (Some(was), Some(now)) = (gone, &reference) {
        warnings.push(format!(
            "{was}, the control group before, is not a group any more: the folds are of {now}."
        ));
    }
    if let (false, Some(now)) = (moved.is_empty(), &reference) {
        warnings.push(format!(
            "The control group is still {now}, which has other samples now: those it had are in {}.",
            and_list(&moved)
        ));
    }

    // Each lane and protein.
    let mut rows: Vec<BlotNormalised> = Vec::new();
    let mut elsewhere: BTreeSet<String> = BTreeSet::new();
    let mut no_value: Vec<String> = Vec::new();
    let mut paired: Vec<(String, String)> = Vec::new();
    for m in kept.iter().filter(|m| proteins.contains(&m.name)) {
        let on_membrane: Vec<String> = kept
            .iter()
            .filter(|x| x.membrane == m.membrane)
            .map(|x| x.name.clone())
            .collect();
        let partner = own_total(&m.name, &on_membrane).cloned();
        let by = partner
            .clone()
            .map_or_else(|| divide.clone(), BlotDivide::Protein);
        if let Some(p) = &partner
            && !paired.iter().any(|(a, _)| *a == m.name)
        {
            paired.push((m.name.clone(), p.clone()));
        }
        let mut lanes: Vec<u32> = Vec::new();
        for b in blots
            .bands
            .iter()
            .filter(|b| b.picture == m.picture && b.band == m.band)
        {
            let Some(of) = lane_of(blots, m.membrane, b.lane) else {
                continue;
            };
            let found = divisor(blots, &kept, &by, m.membrane, b.lane, &of.sample);
            if found.is_some_and(|(_, other)| other) {
                elsewhere.insert(m.name.clone());
            }
            let loading = found.map(|(v, _)| v).filter(|_| by != BlotDivide::Nothing);
            let ratio = match (&by, found) {
                (BlotDivide::Nothing, _) => (b.volume > 0.0).then_some(b.volume),
                (_, Some((v, _))) if v > 0.0 && b.volume > 0.0 => Some(b.volume / v),
                _ => None,
            };
            if ratio.is_none() {
                lanes.push(b.lane);
            }
            rows.push(BlotNormalised {
                membrane: m.membrane,
                lane: b.lane,
                sample: of.sample,
                group: of.group,
                protein: m.name.clone(),
                picture: m.picture.clone(),
                band: m.band,
                volume: b.volume,
                divided_by: by.label(),
                loading,
                ratio,
                fold: None,
                saturated: b.saturated > 0,
                faint: b.faint,
            });
        }
        if !lanes.is_empty() {
            no_value.push(format!("{} in {}", m.name, lanes_words(&lanes)));
        }
    }
    // In the proteins' order, then each membrane's lanes as on the gel.
    rows.sort_by_key(|r| {
        (
            proteins.iter().position(|p| *p == r.protein),
            r.membrane,
            r.lane,
        )
    });
    // Folds of the reference group's samples on the same membrane.
    for protein in &proteins {
        let membranes: BTreeSet<u32> = rows
            .iter()
            .filter(|r| r.protein == *protein)
            .map(|r| r.membrane)
            .collect();
        for membrane in membranes {
            let centre = reference.as_ref().and_then(|g| {
                let of: Vec<f64> = rows
                    .iter()
                    .filter(|r| r.protein == *protein && r.membrane == membrane && r.group == *g)
                    .filter_map(|r| r.ratio)
                    .collect();
                log2_mean(&of)
            });
            for r in rows
                .iter_mut()
                .filter(|r| r.protein == *protein && r.membrane == membrane)
            {
                r.fold = match (r.ratio, centre) {
                    (Some(x), Some(c)) => Some(2f64.powf(x.log2() - c)),
                    _ => None,
                };
            }
        }
    }

    // Each lane's loading control, membrane by membrane.
    let housekeeping: Option<String> = match &divide {
        BlotDivide::Protein(p) => Some(p.clone()),
        _ => offered.iter().find_map(|d| match d {
            BlotDivide::Protein(p) => Some(p.clone()),
            _ => None,
        }),
    };
    let membranes: Vec<u32> = blots.membranes.iter().map(|m| m.membrane).collect();
    let mut lanes: Vec<BlotLaneLoading> = Vec::new();
    for &membrane in &membranes {
        let Some(m) = blots.membranes.iter().find(|m| m.membrane == membrane) else {
            continue;
        };
        let mut here: Vec<BlotLaneLoading> = Vec::new();
        for lane in 0..m.lanes.len() as u32 {
            let Some(of) = lane_of(blots, membrane, lane) else {
                continue;
            };
            let total = offered
                .contains(&BlotDivide::Total)
                .then(|| divisor(blots, &kept, &BlotDivide::Total, membrane, lane, &of.sample))
                .flatten()
                .filter(|(_, other)| !other)
                .map(|(v, _)| v);
            let hk = housekeeping.as_ref().and_then(|p| {
                let x = kept
                    .iter()
                    .find(|x| x.membrane == membrane && x.name == *p)?;
                blots
                    .bands
                    .iter()
                    .find(|b| b.picture == x.picture && b.band == x.band && b.lane == lane)
            });
            here.push(BlotLaneLoading {
                membrane,
                lane,
                sample: of.sample,
                group: of.group,
                total,
                total_share: None,
                housekeeping: hk.map(|b| b.volume),
                housekeeping_share: None,
                housekeeping_saturated: hk.is_some_and(|b| b.saturated > 0),
                flattened: false,
            });
        }
        if here.is_empty() {
            continue;
        }
        let mean = |values: Vec<f64>| -> Option<f64> {
            (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
        };
        let total_mean = mean(here.iter().filter_map(|l| l.total).collect());
        let hk_mean = mean(here.iter().filter_map(|l| l.housekeeping).collect());
        for l in &mut here {
            l.total_share = l
                .total
                .zip(total_mean)
                .filter(|(_, m)| *m > 0.0)
                .map(|(v, m)| v / m);
            l.housekeeping_share = l
                .housekeeping
                .zip(hk_mean)
                .filter(|(_, m)| *m > 0.0)
                .map(|(v, m)| v / m);
        }
        // Where the housekeeping band stops rising while total protein
        // goes on: under FLAT of its usual step with total protein, in a
        // lane holding more total protein than most.
        let steps: Vec<f64> = here
            .iter()
            .filter(|l| !l.housekeeping_saturated)
            .filter_map(|l| Some(l.housekeeping? / l.total.filter(|t| *t > 0.0)?))
            .collect();
        let totals: Vec<f64> = here.iter().filter_map(|l| l.total).collect();
        if let (Some(step), Some(middle)) = (median(&steps), median(&totals)) {
            for l in &mut here {
                if let (Some(h), Some(t)) = (l.housekeeping, l.total)
                    && t > 0.0
                    && t >= middle
                    && (h / t < FLAT * step || l.housekeeping_saturated)
                {
                    l.flattened = true;
                }
            }
        }
        lanes.extend(here);
    }
    let several = rows
        .iter()
        .map(|r| r.membrane)
        .collect::<BTreeSet<_>>()
        .len()
        > 1;
    let on = |membrane: u32| -> String {
        if several {
            format!("Membrane {membrane}: ")
        } else {
            String::new()
        }
    };

    // The checks, warnings first.
    for d in &offered {
        if let BlotDivide::Protein(p) = d {
            let sat = saturated_lanes(blots, &kept, p);
            if !sat.is_empty() {
                warnings.push(if divide == *d {
                    format!(
                        "{p} holds pixels at the camera's top value in {}: it stops rising there, so dividing by it makes those lanes look higher than they are.",
                        lanes_words(&sat)
                    )
                } else {
                    format!(
                        "{p} holds pixels at the camera's top value in {} (open circles): it stops rising where total protein still does, so dividing by it would make those lanes look higher than they are.",
                        lanes_words(&sat)
                    )
                });
            }
        }
    }
    let control_word = match &divide {
        BlotDivide::Total => "Total protein".to_string(),
        BlotDivide::Protein(p) => p.clone(),
        BlotDivide::Nothing => String::new(),
    };
    if divide == BlotDivide::Nothing {
        warnings.push(
            "Each band stays as measured: any difference in how much went into each lane stays in the numbers."
                .into(),
        );
    } else {
        for &membrane in &membranes {
            let here: Vec<&BlotLaneLoading> =
                lanes.iter().filter(|l| l.membrane == membrane).collect();
            let share = |l: &BlotLaneLoading| match divide {
                BlotDivide::Total => l.total_share,
                _ => l.housekeeping_share,
            };
            let shares: Vec<(u32, f64)> = here
                .iter()
                .filter_map(|l| Some((l.lane, share(l)?)))
                .collect();
            if shares.is_empty() {
                continue;
            }
            let low: Vec<u32> = shares
                .iter()
                .filter(|(_, s)| *s < LOW)
                .map(|(l, _)| *l)
                .collect();
            let high: Vec<u32> = shares
                .iter()
                .filter(|(_, s)| *s > HIGH)
                .map(|(l, _)| *l)
                .collect();
            if !low.is_empty() {
                warnings.push(format!(
                    "{}{} holds less than half the average {}: dividing only helps while the bands stay in range, so check {}.",
                    on(membrane),
                    capital(&lanes_words(&low)),
                    average_of(&control_word),
                    if low.len() == 1 { "its bands" } else { "their bands" }
                ));
            }
            if !high.is_empty() {
                warnings.push(format!(
                    "{}{} holds more than twice the average {}: dividing only helps while the bands stay in range, so check {}.",
                    on(membrane),
                    capital(&lanes_words(&high)),
                    average_of(&control_word),
                    if high.len() == 1 { "its bands" } else { "their bands" }
                ));
            }
            if low.is_empty() && high.is_empty() {
                let most = shares
                    .iter()
                    .map(|(_, s)| (s - 1.0).abs())
                    .fold(0.0, f64::max);
                passes.push(format!(
                    "{}{control_word} differs by {} at most between lanes: that is the unevenness dividing by it takes out.",
                    on(membrane),
                    percent(most)
                ));
            }
            // Does the loading control follow the groups?
            let mut by_group: Vec<(String, Vec<f64>)> = Vec::new();
            for l in &here {
                if let Some(s) = share(l) {
                    match by_group.iter_mut().find(|(g, _)| *g == l.group) {
                        Some((_, v)) => v.push(s),
                        None => by_group.push((l.group.clone(), vec![s])),
                    }
                }
            }
            let means: Vec<(String, f64)> = by_group
                .into_iter()
                .map(|(g, v)| (g, v.iter().sum::<f64>() / v.len() as f64))
                .collect();
            if means.len() > 1 {
                let (hi_g, hi) = means
                    .iter()
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .cloned()
                    .expect("two groups");
                let (lo_g, lo) = means
                    .iter()
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .cloned()
                    .expect("two groups");
                if lo > 0.0 && hi / lo - 1.0 > FOLLOWS {
                    warnings.push(match &divide {
                        BlotDivide::Protein(p) => {
                            let mut text = format!(
                                "{}{p} is {} times higher in the {hi_g} lanes than in {lo_g}'s: either they were loaded more, or {p} answers to the treatment.",
                                on(membrane),
                                times(hi / lo)
                            );
                            if offered.contains(&BlotDivide::Total) {
                                text.push_str(" Total protein is on the membrane and can tell the two apart: choose it above.");
                            }
                            text
                        }
                        _ => format!(
                            "{}Total protein is {} times higher in the {hi_g} lanes than in {lo_g}'s: they were loaded unevenly. Dividing evens it out, but check how the samples were measured before loading.",
                            on(membrane),
                            times(hi / lo)
                        ),
                    });
                } else {
                    passes.push(format!(
                        "{}{control_word} doesn't follow the groups: the {} groups' lanes average within {} of each other.",
                        on(membrane),
                        number_word(means.len()),
                        percent(if lo > 0.0 { hi / lo - 1.0 } else { 0.0 })
                    ));
                }
            }
            // The housekeeping protein against total protein.
            if let Some(p) = &housekeeping
                && here.iter().any(|l| l.total.is_some())
                && here.iter().any(|l| l.housekeeping.is_some())
            {
                let flat: Vec<u32> = here
                    .iter()
                    .filter(|l| l.flattened && !l.housekeeping_saturated)
                    .map(|l| l.lane)
                    .collect();
                if !flat.is_empty() {
                    warnings.push(format!(
                        "{}{p} stops rising in {} where total protein goes on: the camera or the antibody couldn't follow, so {p} reads too low there.",
                        on(membrane),
                        lanes_words(&flat)
                    ));
                } else if !here.iter().any(|l| l.housekeeping_saturated) {
                    passes.push(format!(
                        "{}{p} keeps step with total protein in every lane.",
                        on(membrane)
                    ));
                }
            }
        }
    }
    if !elsewhere.is_empty() {
        let names: Vec<String> = elsewhere.into_iter().collect();
        warnings.push(format!(
            "The loading control for {} is on another membrane: journals ask for it on the same blot. Those lanes were paired by their sample's name.",
            and_list(&names)
        ));
    }
    if !no_value.is_empty() {
        warnings.push(format!(
            "No value where the band or its loading control is at or under its background: {}.",
            no_value.join("; ")
        ));
    }
    for (protein, total) in &paired {
        passes.push(format!(
            "{protein} is divided by {total}, its own total, as the Journal of Biological Chemistry asks for a modified protein."
        ));
    }
    passes.extend(exposure_notes);

    // Blots and blocks (section 7).
    let blocks = if rows
        .iter()
        .any(|r| lane_of(blots, r.membrane, r.lane).is_some_and(|l| l.experiment.is_some()))
    {
        Some("experiment".to_string())
    } else if several {
        Some("membrane".to_string())
    } else {
        None
    };
    if several {
        let blot_count = rows
            .iter()
            .map(|r| r.membrane)
            .collect::<BTreeSet<_>>()
            .len();
        passes.push(format!(
            "{} blots: brightness can't be compared between blots, so Compare groups takes out each blot's own level (the experiment as a block), and its figure shows each blot divided by its own average.",
            capital(&number_word(blot_count))
        ));
        for protein in &proteins {
            let on_blots: BTreeMap<u32, BTreeSet<&String>> = rows
                .iter()
                .filter(|r| r.protein == *protein)
                .fold(BTreeMap::new(), |mut acc, r| {
                    acc.entry(r.membrane).or_default().insert(&r.group);
                    acc
                });
            let all: BTreeSet<&String> = on_blots.values().flatten().copied().collect();
            for (membrane, here) in &on_blots {
                let missing: Vec<String> = all.difference(here).map(|g| (*g).clone()).collect();
                if !missing.is_empty() {
                    warnings.push(format!(
                        "{protein}: {} {} on membrane {membrane}, so {} can't be compared through that blot.",
                        and_list(&missing),
                        if missing.len() == 1 { "isn't" } else { "aren't" },
                        if missing.len() == 1 { "it" } else { "they" }
                    ));
                }
            }
        }
    }
    // Phase 5 (Q1162): each antibody's linear range from the series.
    let linear = linear_ranges(blots, &kept);
    if linear.is_empty() {
        passes.push(
            "No dilution series was loaded, so the linear range wasn't measured; the report says so."
                .into(),
        );
    }
    for l in &linear {
        let (outcome, text) = linear_words(l);
        match outcome {
            GuidedOutcome::Pass => passes.push(text),
            _ => warnings.push(text),
        }
    }
    if blots.edits.only_picture {
        warnings.push(sandhill_proto::BLOT_DISPLAY_WARNING.into());
    }
    let checks: Vec<GuidedCheck> = warnings
        .into_iter()
        .map(|t| check(GuidedOutcome::Warning, t))
        .chain(passes.into_iter().map(|t| check(GuidedOutcome::Pass, t)))
        .collect();
    BlotNormalise {
        divide_on: proteins::divide_on(blots, &divide),
        divide,
        suggested,
        why,
        show,
        offered,
        reference,
        samples: samples_now,
        proteins,
        rows,
        lanes,
        blocks,
        several,
        linear,
        checks,
    }
}

/// "2.5", "40": µg as written.
fn ug(x: f64) -> String {
    crate::quick::design::bench_amount(x)
}

/// Each measured antibody's signal along its membrane's dilution series,
/// and total protein's, with the run of loads that follows the amount.
fn linear_ranges(blots: &GuidedBlots, kept: &[Measure]) -> Vec<BlotLinear> {
    let mut out = Vec::new();
    let lanes = |membrane: u32| -> (Vec<(u32, f64)>, Option<f64>) {
        let Some(m) = blots.membranes.iter().find(|m| m.membrane == membrane) else {
            return (Vec::new(), None);
        };
        let series: Vec<(u32, f64)> = m
            .lanes
            .iter()
            .enumerate()
            .filter(|(_, l)| l.holds == BlotLaneHolds::Series)
            .filter_map(|(i, l)| l.load_ug.map(|u| (i as u32, u)))
            .collect();
        let loads: Vec<f64> = m
            .lanes
            .iter()
            .filter(|l| l.holds == BlotLaneHolds::Sample)
            .filter_map(|l| l.load_ug)
            .collect();
        (series, median(&loads))
    };
    let finish = |protein: String,
                  picture: String,
                  membrane: u32,
                  points: Vec<(u32, f64, Option<f64>)>,
                  samples: Option<f64>| {
        let pairs: Vec<(f64, f64)> = points
            .iter()
            .filter_map(|&(_, u, s)| s.map(|s| (u, s)))
            .collect();
        let found = super::linear::range(&pairs);
        BlotLinear {
            protein,
            picture,
            membrane,
            points,
            low: found.map(|f| f.low),
            high: found.map(|f| f.high),
            r2: found.map(|f| f.r2),
            slope: found.map(|f| f.slope),
            samples_ug: samples,
        }
    };
    for m in kept {
        let (series, samples) = lanes(m.membrane);
        if series.len() < super::linear::FEWEST {
            continue;
        }
        let points = series
            .iter()
            .map(|&(lane, u)| {
                let signal = blots
                    .bands
                    .iter()
                    .find(|b| b.picture == m.picture && b.band == m.band && b.lane == lane)
                    .map(|b| b.volume)
                    .filter(|v| *v > 0.0);
                (lane, u, signal)
            })
            .collect();
        out.push(finish(
            m.name.clone(),
            m.picture.clone(),
            m.membrane,
            points,
            samples,
        ));
    }
    for p in blots
        .pictures
        .iter()
        .filter(|p| p.role == BlotRole::LoadingTotal && measured(blots, p))
    {
        let (series, samples) = lanes(p.membrane);
        if series.len() < super::linear::FEWEST {
            continue;
        }
        let points = series
            .iter()
            .map(|&(lane, u)| {
                let signal = blots
                    .totals
                    .iter()
                    .find(|t| t.picture == p.id && t.lane == lane)
                    .map(|t| t.volume)
                    .filter(|v| *v > 0.0);
                (lane, u, signal)
            })
            .collect();
        out.push(finish(
            "Total protein".into(),
            p.id.clone(),
            p.membrane,
            points,
            samples,
        ));
    }
    out
}

/// One antibody's range in words, and whether the samples sit inside it.
fn linear_words(l: &BlotLinear) -> (GuidedOutcome, String) {
    let at = l
        .samples_ug
        .map(|u| format!("the samples’ {} µg", ug(u)))
        .unwrap_or_else(|| "the samples’ load".into());
    match (l.low, l.high, l.r2) {
        (Some(low), Some(high), Some(r2)) => {
            let follows = format!(
                "{} follows the amount loaded in proportion from {} to {} µg (log–log R² {}{})",
                l.protein,
                ug(low),
                ug(high),
                sandhill_proto::qpcr_half_up(r2, 2),
                l.slope
                    .map(|s| format!(", slope {}", sandhill_proto::qpcr_half_up(s, 2)))
                    .unwrap_or_default()
            );
            match l.samples_ug {
                Some(u) if u > high * 1.0001 => (
                    GuidedOutcome::Warning,
                    format!(
                        "{follows}; {at} is above it, so differences between the samples look smaller than they are."
                    ),
                ),
                Some(u) if u < low * 0.9999 => (
                    GuidedOutcome::Warning,
                    format!(
                        "{follows}; {at} is below it, where its bands are too faint to follow."
                    ),
                ),
                Some(_) => (
                    GuidedOutcome::Pass,
                    format!("{follows}; {at} is inside it."),
                ),
                None => (GuidedOutcome::Pass, format!("{follows}.")),
            }
        }
        _ => {
            // Q1203: a band on a straight line, but steeper or flatter
            // than the load, says how far out of proportion it was.
            let pairs: Vec<(f64, f64)> = l
                .points
                .iter()
                .filter_map(|&(_, u, s)| s.map(|s| (u, s)))
                .collect();
            let why = super::linear::straight(&pairs)
                .map(|run| {
                    let (grows, looks) = if run.slope > 1.0 {
                        ("faster", "larger")
                    } else {
                        ("slower", "smaller")
                    };
                    format!(
                        " Where its steps lie on a line, from {} to {} µg, its signal grows {grows} than the load (slope {}): differences between samples would look {looks} than they are.",
                        ug(run.low),
                        ug(run.high),
                        sandhill_proto::qpcr_half_up(run.slope, 2)
                    )
                })
                .unwrap_or_default();
            (
                GuidedOutcome::Warning,
                format!(
                    "{}: no {} neighbouring steps of the series follow the amount loaded in proportion (log–log R² {} or more, slope {} to {}), so its range wasn’t found and its differences can’t be trusted.{why}",
                    l.protein,
                    number_word(super::linear::FEWEST),
                    sandhill_proto::qpcr_half_up(BLOT_LINEAR_R2, 2),
                    ug(BLOT_LINEAR_SLOPE.0),
                    ug(BLOT_LINEAR_SLOPE.1)
                ),
            )
        }
    }
}

/// "total protein", "GAPDH": the control as the middle of a sentence says it.
fn average_of(control: &str) -> String {
    if control == "Total protein" {
        "total protein".into()
    } else {
        control.to_string()
    }
}

fn capital(text: &str) -> String {
    let mut c = text.chars();
    c.next().map_or_else(String::new, |f| {
        f.to_uppercase().collect::<String>() + c.as_str()
    })
}

fn median(values: &[f64]) -> Option<f64> {
    let mut v: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let n = v.len();
    Some(if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    })
}

fn opt(x: Option<f64>) -> String {
    x.map(num).unwrap_or_default()
}

/// The three tables: each lane and protein, each lane's loading control,
/// and each sample and protein for Compare groups.
/// `results/blots/linear-range.tsv`: each antibody's signal in each step
/// of the series, whether the step is inside its range, and the range.
fn write_linear(project: &Path, n: &BlotNormalise) -> Result<()> {
    let path = project.join(BLOTS_LINEAR);
    if n.linear.is_empty() {
        let _ = std::fs::remove_file(path);
        return Ok(());
    }
    let opt = |x: Option<f64>| x.map(ug).unwrap_or_default();
    let mut rows = Vec::new();
    for l in &n.linear {
        for &(lane, load, signal) in &l.points {
            let inside = match (l.low, l.high, signal) {
                (Some(low), Some(high), Some(_)) => load >= low && load <= high,
                _ => false,
            };
            rows.push(vec![
                l.protein.clone(),
                l.picture.clone(),
                l.membrane.to_string(),
                (lane + 1).to_string(),
                ug(load),
                signal.map(|s| format!("{s}")).unwrap_or_default(),
                if inside { "yes" } else { "no" }.into(),
                opt(l.low),
                opt(l.high),
                l.r2.map(|r| sandhill_proto::qpcr_half_up(r, 3))
                    .unwrap_or_default(),
                l.slope
                    .map(|s| sandhill_proto::qpcr_half_up(s, 3))
                    .unwrap_or_default(),
                opt(l.samples_ug),
            ]);
        }
    }
    write_table(
        project,
        BLOTS_LINEAR,
        &[
            "protein",
            "picture",
            "membrane",
            "lane",
            "load_ug",
            "signal",
            "in_range",
            "range_low",
            "range_high",
            "r2",
            "slope",
            "samples_ug",
        ],
        rows,
    )
}

fn write_tables(project: &Path, blots: &GuidedBlots, n: &BlotNormalise) -> Result<()> {
    write_linear(project, n)?;
    let experiment = |r: &BlotNormalised| {
        lane_of(blots, r.membrane, r.lane)
            .and_then(|l| l.experiment)
            .unwrap_or_default()
    };
    let rows = n
        .rows
        .iter()
        .map(|r| {
            vec![
                r.membrane.to_string(),
                (r.lane + 1).to_string(),
                r.sample.clone(),
                r.group.clone(),
                experiment(r),
                r.protein.clone(),
                r.picture.clone(),
                (r.band + 1).to_string(),
                num(r.volume),
                r.divided_by.clone(),
                opt(r.loading),
                opt(r.ratio),
                opt(r.fold),
                r.saturated.to_string(),
                r.faint.to_string(),
            ]
        })
        .collect();
    write_table(
        project,
        BLOTS_NORMALISED,
        &[
            "membrane",
            "lane",
            "sample",
            "group",
            "experiment",
            "protein",
            "picture",
            "band",
            "volume",
            "divided_by",
            "loading",
            "ratio",
            "fold",
            "saturated",
            "faint",
        ],
        rows,
    )?;
    let housekeeping = n
        .offered
        .iter()
        .find_map(|d| match (d, &n.divide) {
            (_, BlotDivide::Protein(p)) => Some(p.clone()),
            (BlotDivide::Protein(p), _) => Some(p.clone()),
            _ => None,
        })
        .unwrap_or_default();
    let rows = n
        .lanes
        .iter()
        .map(|l| {
            vec![
                l.membrane.to_string(),
                (l.lane + 1).to_string(),
                l.sample.clone(),
                l.group.clone(),
                opt(l.total),
                opt(l.total_share),
                if l.housekeeping.is_some() {
                    housekeeping.clone()
                } else {
                    String::new()
                },
                opt(l.housekeeping),
                opt(l.housekeeping_share),
                l.housekeeping_saturated.to_string(),
                l.flattened.to_string(),
            ]
        })
        .collect();
    write_table(
        project,
        BLOTS_LOADING,
        &[
            "membrane",
            "lane",
            "sample",
            "group",
            "total",
            "total_share",
            "housekeeping",
            "housekeeping_volume",
            "housekeeping_share",
            "housekeeping_saturated",
            "flattened",
        ],
        rows,
    )?;
    // One value for each sample and protein: its lanes' mean on the log2
    // scale. The block is the sample's experiment, else its membrane.
    let mut samples: Vec<(String, String)> = Vec::new();
    for r in &n.rows {
        let key = (r.protein.clone(), r.sample.clone());
        if !samples.contains(&key) {
            samples.push(key);
        }
    }
    let rows = samples
        .into_iter()
        .map(|(protein, sample)| {
            let of: Vec<&BlotNormalised> = n
                .rows
                .iter()
                .filter(|r| r.protein == protein && r.sample == sample)
                .collect();
            let first = of[0];
            let values: Vec<f64> = of.iter().filter_map(|r| r.ratio).collect();
            let block = match n.blocks.as_deref() {
                Some("experiment") => experiment(first),
                Some(_) => format!("blot {}", first.membrane),
                None => String::new(),
            };
            vec![
                sample,
                first.group.clone(),
                block,
                format!("blot {}", first.membrane),
                protein,
                opt(log2_mean(&values)),
                values.len().to_string(),
                first.divided_by.clone(),
            ]
        })
        .collect();
    write_table(
        project,
        BLOTS_SAMPLES,
        &[
            "sample",
            "group",
            "block",
            "blot",
            "target",
            "relative_log2",
            "lanes",
            "divided_by",
        ],
        rows,
    )
}

/// The step's sentence: "Divided by total protein. 1 warning says why not
/// GAPDH."
fn sentence(n: &BlotNormalise) -> String {
    let mut out = match &n.divide {
        BlotDivide::Total => "Normalised to total protein.".to_string(),
        BlotDivide::Protein(p) => format!("Normalised to {p}."),
        BlotDivide::Nothing => "Each band as measured, not divided.".to_string(),
    };
    let warnings = n
        .checks
        .iter()
        .filter(|c| c.outcome == GuidedOutcome::Warning)
        .count();
    if warnings > 0 {
        let not = match (&n.divide, n.offered.iter().find(|d| **d != n.divide)) {
            (BlotDivide::Total, Some(BlotDivide::Protein(p))) => format!(" says why not {p}"),
            _ => String::new(),
        };
        out.push_str(&format!(
            " {warnings} {}{not}.",
            if warnings == 1 { "warning" } else { "warnings" }
        ));
    }
    out
}

/// The methods' paragraph for this step.
fn methods(blots: &GuidedBlots, n: &BlotNormalise) -> String {
    let mut out = match &n.divide {
        BlotDivide::Total => {
            let stain: Vec<String> = blots
                .pictures
                .iter()
                .filter(|p| p.role == BlotRole::LoadingTotal && measured(blots, p))
                .map(|p| {
                    let file = p.file.strip_prefix("data/").unwrap_or(&p.file);
                    format!("the stain in {file}")
                })
                .collect();
            format!(
                "Each band's volume was divided by its own lane's total protein ({}, the whole lane above the ground between the lanes).",
                if stain.is_empty() {
                    "the stained membrane".to_string()
                } else {
                    and_list(&stain)
                }
            )
        }
        BlotDivide::Protein(p) => format!(
            "Each band's volume was divided by the {p} band in its own lane, on the same membrane."
        ),
        BlotDivide::Nothing => {
            "The bands' volumes were not divided by a loading control.".to_string()
        }
    };
    let paired: BTreeSet<(String, String)> = n
        .rows
        .iter()
        .filter(|r| r.divided_by != n.divide.label())
        .map(|r| (r.protein.clone(), r.divided_by.clone()))
        .collect();
    for (protein, by) in paired {
        out.push_str(&format!(" {protein} was divided by {by}, its total."));
    }
    out.push_str(" Lanes of one sample were averaged on the log2 scale.");
    if n.several {
        out.push_str(" With more than one blot, each blot's own level was taken out in the tests (the experiment as a block); for the figures each blot was divided by its own average.");
    }
    out.push_str(&linear_methods(n));
    out
}

/// The report's sentence on the linear range (Q1162).
fn linear_methods(n: &BlotNormalise) -> String {
    if n.linear.is_empty() {
        return " The linear range was not measured: no dilution series was loaded.".into();
    }
    let loads: BTreeSet<String> = n
        .linear
        .iter()
        .flat_map(|l| l.points.iter().map(|p| ug(p.1)))
        .collect();
    let most = n
        .linear
        .iter()
        .flat_map(|l| l.points.iter().map(|p| p.1))
        .fold(f64::MIN, f64::max);
    let least = n
        .linear
        .iter()
        .flat_map(|l| l.points.iter().map(|p| p.1))
        .fold(f64::MAX, f64::min);
    let each: Vec<String> = n
        .linear
        .iter()
        .map(|l| match (l.low, l.high) {
            (Some(low), Some(high)) => format!("{} {} to {} µg", l.protein, ug(low), ug(high)),
            _ => format!("{} no range found", l.protein),
        })
        .collect();
    format!(
        " A dilution series of a pooled lysate ({} steps, {} to {} µg) was run on the membrane; each antibody's linear range was taken as the longest run of neighbouring loads whose log-log fit reached R² {} with a slope of {} to {}, the signal in proportion to the load (three steps at least): {}.",
        loads.len(),
        ug(most),
        ug(least),
        sandhill_proto::qpcr_half_up(BLOT_LINEAR_R2, 2),
        ug(BLOT_LINEAR_SLOPE.0),
        ug(BLOT_LINEAR_SLOPE.1),
        and_list(&each)
    )
}

/// An analysis has one control group, Normalise's, and Compare groups ran
/// with it (Juanjose, 2026-12-23). A version before kept one for each: its
/// comparison with another group is out of date, and so is the report after
/// it. Told as the record is read; nothing in it is changed.
pub(in crate::quick) fn one_control(analysis: &mut GuidedAnalysis) {
    let blots = analysis.blots.as_deref();
    let normalise = blots.and_then(|b| b.normalise.as_ref());
    let Some(control) = normalise.and_then(|n| n.reference.clone()) else {
        return;
    };
    let Ok(at) = index(analysis, GuidedStepId::CompareGroups) else {
        return;
    };
    let step = &mut analysis.steps[at];
    let asked = step.requests.iter().find_map(|request| match request {
        QuickRequest::QpcrCompare { settings, .. } => settings.comparison.reference.as_deref(),
        _ => None,
    });
    let with = asked.or_else(|| step.facts["reference"].as_str());
    if matches!(step.status, GuidedStatus::Done | GuidedStatus::Warning)
        && with.is_some_and(|with| with != control)
    {
        step.status = GuidedStatus::OutOfDate;
        downstream(analysis, at);
    }
}

/// Normalise saved with this choice (none: as it was, else Sandhill's);
/// Continue (`confirm`) settles the step.
pub(crate) fn save_normalise(
    project: &Path,
    expected: u64,
    divide: Option<BlotDivide>,
    show: Option<BlotShow>,
    reference: Option<String>,
    confirm: bool,
) -> Result<GuidedBlots> {
    let _guard = guided::record_lock(project)?;
    let mut analysis = read_analysis(project)?;
    revision(&analysis, expected)?;
    ensure!(
        done(&analysis, GuidedStepId::Bands),
        "Continue Bands first."
    );
    let at = index(&analysis, GuidedStepId::Normalise)?;
    let blots = blots_mut(&mut analysis);
    if let Some(BlotDivide::Protein(p)) = &divide {
        ensure!(
            measures(blots).iter().any(|m| m.name == *p),
            "No band named {p} was measured."
        );
    }
    let n = compute(blots, divide, show, reference);
    ensure!(
        !n.proteins.is_empty(),
        "Measure a protein of interest in Bands first: only loading controls were measured."
    );
    let control = |n: &BlotNormalise| n.reference.clone();
    let another = blots.normalise.as_ref().map(control) != Some(control(&n));
    let changed = another
        || blots
            .normalise
            .as_ref()
            .is_none_or(|old| old.divide != n.divide || old.rows != n.rows);
    write_tables(project, blots, &n)?;
    let words = sentence(&n);
    let method = methods(blots, &n);
    let checks = n.checks.clone();
    blots.normalise = Some(n);
    let step = &mut analysis.steps[at];
    if another {
        // R drew them with the group before first: they are drawn again.
        step.set_figures(Vec::new());
    }
    step.checks = checks.clone();
    step.sentence = Some(words);
    step.methods = Some(method);
    // The tables, beside the figures R drew for the step.
    for file in [BLOTS_NORMALISED, BLOTS_LOADING, BLOTS_SAMPLES] {
        if !step.outputs.iter().any(|o| o == file) {
            step.outputs.push(file.into());
        }
    }
    let linear = project.join(BLOTS_LINEAR).is_file();
    step.outputs.retain(|o| o != BLOTS_LINEAR);
    if linear {
        step.outputs.push(BLOTS_LINEAR.into());
    }
    if confirm {
        step.status = if checks.iter().any(|c| c.outcome == GuidedOutcome::Warning) {
            GuidedStatus::Warning
        } else {
            GuidedStatus::Done
        };
        downstream(&mut analysis, at);
    } else if changed && step.status != GuidedStatus::NotRun {
        step.status = GuidedStatus::OutOfDate;
        downstream(&mut analysis, at);
    }
    advance(project, analysis)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Q1203, on Pillai-Kastoori's series as measured in phase 5's real
    /// run: ACTB's steps under 5 µg lie on a line five to eight times
    /// steeper per doubling, so it has no range and the words say how far
    /// out of proportion it was; a band in proportion says its slope.
    #[test]
    fn the_range_follows_the_load_in_proportion_and_says_its_slope() {
        let series = |signals: &[f64]| -> BlotLinear {
            let loads = [40.0, 30.0, 20.0, 10.0, 5.0, 2.5, 1.25];
            let points: Vec<(u32, f64, Option<f64>)> = loads
                .iter()
                .zip(signals)
                .enumerate()
                .map(|(i, (&u, &s))| (i as u32, u, Some(s)))
                .collect();
            let pairs: Vec<(f64, f64)> = points.iter().map(|&(_, u, s)| (u, s.unwrap())).collect();
            let found = super::super::linear::range(&pairs);
            BlotLinear {
                protein: "ACTB".into(),
                points,
                low: found.map(|f| f.low),
                high: found.map(|f| f.high),
                r2: found.map(|f| f.r2),
                slope: found.map(|f| f.slope),
                ..BlotLinear::default()
            }
        };
        let actb = series(&[0.88, 1.0, 0.53, 0.39, 0.17, 0.031, 0.004]);
        let (outcome, said) = linear_words(&actb);
        assert_eq!(outcome, GuidedOutcome::Warning);
        assert!(
            said.starts_with("ACTB: no three neighbouring steps of the series follow the amount loaded in proportion (log–log R² 0.98 or more, slope 0.8 to 1.25)"),
            "{said}"
        );
        assert!(
            said.contains("from 1.25 to 5 µg, its signal grows faster than the load (slope 2."),
            "{said}"
        );
        let even = series(&[40.0, 30.0, 20.0, 10.0, 5.0, 2.5, 1.25]);
        let (outcome, said) = linear_words(&even);
        assert_eq!(outcome, GuidedOutcome::Pass);
        assert_eq!(
            said,
            "ACTB follows the amount loaded in proportion from 1.25 to 40 µg (log–log R² 1.00, slope 1.00)."
        );
    }

    #[test]
    fn a_modified_protein_finds_its_own_total() {
        let names: Vec<String> = ["AKT", "GAPDH", "PTEN", "ERK1/2"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(own_total("p-AKT", &names).map(String::as_str), Some("AKT"));
        assert_eq!(
            own_total("phospho-AKT (S473)", &names).map(String::as_str),
            Some("AKT")
        );
        assert_eq!(
            own_total("pERK1/2", &names).map(String::as_str),
            Some("ERK1/2")
        );
        assert_eq!(own_total("PTEN", &names), None);
        assert_eq!(own_total("GAPDH", &names), None);
    }

    #[test]
    fn housekeeping_proteins_are_known_by_their_names() {
        for name in [
            "GAPDH",
            "β-actin",
            "beta-Actin",
            "HSP90",
            "α-tubulin",
            "Vinculin",
        ] {
            assert!(blot_housekeeping(name), "{name}");
        }
        for name in ["PTEN", "PSA", "AR", "p-AKT", "c-Myc"] {
            assert!(!blot_housekeeping(name), "{name}");
        }
    }

    #[test]
    fn exposures_and_ratios_read_as_said() {
        assert_eq!(seconds(30.0), "30 s");
        assert_eq!(seconds(300.0), "5 min");
        assert_eq!(times(1.38), "1.4");
        assert_eq!(times(2.0), "2");
        assert_eq!(median(&[3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(median(&[4.0, 1.0, 2.0, 3.0]), Some(2.5));
    }
}
