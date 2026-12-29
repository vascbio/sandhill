//! Names corrected on the plates after Your samples and Targets were
//! answered: a tick, a group, a gene's use and the control stay with their
//! own wells (Juanjose, 2026-12-26).

use std::fs;
use std::path::PathBuf;

use sandhill_proto::*;

use super::record::{read_analysis, save_plates, save_samples, save_targets};
use crate::quick::{guided, step_kept};

/// An analysis of two plates, KLK3 and GAPDH, each with the same samples in
/// the same wells: A1 and B1 the first, A2 and B2 the second.
pub(super) struct Bench {
    dir: tempfile::TempDir,
    pub(super) project: PathBuf,
    pub(super) edits: QpcrEdits,
}

impl Bench {
    pub(super) fn new(samples: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("exports");
        fs::create_dir(&folder).unwrap();
        for (gene, base) in [("GAPDH", 18.0), ("KLK3", 25.0)] {
            let mut csv =
                String::from(",Well,Fluor,Target,Content,Sample,Biological Set Name,Cq\n");
            for (i, sample) in samples.iter().enumerate() {
                for (j, row) in ["A", "B"].iter().enumerate() {
                    let cq = base + 0.3 * i as f64 + 0.05 * j as f64;
                    csv += &format!(",{row}{:02},SYBR,{gene},Unkn,{sample},,{cq:.2}\n", i + 1);
                }
            }
            let name = format!("{gene} -  Quantification Cq Results.csv");
            fs::write(folder.join(name), csv).unwrap();
        }
        let parent = dir.path().to_str().unwrap();
        let project = super::record::create(parent, "bench", &folder).unwrap();
        let mut bench = Self {
            dir,
            project,
            edits: QpcrEdits::default(),
        };
        bench.plates(true);
        bench.targets(|_| {});
        bench.samples(|_| {});
        bench
    }

    pub(super) fn analysis(&self) -> GuidedAnalysis {
        read_analysis(&self.project).unwrap()
    }

    pub(super) fn qpcr(&self) -> GuidedQpcr {
        *self.analysis().qpcr.unwrap()
    }

    /// A plate's export, as the machine's software writes it.
    pub(super) fn export(&self, gene: &str) -> PathBuf {
        let name = format!("exports/{gene} -  Quantification Cq Results.csv");
        self.dir.path().join(name)
    }

    /// What the steps are, from Your plates on.
    pub(super) fn step(&self, id: GuidedStepId) -> GuidedStep {
        let steps = self.analysis().steps;
        steps.into_iter().find(|s| s.id == id).unwrap()
    }

    pub(super) fn plates(&mut self, confirm: bool) {
        let revision = self.qpcr().revision;
        save_plates(&self.project, revision, self.edits.clone(), confirm).unwrap();
    }

    /// The wells of these columns named on every plate, or on one.
    pub(super) fn name(&mut self, plate: Option<usize>, column: usize, sample: &str) {
        for (i, id) in self.ids().into_iter().enumerate() {
            if plate.is_none_or(|p| p == i) {
                self.edits.wells.push(QpcrWellEdit {
                    plate: id,
                    wells: ["A", "B"].map(|r| format!("{r}{column}")).into(),
                    sample: Some(sample.into()),
                    target: None,
                    role: None,
                    quantity: None,
                    another_target: false,
                });
            }
        }
        self.plates(false);
    }

    /// Another name for a plate's gene.
    fn gene(&mut self, plate: usize, columns: usize, gene: &str) {
        let plate = self.ids()[plate].clone();
        let wells = (1..=columns).flat_map(|c| ["A", "B"].map(|r| format!("{r}{c}")));
        self.edits.wells.push(QpcrWellEdit {
            plate,
            wells: wells.collect(),
            sample: None,
            target: Some(gene.into()),
            role: None,
            quantity: None,
            another_target: false,
        });
        self.plates(false);
    }

    fn ids(&self) -> Vec<String> {
        self.qpcr().plates.iter().map(|p| p.id.clone()).collect()
    }

    fn targets(&mut self, answer: impl Fn(&mut QpcrTargetChoice)) {
        let qpcr = self.qpcr();
        let choices = qpcr.targets.iter().map(|t| {
            let mut choice = QpcrTargetChoice {
                target: t.target.clone(),
                kind: t.kind,
                efficiency: t.efficiency.clone(),
            };
            answer(&mut choice);
            choice
        });
        save_targets(&self.project, qpcr.revision, choices.collect()).unwrap();
    }

