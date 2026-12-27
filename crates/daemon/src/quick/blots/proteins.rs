//! What is chosen for a protein belongs to its bands, not to its name
//! (Juanjose, 2026-12-26): the loading control the bands are divided by, an
//! antibody's numbers and the strips of the blot for a figure stay with
//! their pictures when the protein is named again.

use sandhill_proto::{
    BlotAntibody, BlotDivide, BlotEdits, BlotFigure, BlotNormalise, BlotPicture, BlotPlace,
    GuidedBlots, blot_band_names,
};

/// The bands called `name`, on one membrane or on all.
fn places(blots: &GuidedBlots, name: &str, membrane: Option<u32>) -> Vec<BlotPlace> {
    let pictures = blots.pictures.iter();
    let pictures = pictures.filter(|p| membrane.is_none_or(|m| p.membrane == m));
    let bands = pictures.flat_map(|p| {
        let named = blot_band_names(blots, &p.id).into_iter();
        let named = named.filter(|(_, n)| n == name);
        named.map(|(band, _)| BlotPlace {
            picture: p.id.clone(),
            band,
        })
    });
    bands.collect()
}

/// What the band at a place is called now.
fn name_at(blots: &GuidedBlots, place: &BlotPlace) -> Option<String> {
    let named = blot_band_names(blots, &place.picture).into_iter();
    let mut named = named.filter(|(band, _)| *band == place.band);
    named.next().map(|(_, name)| name)
}

/// The bands of the protein a choice divides by.
pub(super) fn divide_on(blots: &GuidedBlots, divide: &BlotDivide) -> Vec<BlotPlace> {
    match divide {
        BlotDivide::Protein(name) => places(blots, name, None),
        BlotDivide::Total | BlotDivide::Nothing => Vec::new(),
    }
}

/// The choice made before, under the name its protein has now: the one it
/// had while one of its bands has it, or no band of it is there; none when
/// they have several others.
pub(super) fn divide_now(blots: &GuidedBlots, earlier: &BlotNormalise) -> Option<BlotDivide> {
    let BlotDivide::Protein(was) = &earlier.divide else {
        return Some(earlier.divide.clone());
    };
    let names = earlier.divide_on.iter().filter_map(|p| name_at(blots, p));
    let mut names: Vec<String> = names.collect();
    names.sort_unstable();
    names.dedup();
    if names.is_empty() || names.contains(was) {
        return Some(earlier.divide.clone());
    }
    let one = names.pop().filter(|_| names.is_empty());
    one.map(BlotDivide::Protein)
}

/// The bands of the proteins a figure's strips are of.
pub(super) fn strips_on(
    blots: &GuidedBlots,
    proteins: &[String],
    membrane: u32,
) -> Vec<Option<BlotPlace>> {
    let each = proteins.iter();
    each.map(|name| places(blots, name, Some(membrane)).into_iter().next())
        .collect()
}

fn shows(picture: &BlotPicture, antibody: &BlotAntibody) -> bool {
    picture.protein.as_ref() == Some(&antibody.protein)
}

/// An antibody, whatever pictures show it.
fn anywhere(antibody: &BlotAntibody) -> BlotAntibody {
    BlotAntibody {
        on: Vec::new(),
        ..antibody.clone()
    }
}

/// Choices without their bands, from an older Sandhill or just typed, get
/// those that have the name: before another name is taken in.
pub(super) fn remember(blots: &mut GuidedBlots, edits: &mut BlotEdits) {
    let there = std::mem::take(&mut blots.edits.antibodies);
    let of = |antibodies: Vec<BlotAntibody>| -> Vec<BlotAntibody> {
        let each = antibodies.into_iter().map(|mut antibody| {
            if antibody.on.is_empty() {
                let on = blots.pictures.iter().filter(|p| shows(p, &antibody));
                antibody.on = on.map(|p| p.id.clone()).collect();
            }
            antibody
        });
        each.collect()
    };
    let there = of(there);
    edits.antibodies = of(std::mem::take(&mut edits.antibodies));
    let divided = blots.normalise.as_ref().filter(|n| n.divide_on.is_empty());
    let divided = divided.map(|n| divide_on(blots, &n.divide));
    let missing = |f: &&BlotFigure| f.proteins_on.len() != f.options.proteins.len();
    let strips = blots.figure.as_ref().filter(missing);
    let strips = strips.map(|f| strips_on(blots, &f.options.proteins, f.membrane));
    blots.edits.antibodies = there;
    if let (Some(n), Some(on)) = (&mut blots.normalise, divided) {
        n.divide_on = on;
    }
    if let (Some(figure), Some(on)) = (&mut blots.figure, strips) {
        figure.proteins_on = on;
    }
}

