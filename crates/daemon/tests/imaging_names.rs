//! What a person said of the samples and images of an immunofluorescence
//! analysis stays with the images themselves when a sample or its group has
//! another name and when the images are read again (Juanjose, 2026-12-26).
//! A stand-in answers for the image readers, as the pixels don't matter
//! here; the numbers are worked out in a real R, beside plain R.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use sandhill_proto::bench_samples::comparison_now;
use sandhill_proto::client::Client;
use sandhill_proto::*;
use serde_json::json;

use crate::common;
use crate::imaging::{daemon_reading_with, finished, no_comparison, read};
use crate::left_out_r::plain_r;

const COMPARE: usize = 8;
const SAMPLES: [&str; 8] = [
    "P01_Normal",
    "P01_Tumour",
    "P02_Normal",
    "P02_Tumour",
    "P03_Normal",
    "P03_Tumour",
    "P04_Normal",
    "P04_Tumour",
];

/// Two channels and one slice, or a file that can't be read. It takes no
/// argument of 128 KB or more, as Linux starts no program with one: the
/// readers' own program was handed over so, and read nothing there.
const READER: &str = r#"#!/bin/sh
for given; do
  if [ ${#given} -ge 131072 ]; then
    echo "Argument list too long" >&2
    exit 126
  fi
done
path=$(sed 's/.*"path":"\([^"]*\)".*/\1/')
if grep -q broken "$path"; then
  echo '[{"series":0,"error":"The end of the file is missing."}]'
  exit
fi
channel() { printf '{"name":"%s","dye":null,"excitation_nm":null,"emission_nm":null,"colour":null,"bit_depth":12,"stored_bits":16,"settings":{}}' "$1"; }
seen='{"focus":[1.5],"range":{"low":1.0,"high":9.0},"values":[1.0,5.0,9.0],"histogram":null,"slice_values":[[1.0,5.0,9.0]]}'
printf '[{"series":0,"version":"stand-in","format":"nd2","highlights":[%s,%s],"name":null,"width":512,"height":512,"slices":1,"time_points":1,"pixel_x_um":0.31,"pixel_y_um":0.31,"z_step_um":null,"stage_x_um":null,"stage_y_um":null,"channels":[%s,%s],"serial_settings":{},"display_only":false,"thumbnail":false}]' \
  "$seen" "$seen" "$(channel DAPI)" "$(channel PSMA)"
"#;

/// The PSMA-positive share of a field's area, made up, by its file.
fn share(file: &str) -> f64 {
    let file = file.trim_start_matches("data/");
    let n = SAMPLES.iter().position(|s| file.starts_with(s)).unwrap();
    let least = if n % 2 == 0 { 0.11 } else { 0.34 };
    let part = if file.contains("field02") { 0.013 } else { 0.0 };
    least + 0.01 * (n * 5 % 7) as f64 + part
}

struct Bench {
    client: Client,
    project: String,
    images: PathBuf,
}

impl Bench {
    async fn new(root: &Path) -> (Self, tokio::process::Child) {
        let reader = root.join("reader");
        fs::write(&reader, READER).unwrap();
        fs::set_permissions(&reader, fs::Permissions::from_mode(0o755)).unwrap();
        let images = root.join("microscope");
        fs::create_dir(&images).unwrap();
        for sample in SAMPLES {
            for field in ["field01", "field02"] {
                let file = format!("{sample}_{field}.nd2");
                fs::write(images.join(&file), format!("a stand-in for {file}")).unwrap();
            }
        }
        let (client, daemon) = daemon_reading_with(root, true, Some(&reader)).await;
        let project: String = client
            .call(Call::CreateImaging {
                parent: root.to_string_lossy().into(),
                name: "LNCaP PSMA".into(),
                folder: images.to_string_lossy().into(),
                sheet: None,
            })
            .await
            .unwrap();
        let bench = Self {
            client,
            project,
            images,
        };
        bench.read_images().await;
        (bench, daemon)
    }

    async fn now(&self) -> GuidedAnalysis {
        read(&self.client, &self.project).await
    }

    async fn images(&self) -> GuidedImaging {
        *self.now().await.imaging.unwrap()
    }

    /// Read Again, and the first read.
    async fn read_images(&self) {
        let job = self.client.call(Call::ReadImages {
            project: self.project.clone(),
            allow_scheduler_node: false,
            channel_endings: None,
        });
        finished(&self.client, job.await.unwrap()).await;
    }

    /// Your images confirmed, with other names for these samples.
    async fn name(&self, names: &[(&str, &str)]) -> GuidedImaging {
        let state = self.images().await;
        let assignments = state.fields.iter().map(|field| {
            let to = names.iter().find(|(from, _)| *from == field.sample);
            ImageAssignment {
                field: field.id.clone(),
                sample: to.map_or(field.sample.as_str(), |(_, to)| to).into(),
                role: field.role,
            }
        });
        let saved = self.client.call(Call::SaveImages {
            project: self.project.clone(),
            revision: state.revision,
            assignments: assignments.collect(),
            projection: state.settings.projection,
            field_choice: state.settings.field_choice,
            manual_pixel_um: None,
            pixel_for_all: false,
            without_brightness: None,
        });
        saved.await.unwrap()
    }

    async fn channels(&self) {
        let marker = |marker: &str, use_as| ImageMarker {
            marker: marker.into(),
            use_as,
            colour: None,
            source_channels: BTreeMap::new(),
        };
        let markers = vec![
            marker("DAPI", ImageChannelUse::Nuclei),
            marker("PSMA", ImageChannelUse::Marker),
        ];
        let revision = self.images().await.revision;
        let saved = self.client.call::<GuidedImaging>(Call::SaveImageChannels {
            project: self.project.clone(),
            revision,
            markers,
        });
        saved.await.unwrap();
    }

    /// Your samples saved, its rows as `answer` leaves them.
    async fn samples(&self, answer: impl Fn(&mut ImageSample)) -> GuidedImaging {
        let state = self.images().await;
        let mut samples = state.samples;
        samples.rows.iter_mut().for_each(answer);
        samples.unit = Some(ImageSampleUnit::Person);
        samples.group_factor = Some("group".into());
        let saved = self.client.call(Call::SaveImageSamples {
            project: self.project.clone(),
            revision: state.revision,
            samples,
        });
        saved.await.unwrap()
    }

    async fn leave_out(&self, file: &str, reason: &str) {
        let state = self.images().await;
        let field = state.fields.iter().find(|f| f.planes[0].file == file);
        let saved = self.client.call::<GuidedImaging>(Call::SetImageExclusion {
            project: self.project.clone(),
            revision: state.revision,
            field: field.unwrap().id.clone(),
            reason: Some(reason.into()),
        });
        saved.await.unwrap();
    }

    /// Image quality and Positive areas done, with each field's share of
    /// its area: every field that wasn't left out, of every sample.
    async fn measured(&self) {
        let mut now = self.now().await;
        let table = "results/tables/image-areas-1/comparison_fields.csv";
        let mut rows = String::from(
            "field,sample,region,region_name,measure,value,numerator,denominator,cells\n",
        );
        let area = 512.0 * 512.0 * 0.31 * 0.31;
        let fields = now.imaging.as_ref().unwrap().fields.iter();
        for field in fields.filter(|field| field.exclusion.is_none()) {
            let share = share(&field.planes[0].file);
            let (id, sample) = (&field.id, &field.sample);
            rows += &format!(
                "{id},{sample},,,area_fraction_1,{share},{},{area},0\n",
                share * area
            );
        }
        let folder = Path::new(&self.project);
        fs::create_dir_all(folder.join(table).parent().unwrap()).unwrap();
        fs::write(folder.join(table), rows).unwrap();
        now.steps[3].status = GuidedStatus::Done;
        let areas = &mut now.steps[7];
        assert_eq!(areas.id, GuidedStepId::PositiveAreas);
        areas.status = GuidedStatus::Done;
        areas.outputs = vec![table.into()];
        areas.facts = json!({
            "thresholds": [{"channel": 1, "value": 200.0, "method": "manual", "marker": "PSMA"}],
            "measures": [{"id": "area_fraction_1", "label": "PSMA-positive area share",
                          "selected": true, "pooling": "ratio", "vessel_column": null,
                          "channel": 1}],
            "histograms": [], "comparison_fields_table": table
        });
        let record = folder.join(GUIDED_RECORD);
        fs::write(record, serde_json::to_vec(&now).unwrap()).unwrap();
    }

    /// Compare groups in R: the control's name, and each group's n and mean
    /// with p, as the page has them.
    async fn compared(&self, comparison: ImageComparison) -> (String, [f64; 4], f64) {
        let state = self.images().await;
        let job = self.client.call(Call::CompareImageGroups {
            project: self.project.clone(),
            revision: state.revision,
            comparison,
            allow_scheduler_node: false,
            author: None,
        });
        finished(&self.client, job.await.unwrap()).await;
        let now = self.now().await;
        let step = &now.steps[COMPARE];
        assert_ne!(step.status, GuidedStatus::OutOfDate);
        let test = &step.facts["tests"][0];
        let (_, control) = test["comparison"]
            .as_str()
            .unwrap()
            .split_once(" - ")
            .unwrap();
        let samples = Path::new(&self.project).join(step.facts["samples_table"].as_str().unwrap());
        let samples = fs::read_to_string(samples).unwrap();
        let mut lines = samples
            .lines()
            .map(|l| l.split(',').map(|c| c.trim_matches('"')));
        let head: Vec<&str> = lines.next().unwrap().collect();
        let at = |name: &str| head.iter().position(|h| *h == name).unwrap();
        let (group, value) = (at("group"), at("value"));
        let (mut mine, mut others) = (Vec::new(), Vec::new());
        for line in lines {
            let cells: Vec<&str> = line.collect();
            let of = if cells[group] == control {
                &mut mine
            } else {
                &mut others
            };
            of.push(cells[value].parse::<f64>().unwrap());
        }
        let mean = |values: &[f64]| values.iter().sum::<f64>() / values.len() as f64;
        let numbers = [
            mine.len() as f64,
            mean(&mine),
            others.len() as f64,
            mean(&others),
        ];
        (control.into(), numbers, test["p_value"].as_f64().unwrap())
    }
}

/// The samples' ticks, in the page's order.
fn left_out(state: &GuidedImaging) -> Vec<&str> {
    let rows = state.samples.rows.iter().filter(|row| !row.keep);
    rows.map(|row| row.sample.as_str()).collect()
}

fn group<'a>(state: &'a GuidedImaging, sample: &str) -> &'a str {
    let row = state.samples.rows.iter().find(|r| r.sample == sample);
    &row.unwrap().factors["group"]
}