    fn samples(&mut self, answer: impl Fn(&mut ImageSample)) {
        let qpcr = self.qpcr();
        let mut samples = qpcr.samples;
        samples.unit = Some(ImageSampleUnit::IndependentExperiment);
        samples.rows.iter_mut().for_each(answer);
        save_samples(&self.project, qpcr.revision, samples).unwrap();
    }

    /// Every sample with its group, those left out in brackets.
    fn rows(&self) -> Vec<String> {
        let rows = self.qpcr().samples.rows.into_iter().map(|r| {
            let said = format!("{} {}", r.sample, r.factors["group"]);
            if r.keep { said } else { format!("({said})") }
        });
        rows.collect()
    }
}

fn leave_out(name: &'static str) -> impl Fn(&mut ImageSample) {
    move |row| row.keep &= row.sample != name
}

#[test]
fn a_sample_left_out_stays_out_when_its_name_is_corrected() {
    let mut bench = Bench::new(&["Veh_1", "Veh_2", "R1881_1", "R1881_2"]);
    bench.samples(leave_out("Veh_2"));
    // One plate, then the other, as a person corrects them.
    bench.name(Some(0), 2, "Veh_3");
    assert_eq!(
        bench.rows(),
        [
            "Veh_1 Veh",
            "(Veh_3 Veh)",
            "R1881_1 R1881",
            "R1881_2 R1881",
            "(Veh_2 Veh)"
        ]
    );
    bench.name(Some(1), 2, "Veh_3");
    let named = ["Veh_1 Veh", "(Veh_3 Veh)", "R1881_1 R1881", "R1881_2 R1881"];
    assert_eq!(bench.rows(), named);
    // The page says so, and Your samples waits to be saved again.
    let said = bench.qpcr().samples.checks.join("\n");
    assert!(said.contains("Veh_3"), "{said}");
    let step = |id| {
        bench
            .analysis()
            .steps
            .into_iter()
            .find(|s| s.id == id)
            .unwrap()
    };
    assert_eq!(step(GuidedStepId::Samples).status, GuidedStatus::OutOfDate);
    // Saved again, there is nothing more to say.
    bench.plates(true);
    bench.targets(|_| {});
    bench.samples(|_| {});
    assert_eq!(bench.rows(), named);
    assert!(!bench.qpcr().samples.checks.join("\n").contains("Veh_2"));
}

#[test]
fn a_name_emptied_or_doubled_on_the_way_loses_nothing() {
    let mut bench = Bench::new(&["Veh_1", "Veh_2", "R1881_1", "R1881_2"]);
    bench.samples(leave_out("Veh_2"));
    let before = bench.rows();
    bench.name(None, 2, "");
    assert_eq!(bench.rows().len(), 3);
    bench.name(None, 2, "Veh_2");
    assert_eq!(bench.rows(), before);
    // Named like another for a moment, then its own name again.
    bench.name(None, 2, "R1881_2");
    let said = bench.qpcr().samples.checks.join("\n");
    assert!(said.contains("R1881_2") && said.contains("Veh_2"), "{said}");
    bench.name(None, 2, "Veh_2");
    assert_eq!(bench.rows(), before);
    // A plate set aside and brought back, with Your samples saved between.
    for id in bench.ids() {
        bench.edits.set_aside = vec![id];
        bench.plates(true);
        bench.edits.set_aside.clear();
        bench.plates(true);
        assert_eq!(bench.rows(), before);
    }
}

#[test]
fn a_group_typed_stays_and_one_read_from_the_name_follows_it() {
    let mut bench = Bench::new(&["Veh_1", "Veh_2", "R1881_1", "s7"]);
    bench.samples(|row| {
        if row.sample == "s7" {
            row.factors.insert("group".into(), "R1881".into());
        }
    });
    bench.name(None, 4, "s8");
    bench.name(None, 2, "R1881_4");
    assert_eq!(
        bench.rows(),
        ["Veh_1 Veh", "R1881_4 R1881", "R1881_1 R1881", "s8 R1881"]
    );
    // A new name that tells no group leaves the one that is known.
    bench.name(None, 3, "R1881_1b");
    assert_eq!(bench.rows()[2], "R1881_1b R1881");
}

