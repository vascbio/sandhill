//! What a person said of the samples of an RT-qPCR, a Western blot or an
//! immunofluorescence analysis, and what follows it through a new name
//! (Juanjose, 2026-12-26).
//!
//! A sample's name is typed, corrected and typed again. Its tick, its group
//! and the choices made for a group belong to the sample itself: to the
//! wells, lanes or images that hold it. So each answer is kept with the places
//! its samples were in ([`BenchSample`]), and read back by these. It is
//! always read from the answer as it was given, never from what a change
//! before left of it, so a name emptied, doubled or typed letter by letter
//! on the way does no harm.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{
    BlotLaneHolds, GuidedBlots, GuidedImaging, GuidedQpcr, ImageComparison, ImageField, ImageRole,
    ImageSamples, QpcrRole, QuickColours,
};

/// A lane as it was on its membrane's pictures.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BenchLane {
    /// The pictures the lanes were found on, which tell the membrane.
    pub on: Vec<String>,
    /// Degrees they were turned by: edges are told apart only at one turn.
    #[serde(default)]
    pub turn: f64,
    pub left: f64,
    pub right: f64,
}

impl BenchLane {
    /// How much of the narrower lane the two share, from 0 to 1.
    fn shared(&self, other: &Self) -> f64 {
        if self.turn != other.turn || !self.on.iter().any(|p| other.on.contains(p)) {
            return 0.0;
        }
        let both = self.right.min(other.right) - self.left.max(other.left);
        let width = (self.right - self.left).min(other.right - other.left);
        if width > 0.0 {
            (both / width).max(0.0)
        } else {
            0.0
        }
    }
}

/// A sample as it was when an answer was given.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BenchSample {
    pub sample: String,
    pub keep: bool,
    /// Its group; its own name when it had none.
    pub group: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub factors: BTreeMap<String, String>,
    /// RT-qPCR: its wells, by plate.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub wells: BTreeMap<String, BTreeSet<String>>,
    /// Western blot: its lanes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lanes: Vec<BenchLane>,
    /// Immunofluorescence: the images its fields are in ([`image_places`]).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub images: BTreeSet<String>,
}

impl BenchSample {
    /// Whether it is in none of the places a sample can be in.
    pub fn nowhere(&self) -> bool {
        self.wells.is_empty() && self.lanes.is_empty() && self.images.is_empty()
    }
}

/// Where a field is, whatever number it was read with: each file and the
/// image in it. Several files when its channels are kept apart.
pub fn image_places(field: &ImageField) -> BTreeSet<String> {
    let planes = field.planes.iter();
    planes.map(|p| format!("{}#{}", p.file, p.series)).collect()
}

/// Which of `then` was in each of the places `now` is in, each once.
pub fn before<'a>(then: &'a [BenchSample], now: &BenchSample) -> Vec<&'a BenchSample> {
    let mut found: BTreeSet<usize> = BTreeSet::new();
    for (plate, wells) in &now.wells {
        for (i, old) in then.iter().enumerate() {
            if old.wells.get(plate).is_some_and(|w| !w.is_disjoint(wells)) {
                found.insert(i);
            }
        }
    }
    for lane in &now.lanes {
        // The lane it lies on most, and on by more than half: an edge moved
        // by hand can reach into its neighbour.
        let on = |old: &BenchSample| {
            let each = old.lanes.iter().map(|l| l.shared(lane));
            each.fold(0.0, f64::max)
        };
        let best = then.iter().enumerate().map(|(i, old)| (i, on(old)));
        let best = best.max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, _)) = best.filter(|(_, shared)| *shared > 0.5) {
            found.insert(i);
        }
    }
    for (i, old) in then.iter().enumerate() {
        if !old.images.is_disjoint(&now.images) {
            found.insert(i);
        }
    }
    found.into_iter().map(|i| &then[i]).collect()
}

/// `then` as it is after an answer about `now`: `now`, and what was said of
/// places that hold no sample at the moment (a plate set aside, a lane that
/// isn't used), which may come back.
pub fn remembered(then: &[BenchSample], now: Vec<BenchSample>) -> Vec<BenchSample> {
    let mut out = now;
    let current = out.len();
    for old in then {
        let mut rest = old.clone();
        for sample in &out[..current] {
            for (plate, wells) in &sample.wells {
                if let Some(mine) = rest.wells.get_mut(plate) {
                    mine.retain(|w| !wells.contains(w));
                }
            }
            rest.lanes
                .retain(|l| sample.lanes.iter().all(|s| s.shared(l) <= 0.5));
            rest.images.retain(|i| !sample.images.contains(i));
        }
        rest.wells.retain(|_, wells| !wells.is_empty());
        if !rest.nowhere() {
            out.push(rest);
        }
    }
    out
}

