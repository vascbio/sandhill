//! The images read again (Juanjose, 2026-12-26): what a person said of a
//! field, its sample, role and why it is left out, belongs to the image it
//! is in, and stays when the file was saved again or couldn't be read for a
//! while. Another image than the results were worked out from puts them out
//! of date and says why; the same ones leave everything as it was.

use std::collections::{BTreeMap, BTreeSet};

use sandhill_proto::bench_samples::image_places;
use sandhill_proto::*;

use super::analysis::overlaps;

const OVERLAP: &str = "This tile overlaps another field from the same image. Stitch the tiles in the microscope software before measuring them together.";

/// Why an image was left out, short enough for a sentence.
pub(super) fn left_out_words(reason: &str) -> String {
    let reason = if reason == OVERLAP {
        "overlaps another field of the same image"
    } else {
        reason
    };
    reason.to_owned()
}

/// `fields` as read now, taken in with what was said of the same images.
/// Why the results aren't theirs any more; none when nothing changed, or
/// nothing was read before.
pub(super) fn taken_in(state: &mut GuidedImaging, mut fields: Vec<ImageField>) -> Option<String> {
    let mut said: Vec<ImageSaid> = state.fields.iter().map(said_of).collect();
    let read: BTreeSet<String> = said.iter().flat_map(|s| s.images.clone()).collect();
    let mut away = std::mem::take(&mut state.away);
    away.retain(|s| s.images.is_disjoint(&read));
    said.append(&mut away);
    let first = said.is_empty();

    let mut there = vec![false; said.len()];
    let mut known = Vec::new();
    for (i, field) in fields.iter_mut().enumerate() {
        let places = image_places(field);
        let mut of = Vec::new();
        for (s, there) in said.iter().zip(&mut there) {
            if !s.images.is_disjoint(&places) {
                *there = true;
                of.push(s);
            }
        }
        if of.is_empty() {
            continue;
        }
        known.push(i);
        // Several are one now, or one is several: files of one channel each.
        if of.iter().all(|s| s.sample == of[0].sample) {
            field.sample.clone_from(&of[0].sample);
        }
        if of.iter().all(|s| s.role == of[0].role) {
            field.role = of[0].role;
        }
        field.exclusion = of.iter().find_map(|s| s.exclusion.clone());
    }
    leave_out_overlaps(&mut fields, &known);

    let why = why(&state.fields, &fields).filter(|_| !first);
    for field in &mut fields {
        let before = state.fields.iter().find(|old| old.id == field.id);
        if let Some(before) = before.filter(|before| same(before, field)) {
            field.warnings.clone_from(&before.warnings);
        } else if field.exclusion.as_deref() == Some(OVERLAP) {
            field.warnings.push(OVERLAP.into());
        }
    }
    let gone = said.into_iter().zip(there);
    state.away = gone.filter(|(_, there)| !there).map(|(s, _)| s).collect();
    state.fields = fields;
    why
}

fn said_of(field: &ImageField) -> ImageSaid {
    ImageSaid {
        images: image_places(field),
        sample: field.sample.clone(),
        role: field.role,
        exclusion: field.exclusion.clone(),
    }
}

/// No part of an image counts twice. The tile a person chose of two that
/// overlap stays the one, so the `known` fields come before the new ones.
fn leave_out_overlaps(fields: &mut [ImageField], known: &[usize]) {
    let new = (0..fields.len()).filter(|i| !known.contains(i));
    let mut before: Vec<usize> = Vec::new();
    for i in known.iter().copied().chain(new) {
        let on = |j: &usize| overlaps(&fields[i], &fields[*j]);
        let out = if known.contains(&i) {
            let used = |j: &&usize| fields[**j].exclusion.is_none();
            fields[i].exclusion.is_none() && before.iter().filter(used).any(on)
        } else {
            before.iter().any(on)
        };
        if out {
            fields[i].exclusion = Some(OVERLAP.into());
        }
        before.push(i);
    }
}