#[test]
fn a_colour_picked_for_a_group_follows_its_new_name() {
    let mut bench = Bench::new(&["Veh_1", "Veh_2", "R1881_1", "R1881_2"]);
    let mut analysis = bench.analysis();
    let mut colours = QuickColours::sandhill();
    colours.scheme = QuickColourScheme::Own;
    // DHT's is left from a group of that name before.
    colours.groups = [("Veh", "#111111"), ("DHT", "#333333"), ("R1881", "#222222")]
        .map(|(group, colour)| (group.into(), colour.into()))
        .into();
    analysis.figure_colours = Some(colours);
    let save = |bench: &Bench, analysis: &GuidedAnalysis| {
        let _guard = guided::record_lock(&bench.project).unwrap();
        guided::save_record(&bench.project, analysis).unwrap();
    };
    save(&bench, &analysis);
    let regroup = |to: &'static str, only: &'static str| {
        move |row: &mut ImageSample| {
            if row.sample.starts_with(only) {
                row.factors.insert("group".into(), to.into());
            }
        }
    };
    // One sample first: the group is still there.
    bench.samples(regroup("DHT", "R1881_1"));
    let picked = |bench: &Bench| {
        let groups = bench.analysis().figure_colours.unwrap().groups;
        let picked = groups.into_iter().map(|(g, c)| format!("{g} {c}"));
        picked.collect::<Vec<_>>()
    };
    assert_eq!(
        picked(&bench),
        ["Veh #111111", "DHT #333333", "R1881 #222222"]
    );
    bench.samples(regroup("Androgen", "R1881"));
    assert_eq!(
        picked(&bench),
        ["Veh #111111", "DHT #333333", "Androgen #222222"]
    );
    bench.samples(regroup("Vehicle", "Veh_1"));
    bench.samples(regroup("DHT", "R1881"));
    bench.samples(regroup("Vehicle", "Veh"));
    assert_eq!(picked(&bench), ["Vehicle #111111", "DHT #222222"]);
    // Another picked since is the group's that has the name now.
    let mut analysis = bench.analysis();
    analysis.figure_colours.as_mut().unwrap().groups[1].1 = "#444444".into();
    save(&bench, &analysis);
    bench.samples(regroup("Synthetic androgen", "R1881"));
    assert_eq!(
        picked(&bench),
        ["Vehicle #111111", "Synthetic androgen #444444"]
    );
}

#[test]
fn a_gene_not_used_stays_so_under_another_name() {
    let mut bench = Bench::new(&["Veh_1", "Veh_2", "R1881_1", "R1881_2"]);
    let klk3 = bench
        .qpcr()
        .plates
        .iter()
        .position(|p| p.wells[0].target == "KLK3");
    bench.gene(klk3.unwrap(), 1, "KLK2");
    bench.plates(true);
    bench.targets(|t| {
        if t.target == "KLK2" {
            t.kind = QpcrTargetKind::NotUsed;
        }
    });
    bench.gene(klk3.unwrap(), 1, "KLK2 old primers");
    let kinds = bench.qpcr().targets.into_iter().map(|t| (t.target, t.kind));
    let kinds: std::collections::BTreeMap<_, _> = kinds.collect();
    assert_eq!(kinds["KLK2 old primers"], QpcrTargetKind::NotUsed);
    assert_eq!(kinds["KLK3"], QpcrTargetKind::Interest);
    assert_eq!(kinds["GAPDH"], QpcrTargetKind::Reference);
}

/// Reference genes' Continue compares the groups at once, so the result is
/// where a person reads that its control is another than the last one's.
#[test]
fn a_comparison_says_when_its_control_is_not_the_one_before() {
    let mut bench = Bench::new(&["Veh_1", "Veh_2", "R1881_1", "R1881_2", "Enza_1", "Enza_2"]);
    let mut analysis = bench.analysis();
    let explanation = super::report::explanation(GuidedStepId::CompareGroups).unwrap();
    assert!(explanation.contains("the chosen groups compared on the log2 scale"));
    assert!(explanation.contains("geometric mean of 1"));
    // R compares the groups as they are, against this one.
    let mut run = |bench: &Bench, control: &str| {
        analysis.qpcr = bench.analysis().qpcr.map(|now| {
            let compared = analysis.qpcr.take().unwrap().compared;
            Box::new(GuidedQpcr { compared, ..*now })
        });
        let samples = analysis.qpcr.as_ref().unwrap().samples.rows.iter();
        let kept = samples.filter(|row| row.keep);
        let settings = QpcrCompareSettings {
            output: "qpcr_fold_changes".into(),
            file: QPCR_FOLD_CHANGES.into(),
            blots: false,
            comparison: ImageComparison {
                reference: Some(control.into()),
                ..ImageComparison::default()
            },
            group_levels: kept.map(|row| row.factors["group"].clone()).collect(),
        };
        let load = QuickRequest::Load {
            file: QPCR_SAMPLES.into(),
            sheet: None,
            name: "qpcr_samples".into(),
        };
        let compare = QuickRequest::QpcrCompare {
            table: "qpcr_samples".into(),
            settings: Box::new(settings),
        };
        let results = vec![QuickResult::default(), QuickResult::default()];
        let id = GuidedStepId::CompareGroups;
        assert!(step_kept::keep(
            &mut analysis,
            id,
            vec![load, compare],
            results
        ));
        let step = analysis.steps.iter().find(|s| s.id == id).unwrap();
        let said = step
            .checks
            .iter()
            .filter(|c| c.text.contains("control group"));
        said.map(|c| c.text.clone()).collect::<Vec<_>>()
    };
    assert!(run(&bench, "Enza").is_empty());
    // Its samples under another name: the same control.
    bench.name(None, 5, "MDV3100_1");
    bench.name(None, 6, "MDV3100_2");
    assert!(run(&bench, "MDV3100").is_empty());
    bench.plates(true);
    bench.targets(|_| {});
    bench.samples(|row| row.keep &= !row.sample.starts_with("MDV3100"));
    assert_eq!(
        run(&bench, "Veh"),
        [
            "MDV3100, the control group before, is not a group any more: the groups are compared with Veh."
        ]
    );
    assert!(run(&bench, "Veh").is_empty(), "said once");
}