#[tokio::test]
async fn what_was_said_of_a_sample_stays_with_its_images_and_r_agrees() {
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (bench, _daemon) = Bench::new(&root).await;
    bench.name(&[]).await;
    bench.channels().await;
    // The first sample is left out: its group is the first still, so it
    // stays the control.
    let state = bench
        .samples(|row| row.keep = row.sample != "P01_Normal")
        .await;
    assert_eq!(state.groups(), ["Normal", "Tumour"]);
    let reason = "Out of focus";
    bench.leave_out("data/P02_Tumour_field02.nd2", reason).await;
    let field = |state: &GuidedImaging| {
        let fields = state.fields.iter();
        let mut fields = fields.filter(|f| f.exclusion.as_deref() == Some(reason));
        let one = fields.next().unwrap().planes[0].file.clone();
        assert!(fields.next().is_none());
        one
    };
    assert_eq!(field(&bench.images().await), "data/P02_Tumour_field02.nd2");

    let r = no_comparison().is_none();
    let of = |sample: usize| {
        let file = |part: &str| format!("data/{}_{part}.nd2", SAMPLES[sample]);
        (share(&file("field01")) + share(&file("field02"))) / 2.0
    };
    let mut expected = None;
    let pairs = ImageComparison {
        compare: CompareWith::Pairs,
        pairs: vec![["Tumour".into(), "Normal".into()]],
        figure: Some(GroupFigureOptions {
            names: BTreeMap::from([("Normal".into(), "Adjacent tissue".into())]),
            ..GroupFigureOptions::default()
        }),
        ..ImageComparison::default()
    };
    if r {
        bench.measured().await;
        let (control, numbers, p) = bench.compared(pairs.clone()).await;
        assert_eq!(control, "Normal");
        let normal = [2, 4, 6].map(of).map(|v| v.to_string()).join(", ");
        // One field of P02_Tumour is left out, so it is the other's share.
        let p02 = share("data/P02_Tumour_field01.nd2");
        let tumour = [of(1), p02, of(5), of(7)].map(|v| v.to_string()).join(", ");
        let (normal, tumour) = (format!("c({normal})"), format!("c({tumour})"));
        let rscript = PathBuf::from(std::env::var_os("SANDHILL_TEST_RSCRIPT").unwrap());
        let t = format!("t.test({tumour}, {normal})$p.value");
        let asked = [format!("mean({normal})"), format!("mean({tumour})"), t];
        let plain = plain_r(&rscript, &root, &asked.each_ref().map(String::as_str));
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        assert_eq!((numbers[0], numbers[2]), (3.0, 4.0));
        assert!(
            close(numbers[1], plain[0]) && close(numbers[3], plain[1]),
            "{numbers:?} {plain:?}"
        );
        assert!(close(p, plain[2]), "{p} and plain R's {}", plain[2]);
        expected = Some((numbers, p));

        // The same as an older Sandhill left it, which took Tumour as the
        // control once the first Normal was left out, and didn't write it
        // down: R's name of the comparison tells.
        let file = Path::new(&bench.project).join(GUIDED_RECORD);
        let kept = fs::read(&file).unwrap();
        let mut older: GuidedAnalysis = serde_json::from_slice(&kept).unwrap();
        let facts = &mut older.steps[COMPARE].facts;
        assert_eq!(facts["tests"][0]["comparison"], "Tumour - Normal");
        facts["tests"][0]["comparison"] = json!("Normal - Tumour");
        facts["control"] = json!(null);
        facts["comparison"] = json!(ImageComparison::default());
        fs::write(&file, serde_json::to_vec(&older).unwrap()).unwrap();
        let step = &bench.now().await.steps[COMPARE];
        assert_eq!(step.status, GuidedStatus::OutOfDate);
        assert_eq!(
            step.why.as_deref(),
            Some(
                "The control group is Normal now, the first in Your samples. This was compared with Tumour."
            )
        );
        fs::write(&file, kept).unwrap();
    } else {
        bench.measured().await;
    }

    // The same images read again, all touched since: nothing goes.
    let before = bench.now().await;
    for image in fs::read_dir(&bench.images).unwrap() {
        let mut touch = Command::new("/usr/bin/touch");
        touch
            .args(["-t", "202612010101"])
            .arg(image.unwrap().path());
        assert!(touch.status().unwrap().success());
    }
    bench.read_images().await;
    let after = bench.now().await;
    for (was, is) in before.steps.iter().zip(&after.steps) {
        assert_eq!(
            (was.status, &was.outputs),
            (is.status, &is.outputs),
            "{:?}",
            was.id
        );
        assert_eq!(is.why, None);
    }
    let (was, is) = (before.imaging.unwrap(), after.imaging.unwrap());
    assert_eq!(
        (&is.samples, &is.channel_map),
        (&was.samples, &was.channel_map)
    );
    assert_eq!(field(&is), "data/P02_Tumour_field02.nd2");

    // Another name for the sample left out, letter by letter, and as
    // another's on the way.
    for (from, to) in [("P01_Normal", "P02_Normal"), ("P02_Tumour", "P2_Tumour")] {
        bench.name(&[(from, to)]).await;
    }
    let state = bench.images().await;
    assert!(
        state
            .samples
            .checks
            .iter()
            .any(|c| c.contains("images that you left out"))
    );
    let assignments = state.fields.iter().map(|field| ImageAssignment {
        field: field.id.clone(),
        sample: match field.planes[0].file.as_str() {
            file if file.contains("P01_Normal") => "patient 1".into(),
            file if file.contains("P02_Tumour") => "patient 2 Tumour".into(),
            file => file["data/".len()..].split("_field").next().unwrap().into(),
        },
        role: field.role,
    });
    let saved = bench.client.call::<GuidedImaging>(Call::SaveImages {
        project: bench.project.clone(),
        revision: state.revision,
        assignments: assignments.collect(),
        projection: state.settings.projection,
        field_choice: state.settings.field_choice,
        manual_pixel_um: None,
        pixel_for_all: false,
        without_brightness: None,
    });
    let state = saved.await.unwrap();
    assert_eq!(left_out(&state), ["patient 1"]);
    assert_eq!(state.samples.rows[0].sample, "patient 1", "its row's place");
    assert_eq!(
        (
            group(&state, "patient 1"),
            group(&state, "patient 2 Tumour")
        ),
        ("Normal", "Tumour")
    );
    let notes = state.samples.checks.join(" ");
    assert!(notes.contains("patient 1 (P01_Normal) and patient 2 Tumour (P02_Tumour) keep their ticks and groups under their new names."), "{notes}");

    // Its group under another name too: the control is the same one, and so
    // are the pair that was picked and the figure's word for it.
    bench.channels().await;
    let rename = |row: &mut ImageSample| {
        let group = row.factors.get_mut("group").unwrap();
        if group == "Normal" {
            *group = "Zone N".into();
        }
    };
    let state = bench.samples(rename).await;
    assert!(
        state.samples.checks.is_empty(),
        "{:?}",
        state.samples.checks
    );
    assert_eq!(state.groups(), ["Zone N", "Tumour"]);
    if let Some((numbers, p)) = expected {
        let chosen = comparison_now(&state.compared, &state.bench_samples(), pairs);
        assert_eq!(chosen.pairs, [["Tumour", "Zone N"]]);
        assert_eq!(
            chosen.figure.as_ref().unwrap().names["Zone N"],
            "Adjacent tissue"
        );
        bench.measured().await;
        let (control, again, p_again) = bench.compared(chosen).await;
        assert_eq!(control, "Zone N");
        // The samples stand in another order, so the last digit may differ.
        let pairs = again
            .iter()
            .chain([&p_again])
            .zip(numbers.iter().chain([&p]));
        let same = |(a, b): (&f64, &f64)| (a - b).abs() < 1e-12;
        assert!(pairs.into_iter().all(same), "{again:?} {p_again}");
    } else {
        bench.measured().await;
    }

    // One image saved again: what was worked out is out of date and says
    // why; what was said stays with the others and with it.
    let saved_again = "P02_Tumour_field02.nd2";
    fs::write(bench.images.join(saved_again), "another image").unwrap();
    bench.read_images().await;
    let now = bench.now().await;
    for step in &now.steps {
        assert_ne!(step.status, GuidedStatus::Done, "{:?}", step.id);
        if step.status == GuidedStatus::OutOfDate {
            assert_eq!(
                step.why.as_deref(),
                Some(
                    "P02_Tumour_field02.nd2 was saved again since this was worked out: confirm Your images again."
                )
            );
        }
    }
    let state = now.imaging.unwrap();
    assert_eq!(left_out(&state), ["patient 1"]);
    assert_eq!(state.groups(), ["Zone N", "Tumour"]);
    assert_eq!(field(&state), "data/P02_Tumour_field02.nd2");

    // A file that can't be read for a while, with its name, tick and reason
    // when it can again.
    for file in [
        "P02_Tumour_field02.nd2",
        "P01_Normal_field01.nd2",
        "P01_Normal_field02.nd2",
    ] {
        fs::write(bench.images.join(file), "broken").unwrap();
    }
    bench.read_images().await;
    let state = bench.images().await;
    assert_eq!((left_out(&state).len(), state.away.len()), (0, 3));
    for file in [
        "P02_Tumour_field02.nd2",
        "P01_Normal_field01.nd2",
        "P01_Normal_field02.nd2",
    ] {
        fs::write(bench.images.join(file), "there again").unwrap();
    }
    bench.read_images().await;
    let state = bench.images().await;
    assert_eq!((left_out(&state), state.away.len()), (vec!["patient 1"], 0));
    assert_eq!(field(&state), "data/P02_Tumour_field02.nd2");
}

