//! Your samples in the RT-qPCR, Western blot and Immunofluorescence Guides,
//! read back from what the person said of them by the wells, lanes and
//! images that hold them, whatever they are called now (Juanjose,
//! 2026-12-26; `sandhill_proto::bench_samples`).

use std::collections::{BTreeMap, BTreeSet};

use sandhill_proto::bench_samples::{BenchSample, before};
use sandhill_proto::{
    GuidedAnalysis, GuidedLeftOut, GuidedStatus, GuidedStepId, ImageSample, ImageSamples,
};

type Factors = BTreeMap<String, String>;

/// What a Guide calls a sample's places.
pub(super) const WELLS: &str = "wells";
pub(super) const LANES: &str = "lanes";
pub(super) const IMAGES: &str = "images";

/// Your samples' rows for the samples there are `now` (their names and
/// places), and what the person should look at before they save the step
/// again. `guess` gives a name's own group and experiment, for a sample in
/// these places; `group` is the factor that is compared.
pub(super) fn rows(
    said: &[BenchSample],
    now: &[BenchSample],
    guess: impl Fn(&str, &BenchSample) -> Factors,
    group: &str,
    places: &str,
) -> (Vec<ImageSample>, Vec<String>) {
    let mut notes = Notes::default();
    let rows = now.iter().map(|sample| {
        let name = &sample.sample;
        let mut was = before(said, sample);
        if was.is_empty() {
            was = said.iter().filter(|old| old.sample == *name).collect();
        }
        // Several were made one: the answer of the one it is named like.
        let alike = was.iter().find(|old| old.sample == *name).copied();
        let of = alike.or_else(|| {
            let first = *was.first()?;
            let same = was.iter().all(|old| old.factors == first.factors);
            same.then_some(first)
        });
        let keep = match alike {
            Some(old) => old.keep,
            None => was.iter().all(|old| old.keep),
        };
        let factors = match of {
            Some(old) if old.sample == *name => old.factors.clone(),
            Some(old) => renamed(old, name, &guess(&old.sample, sample), &guess(name, sample)),
            None => guess(name, sample),
        };
        if !said.is_empty() {
            notes.add(name, keep, factors.get(group), &was);
        }
        ImageSample {
            sample: name.clone(),
            fields: 0,
            usable_fields: 0,
            keep,
            factors,
        }
    });
    let rows = rows.collect();
    (rows, notes.said(places))
}

/// The groups of a sample that is called `name` now: what the old name said
/// is what the new one says, and what the person typed stays. So does what
/// the old name said and the new one doesn't: "R1881_3b" has no number to
/// tell its group by, and is its own group only when nothing is known of it.
fn renamed(old: &BenchSample, name: &str, then: &Factors, now: &Factors) -> Factors {
    let mut factors = old.factors.clone();
    for (factor, value) in now {
        let said = old.factors.get(factor);
        let nothing = value == name && said.is_some_and(|said| *said != old.sample);
        if said == then.get(factor) && !nothing {
            factors.insert(factor.clone(), value.clone());
        }
    }
    factors
}

/// What Your samples says after names changed, until it is saved again.
#[derive(Default)]
struct Notes {
    new: Vec<String>,
    renamed: Vec<String>,
    regrouped: Vec<String>,
    mixed: Vec<(String, bool, String)>,
}

impl Notes {
    fn add(&mut self, name: &str, keep: bool, group: Option<&String>, was: &[&BenchSample]) {
        if was.is_empty() {
            // One with no group is told as that.
            self.new.extend(group.map(|_| name.into()));
            return;
        }
        let other = was.iter().filter(|old| old.keep != keep);
        let other: BTreeSet<&str> = other.map(|old| old.sample.as_str()).collect();
        if !other.is_empty() {
            let other = other.into_iter().map(Into::into).collect::<Vec<_>>();
            self.mixed.push((name.into(), keep, and_list(&other)));
        } else if was.iter().all(|old| old.sample != name) {
            let old = was[0];
            // The group of a sample that had none is its name.
            if group.is_none_or(|group| *group == old.group) {
                self.renamed.push(format!("{name} ({})", old.sample));
            } else {
                let group = group.map_or("none", String::as_str);
                self.regrouped
                    .push(format!("{name} was {}: its group is {group}", old.sample));
            }
        }
    }

