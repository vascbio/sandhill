//! The pictures read again (Juanjose, 2026-12-26): one saved again since
//! its bands were measured puts what was worked out from it out of date and
//! says why; the same files leave everything as it was. Lanes stay with
//! their pictures, not with their membrane's number, which is another when a
//! picture before it has another size or can't be read.

use std::collections::{BTreeMap, BTreeSet};

use sandhill_proto::bench_samples::BenchSample;
use sandhill_proto::*;

use super::record::{and_list, apply, blots_mut, index, lanes_changed, measured};
use crate::quick::step_result;

/// A picture as its bands were measured on it.
struct Used {
    membrane: u32,
    role: BlotRole,
    size: (u32, u32),
    /// Saved for a figure, and the only picture there is.
    copy: bool,
}

fn used(blots: &GuidedBlots) -> BTreeMap<String, Used> {
    let measured = blots.pictures.iter().filter(|p| measured(blots, p));
    let each = measured.map(|p| {
        let used = Used {
            membrane: p.membrane,
            role: p.role,
            size: (p.width, p.height),
            copy: p.display_copy.is_some(),
        };
        (p.id.clone(), used)
    });
    each.collect()
}

/// Each membrane's lanes go with the pictures they were found on, or with
/// the others that were on it. Those whose pictures all went keep their
/// number when the imager's own pictures were added in place of a figure's
/// copies of the same size, else take one of nobody's, where they wait for
/// their pictures to come back. The number each has now, by the one it had.
fn follow(blots: &mut GuidedBlots, then: &BTreeMap<String, Used>) -> BTreeMap<u32, u32> {
    let now = used(blots);
    let mut moved = BTreeMap::new();
    let mut taken = BTreeSet::new();
    let mut lost = Vec::new();
    for m in &blots.membranes {
        let on = |id: &&String| then.get(*id).is_some_and(|u| u.membrane == m.membrane);
        let votes = |ids: Vec<&String>| {
            let mut votes: BTreeMap<u32, usize> = BTreeMap::new();
            for at in ids.into_iter().filter_map(|id| now.get(id)) {
                *votes.entry(at.membrane).or_default() += 1;
            }
            let most = votes.into_iter().filter(|(n, _)| !taken.contains(n));
            most.max_by_key(|(n, count)| (*count, std::cmp::Reverse(*n)))
                .map(|(n, _)| n)
        };
        let found = votes(m.found_on.iter().collect());
        match found.or_else(|| votes(then.keys().filter(on).collect())) {
            Some(number) => {
                taken.insert(number);
                moved.insert(m.membrane, number);
            }
            None => lost.push(m.membrane),
        }
    }
    let sizes = |used: &BTreeMap<String, Used>, membrane: u32| -> BTreeSet<(u32, u32)> {
        let on = used.values().filter(|u| u.membrane == membrane);
        on.map(|u| u.size).collect()
    };
    let highest = blots.membranes.iter().map(|m| m.membrane);
    let highest = highest.chain(now.values().map(|u| u.membrane)).max();
    let mut free = highest.unwrap_or_default();
    for old in lost {
        let copies = then.values().filter(|u| u.membrane == old).all(|u| u.copy);
        let mut there = now.values().filter(|u| u.membrane == old);
        let same = !sizes(&now, old).is_empty() && sizes(&now, old) == sizes(then, old);
        let own = copies && same && there.all(|u| !u.copy);
        let number = if own && !taken.contains(&old) {
            old
        } else {
            free += 1;
            free
        };
        taken.insert(number);
        moved.insert(old, number);
    }
    for m in &mut blots.membranes {
        m.membrane = moved[&m.membrane];
    }
    blots.membranes.sort_by_key(|m| m.membrane);
    // The blot for a figure is cut from the same one.
    if let Some(figure) = &mut blots.figure {
        let cut_from = [Some(&mut figure.membrane), figure.options.membrane.as_mut()];
        for number in cut_from.into_iter().flatten() {
            *number = moved.get(number).copied().unwrap_or(*number);
        }
    }
    moved
}