/// What became of a group since an answer named it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupNow {
    /// It is there, under its name.
    There,
    /// Its name is there, but none of the samples it had are in it: they are
    /// in these groups.
    Others(Vec<String>),
    /// Its samples are together under another name.
    Renamed(String),
    /// None of its samples are compared any more, or they went to more
    /// groups than one or into one that was there before.
    Gone,
}

/// What became of `group`, which an answer given of `then` named. A name
/// that is still a group's is never taken for another: only when it is gone
/// does the group's new name stand for it.
pub fn group_now(then: &[BenchSample], now: &[BenchSample], group: &str) -> GroupNow {
    // The groups that hold a sample it had, and those that hold another's.
    let (mut mine, mut others) = (BTreeSet::new(), BTreeSet::new());
    let mut named = false;
    for sample in now.iter().filter(|s| s.keep) {
        named |= sample.group == group;
        let mut was = before(then, sample);
        if was.is_empty() {
            was = then.iter().filter(|o| o.sample == sample.sample).collect();
        }
        for old in was.into_iter().filter(|old| old.keep) {
            let of = if old.group == group {
                &mut mine
            } else {
                &mut others
            };
            of.insert(sample.group.as_str());
        }
    }
    if mine.contains(group) || (named && mine.is_empty()) {
        return GroupNow::There;
    }
    if named {
        return GroupNow::Others(mine.into_iter().map(Into::into).collect());
    }
    let was_there = |name: &str| then.iter().any(|old| old.keep && old.group == name);
    match (mine.pop_first(), mine.is_empty()) {
        (Some(name), true) if !was_there(name) || !others.contains(name) => {
            GroupNow::Renamed(name.into())
        }
        _ => GroupNow::Gone,
    }
}

/// A comparison chosen of `then`, with its groups by their names now, in
/// its figure's options too. One that is gone keeps the name it had, which
/// no group answers to.
pub fn comparison_now(
    then: &[BenchSample],
    now: &[BenchSample],
    mut chosen: ImageComparison,
) -> ImageComparison {
    let follow = |group: &mut String| {
        if let Some(name) = new_name(then, now, group) {
            *group = name;
        }
    };
    chosen.reference.iter_mut().for_each(follow);
    chosen.pairs.iter_mut().flatten().for_each(follow);
    if let Some(figure) = &mut chosen.figure {
        for of_group in [&mut figure.names, &mut figure.colours] {
            let named = std::mem::take(of_group).into_iter();
            let named = named.map(|(group, value)| (new_name(then, now, &group), group, value));
            // A new name takes the place of what an older group left by it.
            let (moved, stay): (Vec<_>, Vec<_>) = named.partition(|(to, ..)| to.is_some());
            of_group.extend(stay.into_iter().map(|(_, group, value)| (group, value)));
            of_group.extend(moved.into_iter().filter_map(|(to, _, v)| Some((to?, v))));
        }
    }
    chosen
}

/// The project's colours as the person last picked them, with the samples as
/// they were then: read from these, like every answer, however many times
/// the samples are saved while a group is named anew.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BenchColours {
    /// `(group, colour)`, as picked.
    pub picked: Vec<(String, String)>,
    pub of: Vec<BenchSample>,
    /// The same by the groups' names now, as `figure_colours` has them:
    /// other ones there were picked since.
    pub named: Vec<(String, String)>,
}

impl BenchColours {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// `colours` by the groups' names `now`; the samples were `then` until
    /// this save. A colour kept for a group that had the new name before
    /// gives way, and two groups made one have the first's.
    pub fn follow(
        &mut self,
        then: &[BenchSample],
        now: &[BenchSample],
        colours: &mut QuickColours,
    ) {
        if colours.groups.is_empty() {
            *self = Self::default();
            return;
        }
        if colours.groups != self.named {
            self.picked.clone_from(&colours.groups);
            self.of = then.to_vec();
        }
        let named: Vec<_> = self
            .picked
            .iter()
            .map(|(group, _)| new_name(&self.of, now, group))
            .collect();
        let taken: BTreeSet<&String> = named.iter().flatten().collect();
        let mut once = BTreeSet::new();
        let groups =
            self.picked
                .iter()
                .zip(&named)
                .filter_map(|((group, colour), name)| match name {
                    Some(name) => Some((name.clone(), colour.clone())),
                    None => (!taken.contains(group)).then(|| (group.clone(), colour.clone())),
                });
        colours.groups = groups
            .filter(|(group, _)| once.insert(group.clone()))
            .collect();
        self.named.clone_from(&colours.groups);
    }
}