    fn said(self, places: &str) -> Vec<String> {
        let mut said = Vec::new();
        for (name, keep, other) in self.mixed {
            said.push(if keep {
                format!("{name} has {places} that you left out as {other}: they count now, with the rest of {name}.")
            } else {
                format!("{name} is left out, and so are its {places} that counted as {other}.")
            });
        }
        if !self.regrouped.is_empty() {
            said.push(format!(
                "{}, as the new name says.",
                and_list(&self.regrouped)
            ));
        }
        if !self.renamed.is_empty() {
            let each = if self.renamed.len() == 1 {
                "keeps its tick and its group under its new name"
            } else {
                "keep their ticks and groups under their new names"
            };
            said.push(format!("{} {each}.", and_list(&self.renamed)));
        }
        if !self.new.is_empty() {
            let count = if self.new.len() == 1 {
                "is new and counts, in the group its name gives"
            } else {
                "are new and count, in the groups their names give"
            };
            said.push(format!("{} {count}.", and_list(&self.new)));
        }
        said
    }
}

/// An analysis from a Sandhill that lost a tick with a sample's old name:
/// while Your samples waits to be saved again, its page says which sample
/// it had left out and has no more, for its wells or lanes can't be told.
/// Told as the record is read; the step's older results are out of date.
pub(super) fn left_out_before(analysis: &mut GuidedAnalysis) {
    let step = analysis
        .steps
        .iter()
        .find(|s| s.id == GuidedStepId::Samples);
    let Some(step) = step.filter(|s| s.status == GuidedStatus::OutOfDate) else {
        return;
    };
    let left_out: Vec<String> = step.left_out.iter().map(|l| l.sample.clone()).collect();
    let (samples, saved) = if let Some(qpcr) = analysis.qpcr.as_deref_mut() {
        (&mut qpcr.samples, &qpcr.saved_samples)
    } else if let Some(blots) = analysis.blots.as_deref_mut() {
        (&mut blots.samples, &blots.saved_samples)
    } else {
        return;
    };
    say_lost(left_out, samples, saved);
}

/// Of the samples that were `left_out`, those that have lost their name, and
/// their tick with it.
pub(super) fn say_lost(left_out: Vec<String>, samples: &mut ImageSamples, saved: &[BenchSample]) {
    let known = |name: &String| {
        samples.rows.iter().any(|row| row.sample == *name)
            || saved.iter().any(|said| said.sample == *name && !said.keep)
    };
    let lost: Vec<String> = left_out.into_iter().filter(|name| !known(name)).collect();
    if lost.is_empty() {
        return;
    }
    let names = and_list(&lost);
    let note = if lost.len() == 1 {
        format!(
            "{names} was left out when this step was last saved, and no sample has that name now: untick it again if it has another."
        )
    } else {
        format!(
            "{names} were left out when this step was last saved, and no samples have those names now: untick them again if they have others."
        )
    };
    if !samples.checks.contains(&note) {
        samples.checks.insert(0, note);
    }
}

/// The samples left out in Your samples, as its step says them.
pub(super) fn left_out(samples: &ImageSamples) -> Vec<GuidedLeftOut> {
    let left_out = samples.rows.iter().filter(|row| !row.keep);
    let each = left_out.map(|row| GuidedLeftOut {
        sample: row.sample.clone(),
        reason: LEFT_OUT_HERE.into(),
    });
    each.collect()
}

/// Where a sample was left out, for one with no reason of its own.
pub(super) const LEFT_OUT_HERE: &str = "Left out in Your samples.";