/// Whether two readings are of the same image, whatever is said of it, and
/// whenever its file was touched.
fn same(a: &ImageField, b: &ImageField) -> bool {
    let read = |field: &ImageField| {
        let mut field = field.clone();
        for plane in &mut field.planes {
            plane.modified = None;
            plane.reader_version.clear();
        }
        ImageField {
            sample: String::new(),
            role: ImageRole::Sample,
            exclusion: None,
            pixel_from: None,
            // Worked out from the pixels and Channels after reading.
            sharpest: 0,
            sum_first: 0,
            sum_count: 0,
            ranges: Vec::new(),
            warnings: Vec::new(),
            ..field
        }
    };
    read(a) == read(b)
}

fn why(before: &[ImageField], now: &[ImageField]) -> Option<String> {
    let files = |fields: &[ImageField]| -> BTreeMap<String, String> {
        let planes = fields.iter().flat_map(|field| &field.planes);
        planes.map(|p| (p.file.clone(), p.sha256.clone())).collect()
    };
    let (was, is) = (files(before), files(now));
    let (mut saved, mut gone) = (Vec::new(), Vec::new());
    for (file, sha256) in &was {
        match is.get(file) {
            None => gone.push(file),
            Some(now) if now != sha256 => saved.push(file),
            Some(_) => {}
        }
    }
    let new: Vec<_> = is.keys().filter(|file| !was.contains_key(*file)).collect();
    let mut said = Vec::new();
    for (files, one, more) in [
        (saved, "was saved again", "were saved again"),
        (gone, "can't be read now", "can't be read now"),
        (new, "can be read now", "can be read now"),
    ] {
        if !files.is_empty() {
            let verb = if files.len() == 1 { one } else { more };
            said.push(format!("{} {verb}", named(&files)));
        }
    }
    if said.is_empty() {
        let is = |f: &ImageField| before.iter().any(|old| old.id == f.id && same(old, f));
        if before.len() == now.len() && now.iter().all(is) {
            return None;
        }
        let sizes = |fields: &[ImageField]| -> Vec<_> {
            let size = |f: &ImageField| (f.id.clone(), [f.pixel_x_um, f.pixel_y_um]);
            fields.iter().map(size).collect()
        };
        let another = before.len() == now.len() && sizes(before) != sizes(now);
        said.push(if another {
            "The pixel size read from the files changed".into()
        } else {
            "The images were put together another way".into()
        });
    }
    let last = said.pop()?;
    let said = if said.is_empty() {
        last
    } else {
        format!("{}, and {last}", said.join(", "))
    };
    Some(format!(
        "{said} since this was worked out: confirm Your images again."
    ))
}