#[test]
fn the_methods_name_the_samples_left_out_and_the_reasons_given() {
    let mut bench = Bench::new(&["Veh_1", "Veh_2", "R1881_1", "R1881_2"]);
    let methods = |bench: &Bench| super::report::methods(&bench.analysis()).unwrap();
    assert!(!methods(&bench).contains("left out of the comparison"));
    bench.samples(leave_out("Veh_2"));
    let qpcr = bench.qpcr();
    let wells = qpcr.plates.iter().flat_map(|plate| {
        let of = plate.wells.iter().filter(|w| w.sample == "R1881_1");
        of.map(|w| (plate.id.clone(), w.well.clone()))
    });
    let reasons = ["Bubble in the well.", "No RNA left"];
    let left = wells.enumerate().map(|(n, (plate, well))| QpcrLeftOut {
        plate,
        well,
        reason: reasons[n % 2].into(),
    });
    let mut analysis = bench.analysis();
    analysis.qpcr.as_mut().unwrap().left_out = left.collect();
    let said = super::report::methods(&analysis).unwrap();
    for want in [
        " 4 wells were left out; each reason is listed with the wells left out. Veh_2 (Veh) was left out of the comparison.",
        " Every well of R1881_1 (R1881) was left out (Bubble in the well; No RNA left), so it was not compared.",
    ] {
        assert!(said.contains(want), "{want}\n{said}");
    }
    // One well fewer: the sample still counts.
    analysis.qpcr.as_mut().unwrap().left_out.pop();
    let said = super::report::methods(&analysis).unwrap();
    assert!(!said.contains("Every well of"), "{said}");
    // The step's own list doesn't say twice where they were left out.
    let report = guided::report_text(&analysis, "2026-12-26");
    assert!(
        report.contains("Left out in Your samples:\n\n- Veh_2\n"),
        "{report}"
    );
}

#[test]
fn an_old_bad_curve_stays_visible_until_recomputed_and_cannot_be_resubmitted() {
    let mut bench = Bench::new(&["Veh_1", "Veh_2", "R1881_1", "R1881_2"]);
    let mut a = bench.analysis();
    a.steps
        .iter_mut()
        .find(|s| s.id == GuidedStepId::CompareGroups)
        .unwrap()
        .status = GuidedStatus::Done;
    let q = a.qpcr.as_mut().unwrap();
    let t = q.targets.iter_mut().find(|t| t.target == "KLK3").unwrap();
    t.standards = super::standards::fit(&[(1., 23.), (10., 23.), (100., 23.)]);
    t.efficiency = QpcrEfficiency::Standards;
    fs::write(
        bench.project.join(".sandhill/analysis.json"),
        serde_json::to_vec(&a).unwrap(),
    )
    .unwrap();
    let old = bench.qpcr();
    assert!(old.efficiency_block().unwrap().contains("KLK3 (1000000.0%"));
    let choices = old
        .targets
        .iter()
        .map(|t| QpcrTargetChoice {
            target: t.target.clone(),
            kind: t.kind,
            efficiency: t.efficiency.clone(),
        })
        .collect();
    assert!(
        save_targets(&bench.project, old.revision, choices)
            .unwrap_err()
            .to_string()
            .contains("90–110%")
    );
    bench.targets(|t| t.efficiency = QpcrEfficiency::Assumed);
    let q = bench.qpcr();
    assert!(q.efficiency_block().is_none());
    assert_eq!(q.efficiency_review, old.efficiency_block());
    assert!(super::efficiency_words(&q).contains("slope must be negative"));
    assert!(q.efficiency_caption().unwrap().contains("100% assumed"));
}