/// The pictures as read now, taken in: `another` are the files that were
/// saved again. What was worked out from others is out of date and says why;
/// their bands go, and their membranes wait to be confirmed. The membranes
/// whose lanes have to be found again, on pictures of another size.
pub(super) fn taken_in(
    analysis: &mut GuidedAnalysis,
    pictures: Vec<BlotPicture>,
    aside: Vec<BlotAside>,
    another: &BTreeSet<String>,
) -> Vec<u32> {
    let blots = blots_mut(analysis);
    let then = used(blots);
    blots.pictures = pictures;
    blots.aside = aside;
    apply(blots);
    let moved = follow(blots, &then);
    let now = used(blots);

    let (mut saved, mut gone, mut new, mut other) = (vec![], vec![], vec![], vec![]);
    let mut resized: BTreeSet<&String> = BTreeSet::new();
    let mut touched: BTreeSet<u32> = BTreeSet::new();
    for (id, was) in &then {
        let on = moved.get(&was.membrane).copied().unwrap_or(was.membrane);
        let Some(is) = now.get(id) else {
            gone.push(id);
            touched.insert(on);
            continue;
        };
        if is.size != was.size {
            resized.insert(id);
        }
        if another.contains(id) {
            saved.push(id);
        } else if (on, was.role, was.size) != (is.membrane, is.role, is.size) {
            other.push(id);
        } else {
            continue;
        }
        touched.extend([on, is.membrane]);
    }
    new.extend(now.keys().filter(|id| !then.contains_key(*id)));
    let why = why(&saved, &gone, &other, &new);

    // A place on a picture of another size is no place on this one.
    blots.asks.retain(|a| !resized.contains(&a.picture));
    blots.fixes.retain(|f| !resized.contains(&f.picture));
    let said: [&mut Vec<BenchSample>; 3] = [
        &mut blots.saved_samples,
        &mut blots.compared,
        &mut blots.coloured.of,
    ];
    for sample in said.into_iter().flatten() {
        let there = |lane: &bench_samples::BenchLane| !lane.on.iter().any(|p| resized.contains(p));
        sample.lanes.retain(there);
    }
    let mut again = Vec::new();
    for m in &mut blots.membranes {
        let here = |id: &&String| now.get(*id).is_some_and(|u| u.membrane == m.membrane);
        let on: Vec<String> = m.found_on.iter().filter(here).cloned().collect();
        if touched.contains(&m.membrane) {
            m.confirmed = false;
        }
        if !on.is_empty() && on.iter().all(|id| resized.contains(id)) {
            again.push(m.membrane);
        } else if !on.is_empty() {
            m.found_on = on;
        }
    }
    for membrane in &touched {
        lanes_changed(blots, *membrane, false);
    }
    if let Some(why) = why
        && let Ok(at) = index(analysis, GuidedStepId::Blots)
    {
        step_result::outdate_reread(analysis, at, &why);
    }
    again
}

fn why(saved: &[&String], gone: &[&String], other: &[&String], new: &[&String]) -> Option<String> {
    let names = |ids: &[&String]| {
        let names = ids.iter().map(|id| id.trim_start_matches("data/").into());
        and_list(&names.collect::<Vec<_>>())
    };
    let mut said = Vec::new();
    let mut say = |ids: &[&String], one: &str, many: &str| {
        if !ids.is_empty() {
            let rest = if ids.len() == 1 { one } else { many };
            said.push(format!("{} {rest}", names(ids)));
        }
    };
    say(
        saved,
        "was saved again since this was worked out: confirm its lanes and measure its bands again.",
        "were saved again since this was worked out: confirm their lanes and measure their bands again.",
    );
    say(
        gone,
        "was measured when this was worked out, and isn't now.",
        "were measured when this was worked out, and aren't now.",
    );
    say(
        other,
        "is measured another way than when this was worked out.",
        "are measured another way than when this was worked out.",
    );
    say(
        new,
        "is measured now, and wasn't when this was worked out.",
        "are measured now, and weren't when this was worked out.",
    );
    (!said.is_empty()).then(|| said.join(" "))
}

#[cfg(test)]
mod tests {
    use std::sync::LazyLock;

    use proptest::prelude::*;

    use super::super::named_tests::Bench;
    use super::*;

    const PSA_1: &str = "data/blot1_PSA.tif";
    const TOTAL_1: &str = "data/blot1_StainFree.tif";

    /// An analysis with every step done and Enza_2 left out.
    fn finished() -> GuidedAnalysis {
        let bench = Bench::new();
        bench.samples(|row| row.keep &= row.sample != "Enza_2");
        let mut analysis = bench.analysis();
        for step in &mut analysis.steps {
            step.status = GuidedStatus::Done;
        }
        analysis
    }

    /// Read again, with the pictures as `change` leaves them.
    fn read(
        analysis: &mut GuidedAnalysis,
        another: &[&str],
        change: impl Fn(&mut Vec<BlotPicture>),
    ) -> Vec<u32> {
        let blots = analysis.blots.as_ref().unwrap();
        let (mut pictures, aside) = (blots.pictures.clone(), blots.aside.clone());
        change(&mut pictures);
        let another = another.iter().map(|id| id.to_string()).collect();
        taken_in(analysis, pictures, aside, &another)
    }