/// The name that `group` has now, when no group has its own any more.
fn new_name(then: &[BenchSample], now: &[BenchSample], group: &str) -> Option<String> {
    if now.iter().any(|s| s.keep && s.group == group) {
        return None;
    }
    match group_now(then, now, group) {
        GroupNow::Renamed(name) => Some(name),
        _ => None,
    }
}

/// Your samples' rows, each in the places it has now.
fn placed(samples: &ImageSamples, place: impl Fn(&mut BenchSample)) -> Vec<BenchSample> {
    let factor = samples.group_factor.as_deref().unwrap_or("group");
    let rows = samples.rows.iter().map(|row| {
        let group = row.factors.get(factor).unwrap_or(&row.sample);
        let mut sample = BenchSample {
            sample: row.sample.clone(),
            keep: row.keep,
            group: group.clone(),
            factors: row.factors.clone(),
            ..BenchSample::default()
        };
        place(&mut sample);
        sample
    });
    rows.collect()
}

impl GuidedQpcr {
    /// Your samples as they are, with the wells that hold each.
    pub fn bench_samples(&self) -> Vec<BenchSample> {
        placed(&self.samples, |sample| {
            sample.wells =
                self.wells_of(|well| well.role == QpcrRole::Sample && well.sample == sample.sample);
        })
    }

    /// The wells that `held` is true of, by plate.
    pub fn wells_of(
        &self,
        held: impl Fn(&crate::QpcrWell) -> bool,
    ) -> BTreeMap<String, BTreeSet<String>> {
        let plates = self.plates.iter().map(|plate| {
            let wells = plate.wells.iter().filter(|w| held(w));
            (plate.id.clone(), wells.map(|w| w.well.clone()).collect())
        });
        plates
            .filter(|(_, wells): &(_, BTreeSet<_>)| !wells.is_empty())
            .collect()
    }
}

impl GuidedImaging {
    /// Your samples as they are, with the images that hold each.
    pub fn bench_samples(&self) -> Vec<BenchSample> {
        placed(&self.samples, |sample| {
            sample.images = self.images_of(&sample.sample);
        })
    }

    /// The images of this sample's fields, those left out too.
    pub fn images_of(&self, sample: &str) -> BTreeSet<String> {
        let fields = self.fields.iter();
        let mine = fields.filter(|f| f.role == ImageRole::Sample && f.sample == sample);
        mine.flat_map(image_places).collect()
    }

    /// The groups that can be compared, in the order of Your samples: the
    /// first is the control (Juanjose, 2026-12-23). A row that is left out
    /// keeps its place, so another group is first only when none of the
    /// first one's samples is left.
    pub fn groups(&self) -> Vec<&str> {
        let Some(factor) = &self.samples.group_factor else {
            return Vec::new();
        };
        let group = |row: &'_ crate::ImageSample| row.factors.get(factor).cloned();
        let used = self.samples.rows.iter();
        let used = used.filter(|row| row.keep && row.usable_fields > 0);
        let used: BTreeSet<String> = used.filter_map(group).collect();
        let mut groups: Vec<&str> = Vec::new();
        for row in &self.samples.rows {
            if let Some(group) = row.factors.get(factor)
                && used.contains(group)
                && !group.trim().is_empty()
                && !groups.contains(&group.as_str())
            {
                groups.push(group);
            }
        }
        groups
    }
}

impl GuidedBlots {
    /// Your samples as they are, with the lanes that hold each.
    pub fn bench_samples(&self) -> Vec<BenchSample> {
        placed(&self.samples, |sample| {
            sample.lanes = self.lanes_of(&sample.sample);
        })
    }

    /// The lanes that hold this sample.
    pub fn lanes_of(&self, sample: &str) -> Vec<BenchLane> {
        let each = self.membranes.iter().flat_map(|membrane| {
            let held = membrane.lanes.iter();
            let held = held
                .filter(|lane| lane.holds == BlotLaneHolds::Sample && lane.sample.trim() == sample);
            held.map(|lane| BenchLane {
                on: membrane.found_on.clone(),
                turn: membrane.turn,
                left: lane.left,
                right: lane.right,
            })
        });
        each.collect()
    }
}