/// Up to three files by name, else how many.
fn named(files: &[&String]) -> String {
    let name = |file: &String| file.strip_prefix("data/").unwrap_or(file).to_owned();
    match files {
        [one] => name(one),
        [first @ .., last] if files.len() <= 3 => {
            let first: Vec<String> = first.iter().map(|file| name(file)).collect();
            format!("{} and {}", first.join(", "), name(last))
        }
        _ => format!("{} image files", files.len()),
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use serde_json::json;

    use super::super::analysis::update_samples;
    use super::*;

    /// A field of one image of `file`, 100 µm wide, at this place on the
    /// stage.
    fn field(id: usize, file: &str, series: u32, sha256: &str, x: Option<f64>) -> ImageField {
        serde_json::from_value(json!({
            "id": format!("f{id}-{}", series + 1), "name": file, "sample": file[..3],
            "role": "sample", "format": "nd2", "bytes": 1, "width": 100, "height": 100,
            "slices": 1, "time_points": 1, "pixel_x_um": 1.0, "pixel_y_um": 1.0,
            "z_step_um": null, "stage_x_um": x, "stage_y_um": x.map(|_| 0.0), "channels": [],
            "planes": [{"file": format!("data/{file}"), "series": series, "channel": 0,
                        "reader_version": "1", "sha256": sha256, "modified": [1, 1]}],
            "serial_settings": {}, "display_only": false, "thumbnail": false, "warnings": [],
            "exclusion": null, "sharpest": 0, "sum_first": 0, "sum_count": 1, "ranges": []
        }))
        .unwrap()
    }

    fn read(fields: Vec<ImageField>) -> GuidedImaging {
        let mut state = GuidedImaging::default();
        assert_eq!(taken_in(&mut state, fields), None, "the first time");
        state
    }

    #[test]
    fn the_same_images_change_nothing_whenever_they_were_touched() {
        let fields = || {
            vec![
                field(1, "P01.nd2", 0, "a", None),
                field(2, "P02.nd2", 0, "b", None),
            ]
        };
        let mut state = read(fields());
        state.fields[0].sample = "patient 1".into();
        state.fields[1].exclusion = Some("Out of focus".into());
        let before = state.clone();
        let mut again = fields();
        again[0].planes[0].modified = Some([2, 2]);
        again[1].planes[0].reader_version = "2".into();
        assert_eq!(taken_in(&mut state, again), None);
        assert_eq!(state.fields[0].planes[0].modified, Some([2, 2]));
        for (is, was) in state.fields.iter().zip(&before.fields) {
            assert_eq!((&is.sample, &is.exclusion), (&was.sample, &was.exclusion));
        }
    }

    #[test]
    fn what_changed_is_said_in_one_line() {
        let all = [
            ("P01.nd2", "a"),
            ("P02.nd2", "b"),
            ("P03.nd2", "c"),
            ("P04.nd2", "d"),
        ];
        let of = |files: &[(&str, &str)]| -> Vec<ImageField> {
            let each = files.iter().map(|(file, sha256)| {
                let at = all.iter().position(|(f, _)| f == file).unwrap();
                field(at + 1, file, 0, sha256, None)
            });
            each.collect()
        };
        let why = |then: &[(&str, &str)], now: &[(&str, &str)]| {
            taken_in(&mut read(of(then)), of(now)).unwrap()
        };
        let since = "since this was worked out: confirm Your images again.";
        assert_eq!(
            why(&all[..2], &[("P01.nd2", "z"), all[1]]),
            format!("P01.nd2 was saved again {since}")
        );
        assert_eq!(
            why(&all[..3], &[("P01.nd2", "z"), ("P02.nd2", "z"), all[3]]),
            format!(
                "P01.nd2 and P02.nd2 were saved again, P03.nd2 can't be read now, and P04.nd2 can be read now {since}"
            )
        );
        let every = all.map(|(file, _)| (file, "z"));
        assert_eq!(
            why(&all, &every),
            format!("4 image files were saved again {since}")
        );
        let mut turned = of(&all);
        turned[0].width = 50;
        assert_eq!(
            taken_in(&mut read(of(&all)), turned).unwrap(),
            format!("The images were put together another way {since}")
        );
        let mut sized = of(&all);
        sized[0].pixel_x_um = Some(0.5);
        assert_eq!(
            taken_in(&mut read(of(&all)), sized).unwrap(),
            format!("The pixel size read from the files changed {since}")
        );
    }

    /// The tile a person chose of two that overlap stays the one.
    #[test]
    fn the_tile_that_was_chosen_stays_chosen() {
        let tiles = |sha256: &str| {
            let tile = |n: u32| field(1, "P01.nd2", n, sha256, Some(f64::from(n) * 60.0));
            vec![tile(0), tile(1)]
        };
        let mut state = read(tiles("a"));
        let out = |state: &GuidedImaging| -> Vec<Option<String>> {
            state.fields.iter().map(|f| f.exclusion.clone()).collect()
        };
        assert_eq!(out(&state), [None, Some(OVERLAP.into())]);
        assert_eq!(state.fields[1].warnings, [OVERLAP]);
        let mine = Some("Out of focus".to_string());
        state.fields[0].exclusion.clone_from(&mine);
        state.fields[1].exclusion = None;
        assert!(taken_in(&mut state, tiles("b")).is_some());
        assert_eq!(out(&state), [mine, None]);
    }

    #[test]
    fn the_methods_name_the_samples_and_images_left_out_with_their_reasons() {
        let mut analysis: GuidedAnalysis = serde_json::from_value(json!({
            "version": 1, "kind": "immunofluorescence", "language": "r", "name": "PSMA", "inputs": [], "steps": []
        }))
        .unwrap();
        let said = |analysis: &GuidedAnalysis| super::super::left_out_methods(analysis);
        let mut state = saved(&[(true, false); 6]);
        analysis.imaging = Some(Box::new(state.clone()));
        assert_eq!(said(&analysis), None);
        state.samples.rows[1].keep = false;
        state.fields[2].exclusion = Some("Out of focus.".into());
        state.fields[3].exclusion = Some(OVERLAP.into());
        analysis.imaging = Some(Box::new(state.clone()));
        assert_eq!(
            said(&analysis).unwrap(),
            "P02 (Normal) was left out of the comparison. Every image of P03 (Normal) was left out (Out of focus), so it was not compared. Every image of P04 (Normal) was left out (overlaps another field of the same image), so it was not compared. 2 images were left out: P03.nd2 (Out of focus); P04.nd2 (overlaps another field of the same image)."
        );
        // More than a sentence holds: how many for each reason.
        let extra = (7..=12).map(|i| {
            let mut field = field(i, "P01.nd2", i as u32, "a", None);
            field.exclusion = Some("Out of focus".into());
            field
        });
        state.fields.extend(extra);
        analysis.imaging = Some(Box::new(state));
        let end = " 8 images were left out: 7 (Out of focus); 1 (overlaps another field of the same image). Each is named with its reason in results/images/fields.tsv.";
        assert!(
            said(&analysis).unwrap().ends_with(end),
            "{:?}",
            said(&analysis)
        );
    }

    /// Channels in files of their own that are put together now: the name
    /// they all have, and left out if one was.
    #[test]
    fn channel_files_put_together_keep_what_was_said_of_them() {
        let apart = || {
            vec![
                field(1, "P01_w1.tif", 0, "a", None),
                field(2, "P01_w2.tif", 0, "b", None),
            ]
        };
        let mut state = read(apart());
        for field in &mut state.fields {
            field.sample = "patient 1".into();
        }
        state.fields[1].exclusion = Some("Bleached".into());
        let mut together = apart();
        let mut second = together.pop().unwrap();
        together[0].planes.append(&mut second.planes);
        assert!(taken_in(&mut state, together).is_some());
        let one = &state.fields[0];
        assert_eq!(
            (one.sample.as_str(), one.exclusion.as_deref()),
            ("patient 1", Some("Bleached"))
        );
    }

    #[derive(Debug, Clone)]
    enum Step {
        /// Each of the four files as it is now: saved 0 to 2 times, or gone.
        Read([Option<u8>; 4]),
        Name(usize, u8),
        LeaveOut(usize, Option<u8>),
    }

    fn steps() -> impl Strategy<Value = Vec<Step>> {
        let file = prop::option::weighted(0.7, 0..3u8);
        let step = prop_oneof![
            [file.clone(), file.clone(), file.clone(), file].prop_map(Step::Read),
            (0..4usize, any::<u8>()).prop_map(|(i, name)| Step::Name(i, name)),
            (0..4usize, prop::option::of(any::<u8>())).prop_map(|(i, why)| Step::LeaveOut(i, why)),
        ];
        prop::collection::vec(step, 0..14)
    }

    proptest! {
        /// Whatever is read in between, an image has the name and the reason
        /// that a person last gave it, and the results are put out of date
        /// when one of the images is another, and only then.
        #[test]
        fn what_was_said_stays_with_its_image(steps in steps()) {
            const FILES: [&str; 4] = ["P01.nd2", "P02.nd2", "P03.nd2", "P04.nd2"];
            let read = |as_now: &[Option<u8>; 4]| -> Vec<ImageField> {
                let there = as_now.iter().enumerate();
                let there = there.filter_map(|(i, saved)| Some((i, (*saved)?)));
                there.map(|(i, saved)| field(i + 1, FILES[i], 0, &saved.to_string(), None)).collect()
            };
            let mut state = GuidedImaging::default();
            let mut now = [Some(0); 4];
            taken_in(&mut state, read(&now));
            let mut said: [(String, Option<String>); 4] =
                FILES.map(|file| (file[..3].to_owned(), None));
            for step in steps {
                match step {
                    Step::Read(files) => {
                        let why = taken_in(&mut state, read(&files));
                        prop_assert_eq!(why.is_some(), files != now, "{:?}", why);
                        now = files;
                    }
                    Step::Name(i, name) => {
                        if let Some(f) = state.fields.iter_mut().find(|f| f.name == FILES[i]) {
                            f.sample = format!("sample {name}");
                            said[i].0.clone_from(&f.sample);
                        }
                    }
                    Step::LeaveOut(i, why) => {
                        if let Some(f) = state.fields.iter_mut().find(|f| f.name == FILES[i]) {
                            f.exclusion = why.map(|n| format!("reason {n}"));
                            said[i].1.clone_from(&f.exclusion);
                        }
                    }
                }
                prop_assert_eq!(state.fields.len() + state.away.len(), 4);
                for f in &state.fields {
                    let i = FILES.iter().position(|file| *file == f.name).unwrap();
                    prop_assert_eq!((&f.sample, &f.exclusion), (&said[i].0, &said[i].1));
                }
            }
        }
    }

    /// Six people's images, Your samples saved with these ticks and groups.
    fn saved(answers: &[(bool, bool); 6]) -> GuidedImaging {
        let mut state = read(
            (1..=6)
                .map(|i| field(i, &format!("P0{i}.nd2"), 0, "a", None))
                .collect(),
        );
        update_samples(&mut state);
        state.samples.unit = Some(ImageSampleUnit::Person);
        state.samples.group_factor = Some("tissue".into());
        for (row, (keep, tumour)) in state.samples.rows.iter_mut().zip(answers) {
            row.keep = *keep;
            let group = if *tumour { "Tumour" } else { "Normal" };
            row.factors = BTreeMap::from([("tissue".into(), group.into())]);
        }
        state.saved_samples = state.bench_samples();
        update_samples(&mut state);
        state
    }

    proptest! {
        /// Names corrected, doubled or typed letter by letter: a sample left
        /// out never counts by itself, and the groups and the control are
        /// the same ones again as soon as each image has its own name.
        #[test]
        fn a_new_name_moves_no_tick_and_no_control(
            answers in prop::array::uniform6(any::<(bool, bool)>()),
            names in prop::collection::vec((0..6usize, 0..6usize), 0..12),
        ) {
            let mut state = saved(&answers);
            let before = state.clone();
            for (i, name) in names {
                state.fields[i].sample = ["P01", "P04", "Q", "person 2", "P05_Tumour", "R_1"][name].into();
                update_samples(&mut state);
                let row = |f: &ImageField| {
                    let at = state.samples.rows.iter().position(|r| r.sample == f.sample).unwrap();
                    (at, &state.samples.rows[at])
                };
                let rows: BTreeSet<usize> = state.fields.iter().map(|f| row(f).0).collect();
                let each_its_own = rows.len() == 6;
                for (f, (keep, _)) in state.fields.iter().zip(&answers) {
                    let row = row(f).1;
                    // Made one with another's: it says which images count now.
                    let said = state.samples.checks.iter().any(|c| c.starts_with(&f.sample));
                    prop_assert!(row.keep == *keep || (!each_its_own && said), "{:?}", state.samples);
                }
                if each_its_own {
                    prop_assert_eq!(state.groups(), before.groups());
                    for (is, was) in state.samples.rows.iter().zip(&before.samples.rows) {
                        prop_assert_eq!(&is.factors, &was.factors);
                    }
                }
            }
            for (field, was) in state.fields.iter_mut().zip(&before.fields) {
                field.sample.clone_from(&was.sample);
            }
            update_samples(&mut state);
            prop_assert_eq!(state.samples, before.samples);
        }
    }
}