/// The antibodies and the figure's strips under their proteins' names now.
/// An antibody whose pictures show different proteins now is each one's.
pub(super) fn follow(blots: &mut GuidedBlots) {
    let mut now: Vec<BlotAntibody> = Vec::new();
    for antibody in std::mem::take(&mut blots.edits.antibodies) {
        let shown = blots
            .pictures
            .iter()
            .filter(|p| antibody.on.contains(&p.id));
        let mut split: Vec<BlotAntibody> = Vec::new();
        for picture in shown {
            let Some(protein) = &picture.protein else {
                continue;
            };
            match split.iter_mut().find(|a| a.protein == *protein) {
                Some(same) => same.on.push(picture.id.clone()),
                None => split.push(BlotAntibody {
                    protein: protein.clone(),
                    on: vec![picture.id.clone()],
                    ..antibody.clone()
                }),
            }
        }
        // Pictures without a name or that can't be read keep theirs too.
        let named = |id: &String| split.iter().any(|a| a.on.contains(id));
        let rest: Vec<String> = antibody
            .on
            .iter()
            .filter(|id| !named(id))
            .cloned()
            .collect();
        if split.is_empty() || !rest.is_empty() {
            match split.iter().position(|a| a.protein == antibody.protein) {
                Some(same) => split[same].on.extend(rest),
                None => split.push(BlotAntibody {
                    on: rest,
                    ..antibody
                }),
            }
        }
        // Two that were one antibody's are one again.
        for antibody in split {
            let same = |a: &&mut BlotAntibody| anywhere(a) == anywhere(&antibody);
            match now.iter_mut().find(same) {
                Some(same) => same.on.extend(antibody.on),
                None => now.push(antibody),
            }
        }
    }
    for antibody in &mut now {
        antibody.on.sort_unstable();
        antibody.on.dedup();
    }
    blots.edits.antibodies = now;
    let renamed = blots.figure.as_ref().map(|figure| {
        let each = figure.options.proteins.iter().zip(&figure.proteins_on);
        let each = each.map(|(name, place)| {
            let now = place.as_ref().and_then(|place| name_at(blots, place));
            now.unwrap_or_else(|| name.clone())
        });
        each.collect::<Vec<_>>()
    });
    if let (Some(figure), Some(names)) = (&mut blots.figure, renamed) {
        figure.options.proteins = names;
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sandhill_proto::*;
    use serde_json::json;

    use super::super::named_tests::Bench;
    use super::super::normalise::save_normalise;
    use super::super::record::save_blots;
    use super::*;

    const GAPDH: [&str; 2] = ["data/blot1_GAPDH.tif", "data/blot2_GAPDH.tif"];
    const PSA: [&str; 2] = ["data/blot1_PSA.tif", "data/blot2_PSA.tif"];

    /// The two blots with GAPDH measured on each too, divided by it, with
    /// both antibodies written down and the blot for a figure made.
    fn chosen(older: bool) -> Bench {
        let bench = Bench::new();
        bench.change(|analysis| {
            let blots = analysis.blots.as_mut().unwrap();
            for (membrane, id) in (1..).zip(GAPDH) {
                let mut picture = blots.pictures[0].clone();
                (picture.id, picture.file) = (id.into(), id.into());
                (picture.membrane, picture.role) = (membrane, BlotRole::LoadingProtein);
                picture.protein = Some("GAPDH".into());
                blots.pictures.push(picture);
                let psa = PSA[membrane as usize - 1];
                let bands = blots.bands.iter().filter(|b| b.picture == psa);
                let mut bands: Vec<BlotBand> = bands.cloned().collect();
                for band in &mut bands {
                    band.picture = id.into();
                    band.volume = 1000.0 + 100.0 * f64::from(band.lane);
                }
                blots.bands.extend(bands);
            }
            blots.figure = Some(BlotFigure {
                options: BlotFigureOptions {
                    proteins: ["GAPDH", "Total protein", "PSA"].map(Into::into).into(),
                    ..BlotFigureOptions::default()
                },
                membrane: 2,
                ..BlotFigure::default()
            });
        });
        bench.samples(|_| {});
        divide(&bench, Some(BlotDivide::Protein("GAPDH".into())));
        save(&bench, |edits| {
            edits.antibodies = ["PSA", "GAPDH"].map(antibody).into();
        });
        if older {
            bench.change(|analysis| {
                let blots = analysis.blots.as_mut().unwrap();
                for antibody in &mut blots.edits.antibodies {
                    antibody.on.clear();
                }
                blots.normalise.as_mut().unwrap().divide_on.clear();
                blots.figure.as_mut().unwrap().proteins_on.clear();
            });
        }
        bench
    }

    fn antibody(protein: &str) -> BlotAntibody {
        BlotAntibody {
            protein: protein.into(),
            maker: format!("{protein}'s maker"),
            ..BlotAntibody::default()
        }
    }

    fn save(bench: &Bench, change: impl FnOnce(&mut BlotEdits)) {
        let blots = bench.blots();
        let mut edits = blots.edits;
        change(&mut edits);
        save_blots(&bench.project, blots.revision, edits, false).unwrap();
    }

    fn name(bench: &Bench, picture: &str, protein: &str) {
        save(bench, |edits| edits.pictures.push(json(picture, protein)));
    }

    fn json(picture: &str, protein: &str) -> BlotPictureEdit {
        serde_json::from_value(json!({"id": picture, "protein": protein})).unwrap()
    }

    /// Normalise worked out again, as Bands' Continue does.
    fn divide(bench: &Bench, by: Option<BlotDivide>) -> BlotNormalise {
        bench.change(|analysis| {
            for step in &mut analysis.steps {
                if step.id == GuidedStepId::Bands {
                    step.status = GuidedStatus::Done;
                }
            }
        });
        let revision = bench.blots().revision;
        let saved = save_normalise(&bench.project, revision, by, None, None, false);
        saved.unwrap().normalise.unwrap()
    }

    /// Each antibody's name now, by the name it was written down for.
    fn antibodies(blots: &GuidedBlots) -> Vec<String> {
        let each = blots.edits.antibodies.iter();
        let each = each.map(|a| format!("{} is {}", a.maker.replace("'s maker", ""), a.protein));
        each.collect()
    }

    fn ratios(n: &BlotNormalise) -> Vec<Option<f64>> {
        n.rows.iter().map(|r| r.ratio).collect()
    }

    #[test]
    fn what_was_chosen_for_a_protein_stays_with_it_under_another_name() {
        for older in [false, true] {
            let bench = chosen(older);
            let before = divide(&bench, None);
            // One blot, then the other, as a person names them.
            name(&bench, GAPDH[0], "GAPDH (14C10)");
            assert_eq!(
                antibodies(&bench.blots()),
                ["PSA is PSA", "GAPDH is GAPDH (14C10)", "GAPDH is GAPDH"],
                "each blot's"
            );
            name(&bench, GAPDH[1], "GAPDH (14C10)");
            let now = divide(&bench, None);
            assert_eq!(now.divide.label(), "GAPDH (14C10)");
            assert_eq!(ratios(&now), ratios(&before));
            let blots = bench.blots();
            assert_eq!(antibodies(&blots), ["PSA is PSA", "GAPDH is GAPDH (14C10)"]);
            let strips = blots.figure.unwrap().options.proteins;
            assert_eq!(strips, ["GAPDH (14C10)", "Total protein", "PSA"]);
        }
    }

    #[test]
    fn a_name_emptied_doubled_or_changed_over_loses_nothing() {
        let bench = chosen(false);
        for on_the_way in [["", ""], ["PSA", "PSA"], ["A", "B"]] {
            for (picture, to) in GAPDH.iter().zip(on_the_way) {
                name(&bench, picture, to);
            }
            for picture in GAPDH {
                name(&bench, picture, "GAPDH");
            }
            let blots = bench.blots();
            assert_eq!(antibodies(&blots), ["PSA is PSA", "GAPDH is GAPDH"]);
            let strips = blots.figure.unwrap().options.proteins;
            assert_eq!(strips, ["GAPDH", "Total protein", "PSA"]);
        }
        // The two proteins' names were the wrong way round.
        for (gapdh, psa) in GAPDH.iter().zip(PSA) {
            save(&bench, |edits| {
                edits
                    .pictures
                    .extend([json(gapdh, "PSA"), json(psa, "GAPDH")]);
            });
        }
        assert_eq!(antibodies(&bench.blots()), ["PSA is GAPDH", "GAPDH is PSA"]);
    }

    #[test]
    fn a_loading_control_that_isnt_one_any_more_is_said() {
        let bench = chosen(false);
        save(&bench, |edits| {
            for id in GAPDH {
                let mut edit = json(id, "GAPDH");
                edit.role = Some(BlotRole::NotUsed);
                edits.pictures.push(edit);
            }
        });
        let now = divide(&bench, None);
        assert_eq!(now.divide, BlotDivide::Total);
        let said: Vec<&str> = now.checks.iter().map(|c| c.text.as_str()).collect();
        assert!(said.contains(&"The bands were divided by GAPDH before, which isn't one of the loading controls now: they are divided by total protein now."), "{said:?}");
        // Said once: the choice is Sandhill's now, and stands.
        let again = divide(&bench, None);
        assert!(!again.checks.iter().any(|c| c.text.contains("before")));
    }

    fn renames() -> impl Strategy<Value = Vec<(usize, usize)>> {
        prop::collection::vec((0..4usize, 0..5usize), 0..12)
    }

    proptest! {
        #[test]
        fn names_typed_on_the_way_never_move_a_choice(renames in renames()) {
            let mut blots = GuidedBlots::default();
            let pictures = [GAPDH[0], GAPDH[1], PSA[0], PSA[1]];
            let start = ["GAPDH", "GAPDH", "PSA", "PSA"];
            for (id, protein) in pictures.iter().zip(start) {
                blots.pictures.push(BlotPicture {
                    id: id.to_string(),
                    file: id.to_string(),
                    protein: Some(protein.into()),
                    ..serde_json::from_value(json!({
                        "id": "", "file": "", "sha256": "", "width": 1, "height": 1,
                        "stored_bits": 16, "colour": "grey", "compression": "none",
                        "brightest": 1.0, "saturated": 0, "role": "interest", "membrane": 1
                    })).unwrap()
                });
                blots.asks.push(BlotAsk {
                    picture: id.to_string(), band: 0, lane: 0, row: 1.0, whole: false,
                });
            }
            let divided = BlotDivide::Protein("GAPDH".into());
            let earlier = BlotNormalise {
                divide_on: divide_on(&blots, &divided),
                divide: divided.clone(),
                ..BlotNormalise::default()
            };
            blots.edits.antibodies = ["PSA", "GAPDH"].map(antibody).into();
            let mut edits = blots.edits.clone();
            remember(&mut blots, &mut edits);
            let first = blots.edits.antibodies.clone();
            for (picture, to) in renames {
                let to = ["", "GAPDH", "PSA", "ACTB", "GAPDH (14C10)"][to];
                blots.pictures[picture].protein = Some(to.to_string()).filter(|t| !t.is_empty());
                follow(&mut blots);
                // Each picture's antibody is the one written down for it.
                for (p, was) in blots.pictures.iter().zip(start) {
                    let Some(protein) = &p.protein else { continue };
                    let its = blots.edits.antibodies.iter().filter(|a| a.on.contains(&p.id));
                    let its: Vec<_> = its.map(|a| (&a.protein, a.maker.clone())).collect();
                    prop_assert_eq!(its, vec![(protein, format!("{was}'s maker"))]);
                }
                // What divides is one of its own bands, or said to be gone.
                if let Some(BlotDivide::Protein(now)) = divide_now(&blots, &earlier) {
                    let named = |id: &str| {
                        let place = BlotPlace { picture: id.to_string(), band: 0 };
                        name_at(&blots, &place) == Some(now.clone())
                    };
                    prop_assert!(GAPDH.iter().any(|id| named(id)), "{}", now);
                }
            }
            for (picture, protein) in blots.pictures.iter_mut().zip(start) {
                picture.protein = Some(protein.into());
            }
            follow(&mut blots);
            let sorted = |mut all: Vec<BlotAntibody>| {
                all.sort_by(|a, b| a.protein.cmp(&b.protein));
                all
            };
            prop_assert_eq!(sorted(blots.edits.antibodies.clone()), sorted(first));
            prop_assert_eq!(divide_now(&blots, &earlier), Some(divided));
        }
    }
}