/// What the methods say of samples left out: those unticked in Your samples,
/// and those whose every well or image was left out, with the reasons typed
/// for them. `places`: a sample's wells or images, "well" or "image", each
/// with its reason when it was left out.
pub(super) fn left_out_methods(
    samples: &ImageSamples,
    place: &str,
    places: impl Fn(&str) -> Vec<Option<String>>,
) -> Vec<String> {
    let named = |row: &ImageSample| {
        let group = samples.group_factor.as_ref();
        match group.and_then(|factor| row.factors.get(factor)) {
            Some(group) if !group.trim().is_empty() => format!("{} ({group})", row.sample),
            _ => row.sample.clone(),
        }
    };
    let (kept, unticked): (Vec<_>, Vec<_>) = samples.rows.iter().partition(|row| row.keep);
    let mut said = Vec::new();
    let names: Vec<String> = unticked.into_iter().map(named).collect();
    if !names.is_empty() {
        let were = if names.len() == 1 { "was" } else { "were" };
        said.push(format!(
            "{} {were} left out of the comparison.",
            and_list(&names)
        ));
    }
    for row in kept {
        let reasons: Option<Vec<String>> = places(&row.sample).into_iter().collect();
        let Some(reasons) = reasons.filter(|reasons| !reasons.is_empty()) else {
            continue;
        };
        let mut why: Vec<String> = Vec::new();
        for reason in reasons.iter().map(|reason| as_words(reason)) {
            if !reason.is_empty() && !why.contains(&reason) {
                why.push(reason);
            }
        }
        let why = match why.as_slice() {
            [] => String::new(),
            _ => format!(" ({})", why.join("; ")),
        };
        said.push(format!(
            "Every {place} of {} was left out{why}, so it was not compared.",
            named(row)
        ));
    }
    said
}

/// A typed reason inside a sentence.
pub(super) fn as_words(reason: &str) -> String {
    let words: Vec<&str> = reason.split_whitespace().collect();
    words.join(" ").trim_end_matches('.').to_owned()
}

fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sandhill_proto::bench_samples::{GroupNow, group_now, remembered};

    use super::*;

    const PLATES: [&str; 2] = ["KLK3", "GAPDH"];
    const WELLS_ON: usize = 6;
    const NAMES: [&str; 6] = ["Veh_1", "Veh_2", "R1881_1", "Enza_1", "s7", ""];

    /// The wells of a sample on two plates, by plate and number.
    type Well = (usize, usize);

    fn guess(name: &str, _: &BenchSample) -> Factors {
        let group = name.split('_').next().unwrap().to_string();
        BTreeMap::from([("group".to_string(), group)])
    }

    /// The samples there are when each well has this name.
    fn named(wells: &[usize]) -> Vec<BenchSample> {
        let mut now: Vec<BenchSample> = Vec::new();
        for (at, &name) in wells.iter().enumerate() {
            let name = NAMES[name];
            if name.is_empty() {
                continue;
            }
            if !now.iter().any(|s| s.sample == name) {
                now.push(BenchSample {
                    sample: name.into(),
                    keep: true,
                    ..BenchSample::default()
                });
            }
            let sample = now.iter_mut().find(|s| s.sample == name).unwrap();
            let plate = PLATES[at / WELLS_ON].to_string();
            let on = sample.wells.entry(plate).or_default();
            on.insert((at % WELLS_ON).to_string());
        }
        now
    }

    fn wells(sample: &BenchSample) -> Vec<Well> {
        let on = |plate: &str| PLATES.iter().position(|p| *p == plate).unwrap();
        let each = sample.wells.iter();
        each.flat_map(|(plate, wells)| {
            let plate = on(plate);
            wells.iter().map(move |w| (plate, w.parse().unwrap()))
        })
        .collect()
    }

    /// Your samples saved with these ticks and groups.
    fn saved(now: &[BenchSample], out: u8, typed: u8) -> Vec<BenchSample> {
        let each = now.iter().enumerate().map(|(i, sample)| {
            let mut factors = guess(&sample.sample, sample);
            if typed >> i & 1 == 1 {
                factors.insert("group".into(), "typed".into());
            }
            BenchSample {
                keep: out >> i & 1 == 0,
                group: factors["group"].clone(),
                factors,
                ..sample.clone()
            }
        });
        each.collect()
    }

    fn every_well() -> impl Strategy<Value = Vec<usize>> {
        prop::collection::vec(0..NAMES.len(), 2 * WELLS_ON)
    }

    proptest! {
        /// Whatever the wells are called now: a sample of wells that were
        /// all left out is left out, one of wells that all counted counts,
        /// and one of both says which it is.
        #[test]
        fn wells_left_out_are_never_counted_without_a_word(
            then in every_well(), now in every_well(), out: u8, typed: u8,
        ) {
            let said = saved(&named(&then), out, typed);
            let was_out = |well: &Well| {
                let mut each = said.iter();
                each.find(|s| wells(s).contains(well)).map(|s| !s.keep)
            };
            let now = named(&now);
            let (rows, notes) = rows(&said, &now, guess, "group", WELLS);
            prop_assert_eq!(rows.len(), now.len());
            for (row, sample) in rows.iter().zip(&now) {
                let known: Vec<bool> = wells(sample).iter().filter_map(was_out).collect();
                let differs = known.contains(&row.keep);
                let mentioned = notes.iter().any(|n| n.contains(&row.sample));
                prop_assert!(!differs || mentioned, "{row:?} {notes:?}");
                if !known.is_empty() && known.iter().all(|out| *out == known[0]) {
                    prop_assert_eq!(row.keep, !known[0]);
                }
            }
            // The names as they were: every answer as it was, nothing said.
            let (rows, notes) = super::rows(&said, &named(&then), guess, "group", WELLS);
            prop_assert!(notes.is_empty(), "{notes:?}");
            for (row, old) in rows.iter().zip(&said) {
                prop_assert_eq!((&row.sample, row.keep, &row.factors),
                                (&old.sample, old.keep, &old.factors));
            }
        }

        /// What was said of wells that hold no sample now is still known
        /// after the others were answered for again.
        #[test]
        fn wells_set_aside_keep_their_answer(
            then in every_well(), aside: u16, out: u8, again: u8,
        ) {
            let said = saved(&named(&then), out, 0);
            let left: Vec<usize> = then.iter().enumerate()
                .map(|(i, n)| if aside >> i & 1 == 1 { NAMES.len() - 1 } else { *n })
                .collect();
            let now = saved(&named(&left), again, 0);
            let kept = remembered(&said, now.clone());
            let answer = |of: &[BenchSample], well: &Well| {
                of.iter().find(|s| wells(s).contains(well)).map(|s| s.keep)
            };
            for plate in 0..PLATES.len() {
                for well in 0..WELLS_ON {
                    let well = (plate, well);
                    let expected = answer(&now, &well).or_else(|| answer(&said, &well));
                    prop_assert_eq!(answer(&kept, &well), expected);
                }
            }
        }

        /// A group is another only when its name is gone, and then the one
        /// that holds every sample it has left.
        #[test]
        fn a_group_is_followed_only_to_all_of_its_own_samples(
            then in every_well(), now in every_well(), out: u8, typed: u8,
        ) {
            let (then, now) = (saved(&named(&then), 0, 0), saved(&named(&now), out, typed));
            let groups = |of: &[BenchSample]| -> BTreeSet<String> {
                of.iter().filter(|s| s.keep).map(|s| s.group.clone()).collect()
            };
            for group in groups(&then) {
                let named = groups(&now).contains(&group);
                match group_now(&then, &now, &group) {
                    GroupNow::There | GroupNow::Others(_) => prop_assert!(named),
                    GroupNow::Gone => prop_assert!(!named),
                    GroupNow::Renamed(name) => {
                        prop_assert!(!named && groups(&now).contains(&name));
                        let mut theirs = then.iter().filter(|s| s.group == group).flat_map(wells);
                        let now_in = |well: Well| now.iter().find(|s| wells(s).contains(&well));
                        let together = theirs.all(|well| {
                            now_in(well).is_none_or(|s| !s.keep || s.group == name)
                        });
                        prop_assert!(together);
                    }
                }
            }
        }
    }
}