    fn blots(analysis: &GuidedAnalysis) -> &GuidedBlots {
        analysis.blots.as_ref().unwrap()
    }

    /// The samples in the lanes of the membrane this picture is on.
    fn lanes(blots: &GuidedBlots, picture: &str) -> Vec<String> {
        let on = blots.pictures.iter().find(|p| p.id == picture).unwrap();
        let of = blots.membranes.iter().find(|m| m.membrane == on.membrane);
        let lanes = of.unwrap().lanes.iter();
        lanes.map(|l| l.sample.clone()).collect()
    }

    fn why(analysis: &GuidedAnalysis) -> Option<String> {
        let blots = analysis.steps.iter().find(|s| s.id == GuidedStepId::Blots);
        let after = analysis
            .steps
            .iter()
            .skip_while(|s| s.id != GuidedStepId::Blots);
        let blots = blots.unwrap();
        assert!(
            after
                .into_iter()
                .all(|s| (s.status, &s.why) == (blots.status, &blots.why))
        );
        blots.why.clone()
    }

    #[test]
    fn a_picture_saved_again_is_measured_again_and_the_same_one_isnt() {
        let mut analysis = finished();
        assert!(read(&mut analysis, &[], |_| {}).is_empty());
        let before = analysis.clone();
        // Another file that isn't measured changes nothing either.
        assert!(read(&mut analysis, &["data/notes.tif"], |_| {}).is_empty());
        assert_eq!(blots(&analysis), blots(&before));
        assert_eq!(analysis.steps, before.steps);

        assert!(read(&mut analysis, &[PSA_1], |_| {}).is_empty());
        assert_eq!(
            why(&analysis).as_deref(),
            Some(
                "blot1_PSA.tif was saved again since this was worked out: confirm its lanes and measure its bands again."
            )
        );
        assert!(
            analysis
                .steps
                .iter()
                .all(|s| s.status == GuidedStatus::OutOfDate)
        );
        // The lanes, their names and the tick stand; the numbers of that
        // membrane go, those of the other don't.
        let now = blots(&analysis);
        let was = blots(&before);
        assert_eq!(lanes(now, PSA_1), lanes(was, PSA_1));
        assert_eq!(now.samples, was.samples);
        let confirmed: Vec<bool> = now.membranes.iter().map(|m| m.confirmed).collect();
        assert_eq!(confirmed, [false, true]);
        assert!(now.bands.iter().all(|b| b.picture == "data/blot2_PSA.tif"));
        assert_eq!((now.bands.len(), now.totals.len()), (3, 3));
    }

    #[test]
    fn lanes_stay_with_their_pictures_when_a_membranes_number_changes() {
        let mut analysis = finished();
        let before = blots(&analysis).clone();
        // PSA cropped: blot 1's two pictures don't share their lanes any more.
        let again = read(&mut analysis, &[PSA_1], |pictures| pictures[0].width = 500);
        assert!(
            again.is_empty(),
            "the lanes were found on the total protein"
        );
        let now = blots(&analysis);
        for id in [TOTAL_1, "data/blot2_PSA.tif", "data/blot2_StainFree.tif"] {
            assert_eq!(lanes(now, id), lanes(&before, id), "{id}");
        }
        let of = now
            .pictures
            .iter()
            .find(|p| p.id == PSA_1)
            .unwrap()
            .membrane;
        assert!(
            now.membranes.iter().all(|m| m.membrane != of),
            "none of another's"
        );
    }

    #[test]
    fn a_picture_of_another_size_has_its_lanes_found_again() {
        let mut analysis = finished();
        let ask = |picture: &str| BlotAsk {
            picture: picture.into(),
            band: 0,
            lane: 0,
            row: 195.0,
            whole: false,
        };
        blots_mut(&mut analysis).asks = vec![ask(PSA_1), ask("data/blot2_PSA.tif")];
        let again = read(&mut analysis, &[PSA_1, TOTAL_1], |pictures| {
            pictures[..2].iter_mut().for_each(|p| p.width = 500);
        });
        assert_eq!(again, [1]);
        let now = blots(&analysis);
        assert_eq!(now.asks.len(), 1, "a place on the picture there was");
        // What was said of its samples is found by their names.
        let said = |name: &str| now.saved_samples.iter().find(|s| s.sample == name);
        assert!(said("Veh_1").unwrap().lanes.is_empty());
        assert!(!said("Veh_2").unwrap().lanes.is_empty());
    }