/// An analysis an older Sandhill saved: its answers have no images beside
/// them. They are taken as they stand; a sample left out that had lost its
/// name already is told, never counted without a word.
#[tokio::test]
async fn an_older_analysis_says_which_sample_it_had_left_out() {
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (bench, _daemon) = Bench::new(&root).await;
    bench.name(&[]).await;
    bench.channels().await;
    bench
        .samples(|row| row.keep = row.sample != "P01_Normal")
        .await;
    let older = |change: &dyn Fn(&mut GuidedAnalysis)| {
        let file = Path::new(&bench.project).join(GUIDED_RECORD);
        let mut record: GuidedAnalysis = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        record.imaging.as_mut().unwrap().saved_samples.clear();
        record.steps[2].left_out.clear();
        change(&mut record);
        fs::write(file, serde_json::to_vec(&record).unwrap()).unwrap();
    };
    older(&|_| {});
    let state = bench.name(&[("P01_Normal", "patient 1")]).await;
    assert_eq!(left_out(&state), ["patient 1"]);

    // As the older one left it after that new name.
    older(&|record| {
        record.steps[2].status = GuidedStatus::OutOfDate;
        let state = record.imaging.as_mut().unwrap();
        state.samples.rows[0].keep = true;
    });
    let now = bench.now().await;
    let checks = now.imaging.unwrap().samples.checks;
    assert_eq!(
        checks[0],
        "P01_Normal was left out when this step was last saved, and no sample has that name now: untick it again if it has another."
    );
}