    #[test]
    fn the_imagers_own_pictures_take_the_lanes_of_a_figures_copies() {
        let mut analysis = finished();
        let now = blots_mut(&mut analysis);
        now.edits.only_picture = true;
        for p in &mut now.pictures {
            p.display_copy = Some("a JPEG, saved for a figure".into());
        }
        let before = now.clone();
        read(&mut analysis, &[], |pictures| {
            for p in pictures {
                p.display_copy = None;
                p.id = p.id.replace("data/", "data/imager/");
                p.file = p.id.clone();
            }
        });
        let now = blots(&analysis);
        assert_eq!(
            lanes(now, "data/imager/blot2_PSA.tif"),
            lanes(&before, "data/blot2_PSA.tif")
        );
        let why = why(&analysis).unwrap();
        assert!(why.contains("aren't now. imager/blot1_PSA.tif"), "{why}");
    }

    /// Up to four blots of two pictures each, with lanes of their own.
    fn several(count: usize) -> GuidedAnalysis {
        // Written and read once, not for every case.
        static FINISHED: LazyLock<GuidedAnalysis> = LazyLock::new(finished);
        let mut analysis = FINISHED.clone();
        let blots = blots_mut(&mut analysis);
        let (picture, membrane) = (blots.pictures[0].clone(), blots.membranes[0].clone());
        (blots.pictures, blots.membranes) = (Vec::new(), Vec::new());
        for i in 1..=count {
            let id = |shows: &str| format!("data/blot{i}_{shows}.tif");
            for shows in ["PSA", "StainFree"] {
                let mut p = picture.clone();
                (p.id, p.file) = (id(shows), id(shows));
                blots.pictures.push(p);
            }
            let mut m = membrane.clone();
            m.membrane = i as u32;
            m.found_on = vec![id("StainFree")];
            m.lanes[0].sample = format!("only_{i}");
            blots.membranes.push(m);
        }
        apply(blots);
        analysis
    }

    /// Found by the property test below: a blot whose pictures come back a
    /// few at a time took the number, and the lanes, of another that wasn't
    /// there just then.
    #[test]
    fn a_blot_that_comes_back_doesnt_take_anothers_lanes() {
        let mut analysis = several(3);
        let all = blots(&analysis).pictures.clone();
        let without = |gone: &[&str]| {
            let there = |p: &&BlotPicture| gone.iter().all(|g| !p.id.contains(g));
            all.iter().filter(there).cloned().collect::<Vec<_>>()
        };
        let first = without(&["blot2_PSA", "blot3_PSA"]);
        let second = without(&["blot2_StainFree", "blot3_StainFree"]);
        for there in [first, second, all.clone()] {
            taken_in(&mut analysis, there, Vec::new(), &BTreeSet::new());
            let now = blots(&analysis);
            for m in &now.membranes {
                let blot = m.lanes[0].sample.replace("only_", "data/blot") + "_";
                let on = now.pictures.iter().filter(|p| p.membrane == m.membrane);
                for p in on {
                    assert!(p.id.starts_with(&blot), "{} has the lanes of {blot}", p.id);
                }
            }
        }
    }

    proptest! {
        /// Pictures that can't be read, or have another size, for a while.
        #[test]
        fn lanes_are_never_on_another_blots_pictures(
            count in 1..5usize,
            reads in prop::collection::vec(prop::collection::vec(0..4u8, 8), 1..4),
        ) {
            let mut analysis = several(count);
            let all = blots(&analysis).pictures.clone();
            let nothing: [Vec<u8>; 1] = [vec![0; 8]];
            for (n, read_as) in reads.iter().chain(&nothing).enumerate() {
                let each = all.iter().zip(read_as).filter(|(_, how)| **how != 1);
                let pictures = each.map(|(p, how)| {
                    let mut p = p.clone();
                    // Found again on each picture in the program: here only
                    // the numbers are looked at, so one keeps its size.
                    if *how == 2 && p.id.contains("PSA") { p.width += 100 }
                    p
                });
                taken_in(&mut analysis, pictures.collect(), Vec::new(), &BTreeSet::new());
                let now = blots(&analysis);
                let numbers: BTreeSet<u32> = now.membranes.iter().map(|m| m.membrane).collect();
                prop_assert_eq!(numbers.len(), count, "each its own number");
                for m in &now.membranes {
                    for p in now.pictures.iter().filter(|p| p.membrane == m.membrane) {
                        let blot = m.lanes[0].sample.replace("only_", "data/blot");
                        prop_assert!(p.id.starts_with(&(blot + "_")), "read {}: {} has {}", n, p.id, m.lanes[0].sample);
                    }
                }
            }
            for p in &blots(&analysis).pictures {
                let of = lanes(blots(&analysis), &p.id);
                prop_assert!(p.id.contains(&of[0].replace("only_", "blot")), "all are back");
            }
        }
    }
}
