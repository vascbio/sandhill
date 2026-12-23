//! What Experiment design says is made of parts, and any of them may be
//! empty: no plan that can be made leaves a gap in a sentence (Juanjose,
//! 2026-12-23: "and  for efficiency").

use proptest::prelude::*;
use proptest::sample::{select, subsequence};
use sandhill_proto::{
    BlotControl, BlotImager, BlotPlan, ChipAcross, ChipCells, ChipPlan, ChipPlanMethod,
    DesignAmount, DesignCells, DesignCollected, DesignFind, DesignGroup, DesignKept,
    DesignOrganism, DesignQuality, DesignRna, DesignStart, DesignTubes, QpcrChemistry, QpcrPlan,
    QpcrPlanEfficiency,
};

use super::*;

/// What is wrong with a sentence built from parts: a gap, a name left
/// unfilled, nothing between two marks, "1 plates" or "0 plates".
fn gap(text: &str) -> Option<&'static str> {
    let marks = [',', ';', ':', '·'];
    let has = |bad: &[&str]| bad.iter().any(|b| text.contains(b));
    if text.trim().is_empty() {
        return Some("nothing said");
    }
    if has(&["  "]) {
        return Some("two spaces");
    }
    if has(&["{", "}"]) {
        return Some("a name left unfilled");
    }
    if text.starts_with(marks) || text.ends_with(marks) || text != text.trim() {
        return Some("a mark or a space at an end");
    }
    if has(&[
        " ,", " ;", " :", " .", ",,", ", ;", ", .", ",.", ";;", "; .", ";.", ": ;", ": .", ":.",
        "()", "( ", " )", "· ·", ": ·",
    ]) {
        return Some("nothing between two marks");
    }
    let many = [
        "samples",
        "groups",
        "genes",
        "plates",
        "gels",
        "experiments",
        "lanes",
        "libraries",
        "wells",
        "blanks",
        "batches",
        "people",
        "animals",
        "controls",
        "steps",
        "sample wells",
    ];
    let one_of_many = |(at, _): (usize, &str)| {
        let alone = !text[..at].ends_with(|c: char| c.is_ascii_digit() || ".,-–".contains(c));
        let after = &text[at + 1..];
        alone
            && many.iter().any(|word| {
                after
                    .strip_prefix(' ')
                    .and_then(|rest| rest.strip_prefix(word))
                    .is_some_and(|rest| !rest.starts_with(char::is_alphabetic))
            })
    };
    if text.match_indices(['0', '1']).any(one_of_many) {
        return Some("none or one, said as many");
    }
    None
}

/// Everything said about a plan: the page's, the sheet's and the report's.
fn said(answers: &DesignAnswers) -> Vec<(String, String)> {
    let advice = advise(answers);
    let mut out = vec![("rail".to_string(), advice.rail.clone())];
    // Not decided yet, there is no summary (Q1249).
    if answers.sheet_ready() {
        out.push(("summary".into(), advice.summary.clone()));
    }
    for s in &advice.suggestions {
        out.push((format!("{}: suggest", s.rule), s.suggest.clone()));
        if !s.why.is_empty() {
            out.push((format!("{}: why", s.rule), s.why.clone()));
        }
    }
    for check in advice.layout.iter().flat_map(|l| &l.checks) {
        out.push(("check".into(), check.text.clone()));
    }
    if !answers.sheet_ready() {
        return out;
    }
    if answers.bench() {
        // The sheet of a plan that doesn't fit can't be made.
        if advice.layout.as_ref().is_some_and(|l| l.fits) {
            out.push(("methods".into(), bench::methods(answers, &advice)));
        }
        return out;
    }
    for start in [DesignStart::Planned, DesignStart::FromData] {
        out.push(("methods".into(), methods_paragraph(answers, &advice, start)));
    }
    let sheet = Sheet::new("LNCaP", answers, &advice, "2026-12-23");
    for (label, value) in sheet.lines() {
        out.push((format!("sheet: {label}"), value));
    }
    let answered = |line: &&str| line.starts_with("- **");
    for line in sheet.summary_md().lines().filter(answered) {
        out.push(("design.md".into(), line.to_string()));
    }
    out
}

/// One of a list's.
fn one<T: Copy + std::fmt::Debug + 'static>(all: &'static [T]) -> impl Strategy<Value = T> {
    select(all)
}

/// One to five groups, some of a name of spaces alone (a plan's record can
/// hold one, though the page asks for a name).
fn some_groups() -> impl Strategy<Value = Vec<DesignGroup>> {
    let group = (
        prop_oneof![9 => "[A-Z][a-z0-9]{1,5}", 1 => " {0,2}"],
        1u32..45,
    );
    proptest::collection::vec(group, 1..6).prop_map(|groups| {
        groups
            .iter()
            .map(|(name, samples)| DesignGroup::new(name, *samples))
            .collect()
    })
}

/// Bulk RNA-seq's answers.
fn rna_plan() -> impl Strategy<Value = DesignAnswers> {
    (
        (
            one(&DesignSamples::ALL),
            one(&DesignKept::ALL),
            one(&DesignTubes::ALL),
        ),
        (
            one(&DesignFind::ALL),
            one(&DesignRna::ALL),
            one(&DesignAmount::ALL),
        ),
        (0..4usize, any::<bool>(), any::<bool>()),
    )
        .prop_map(
            |((samples, kept, tubes), (find, rna, amount), (quality, paired, blood))| {
                let kept = match samples {
                    DesignSamples::WholeBlood => None,
                    DesignSamples::Cells if kept == DesignKept::Ffpe => Some(DesignKept::Fresh),
                    _ => Some(kept),
                };
                let mut answers = DesignAnswers {
                    samples: Some(samples),
                    kept,
                    collected_in: (samples == DesignSamples::WholeBlood).then_some(tubes),
                    find: Some(find),
                    rna: Some(rna),
                    amount: Some(amount),
                    paired,
                    rich_in_blood: blood && samples == DesignSamples::Tissue,
                    ..DesignAnswers::first_for(GuidedKind::BulkRnaseq)
                };
                answers.quality = Some(if answers.asks_dv200() {
                    DesignQuality::DV200[quality]
                } else {
                    DesignQuality::RIN[quality]
                });
                answers
            },
        )
}

/// Bulk ATAC-seq's.
fn atac_plan() -> impl Strategy<Value = DesignAnswers> {
    let samples = select(vec![DesignSamples::Cells, DesignSamples::Tissue]);
    let kept = select(vec![DesignKept::Fresh, DesignKept::Frozen]);
    let (cells, find) = (one(&DesignCells::ALL), one(&DesignFind::ATAC));
    (samples, kept, cells, find, any::<bool>()).prop_map(|(samples, kept, cells, find, rich)| {
        DesignAnswers {
            samples: Some(samples),
            kept: Some(kept),
            cells: Some(cells),
            find: Some(find),
            mito_rich: rich && samples == DesignSamples::Tissue,
            ..DesignAnswers::first_for(GuidedKind::BulkAtacseq)
        }
    })
}

/// ChIP-seq's, CUT&RUN's and CUT&Tag's.
fn chip_plan() -> impl Strategy<Value = DesignAnswers> {
    let samples = select(vec![DesignSamples::Cells, DesignSamples::Tissue]);
    let kept = select(vec![
        DesignKept::Fresh,
        DesignKept::Frozen,
        DesignKept::Fixed,
    ]);
    let antibody = select(vec!["AR", "CTCF", "H3K27me3", "H3K27ac", "BRD4", "XYZ"]);
    let input = any::<bool>();
    (
        (samples, kept, antibody, input),
        (
            one(&ChipPlanMethod::ALL),
            one(&ChipCells::ALL),
            one(&ChipAcross::ALL),
        ),
    )
        .prop_map(
            |((samples, kept, antibody, input), (method, cells, across))| DesignAnswers {
                samples: Some(samples),
                kept: Some(kept),
                chip: Some(ChipPlan {
                    method: Some(method),
                    antibody: antibody.into(),
                    control: input.then_some(sandhill_proto::ChipControlKind::InputDna),
                    cells: Some(cells),
                    across: Some(across),
                    ..ChipPlan::default()
                }),
                ..DesignAnswers::first_for(GuidedKind::ChipCut)
            },
        )
}

/// A Western blot's.
fn blot_plan() -> impl Strategy<Value = DesignAnswers> {
    (
        (one(&BlotImager::ALL), one(&BlotControl::ALL), 3u32..27),
        (any::<bool>(), any::<bool>(), any::<bool>()),
    )
        .prop_map(
            |((imager, control, lanes), (modified, series, own_experiments))| DesignAnswers {
                samples: Some(DesignSamples::Cells),
                blot: Some(BlotPlan {
                    protein: "PSA".into(),
                    modified,
                    imager: Some(imager),
                    control: Some(control),
                    lanes: Some(lanes),
                    series,
                    own_experiments,
                }),
                ..DesignAnswers::first_for(GuidedKind::WesternBlot)
            },
        )
}

const REFERENCES: [&str; 4] = ["GAPDH", "HPRT1", "TBP", " "];

/// RT-qPCR's, with as many genes as fill several plates.
fn qpcr_plan() -> impl Strategy<Value = DesignAnswers> {
    (
        (1usize..40, subsequence(REFERENCES.to_vec(), 0..=4)),
        (
            select(vec![96u32, 384]),
            one(&QpcrChemistry::ALL),
            one(&QpcrPlanEfficiency::ALL),
        ),
    )
        .prop_map(
            |((genes, references), (plate, chemistry, efficiency))| DesignAnswers {
                qpcr: Some(QpcrPlan {
                    genes: (1..=genes).map(|n| format!("GENE{n}")).collect(),
                    references: references.into_iter().map(String::from).collect(),
                    plate: Some(plate),
                    chemistry: Some(chemistry),
                    efficiency: Some(efficiency),
                }),
                ..DesignAnswers::first_for(GuidedKind::Rtqpcr)
            },
        )
}

fn any_plan() -> impl Strategy<Value = DesignAnswers> {
    let plan = prop_oneof![
        rna_plan(),
        atac_plan(),
        chip_plan(),
        blot_plan(),
        qpcr_plan()
    ];
    let batches = (one(&DesignCollected::ALL), proptest::option::of(2u32..5));
    (plan, some_groups(), batches).prop_map(|(plan, groups, (collected, batches))| {
        let collected = (!plan.bench()).then_some(collected);
        DesignAnswers {
            organism: Some(DesignOrganism::Human),
            groups,
            collected,
            batches: batches.filter(|_| collected == Some(DesignCollected::InBatches)),
            ..plan
        }
    })
}

proptest! {
    #[test]
    fn no_plan_leaves_a_gap_in_a_sentence(answers in any_plan()) {
        prop_assert!(answers.complete(), "{answers:?}");
        for (from, text) in said(&answers) {
            prop_assert_eq!(gap(&text), None, "{}: {:?}", from, text);
        }
    }
}

/// A plan whose samples don't fit a plate says how many plates its genes'
/// efficiency takes, though not their numbers: one, two and many, on plates
/// of 96 and of 384 (it said "and  for efficiency").
#[test]
fn the_efficiency_plates_are_said_when_the_samples_do_not_fit() {
    for (wells, samples, genes, short, long) in [
        (96, 25, 1, "1 more", "1 more plate"),
        (96, 25, 4, "1 more", "1 more plate"),
        (96, 25, 5, "2 more", "2 more plates"),
        (96, 60, 8, "2 more", "2 more plates"),
        (96, 60, 9, "3 more", "3 more plates"),
        (96, 60, 41, "11 more", "11 more plates"),
        (384, 97, 20, "1 more", "1 more plate"),
        (384, 97, 21, "2 more", "2 more plates"),
        (384, 97, 41, "3 more", "3 more plates"),
    ] {
        let mut answers = DesignAnswers {
            organism: Some(DesignOrganism::Human),
            groups: vec![
                DesignGroup::new("Veh", samples / 2),
                DesignGroup::new("R1881", samples - samples / 2),
            ],
            qpcr: Some(QpcrPlan {
                genes: (1..=genes).map(|n| format!("GENE{n}")).collect(),
                references: Vec::new(),
                plate: Some(wells),
                chemistry: Some(QpcrChemistry::Dye),
                efficiency: Some(QpcrPlanEfficiency::Measure),
            }),
            ..DesignAnswers::first_for(GuidedKind::Rtqpcr)
        };
        let advice = advise(&answers);
        assert!(!advice.layout.as_ref().unwrap().fits);
        let end =
            format!(" · a gene’s samples over more than one plate, and {short} for efficiency");
        assert!(advice.summary.ends_with(&end), "{}", advice.summary);
        let suggested = |advice: &DesignAdvice| {
            let measure = advice
                .suggestions
                .iter()
                .find(|s| s.setting == "efficiency");
            measure.unwrap().suggest.clone()
        };
        assert_eq!(
            suggested(&advice),
            format!(
                "{long}: a pooled cDNA in 5 tenfold steps, 3 wells a step, for each primer pair"
            )
        );
        // As many as are drawn once the samples fit.
        answers.groups.truncate(1);
        answers.groups[0].samples = 6;
        let layout = advise(&answers).layout.unwrap();
        assert!(layout.fits);
        let drawn = layout.plates.iter().filter(|p| p.efficiency).count();
        assert_eq!(long.split(' ').next(), Some(drawn.to_string().as_str()));
    }
}

/// The property's counterexample: a blot of three groups on gels of 3 lanes,
/// not each from its own experiment, said "The 0 groups don't fit".
#[test]
fn groups_split_over_gels_are_counted_without_their_own_experiments() {
    let answers = DesignAnswers {
        samples: Some(DesignSamples::Cells),
        organism: Some(DesignOrganism::Human),
        groups: ["A0", "Aa", "A0"]
            .map(|name| DesignGroup::new(name, 1))
            .to_vec(),
        blot: Some(BlotPlan {
            protein: "PSA".into(),
            modified: false,
            imager: Some(BlotImager::Film),
            control: Some(BlotControl::TotalProtein),
            lanes: Some(3),
            series: false,
            own_experiments: false,
        }),
        ..DesignAnswers::first_for(GuidedKind::WesternBlot)
    };
    let layout = advise(&answers).layout.unwrap();
    assert_eq!(
        layout.checks[0].text,
        "The 3 groups don’t fit one gel of 3 lanes: they are split over gels 1 and 2, and can’t all be compared within a gel. Choose more lanes, or fewer groups."
    );
}

/// A group with no name is called as the page first calls it, and one group
/// or batch is said as one.
#[test]
fn an_unnamed_group_and_a_single_one_are_said() {
    let mut answers = DesignAnswers {
        samples: Some(DesignSamples::Cells),
        kept: Some(DesignKept::Fresh),
        organism: Some(DesignOrganism::Human),
        cells: Some(DesignCells::ALL[0]),
        find: Some(DesignFind::OpenRegions),
        collected: Some(DesignCollected::InBatches),
        batches: Some(2),
        groups: vec![DesignGroup::new("Vehicle", 3), DesignGroup::new(" ", 2)],
        ..DesignAnswers::first_for(GuidedKind::BulkAtacseq)
    };
    let samples = |answers: &DesignAnswers| {
        let advice = advise(answers);
        let paragraph = methods_paragraph(answers, &advice, DesignStart::Planned);
        let sheet = Sheet::new("LNCaP", answers, &advice, "2026-12-23");
        (paragraph, sheet.lines()[0].1.clone())
    };
    let (paragraph, line) = samples(&answers);
    assert!(
        paragraph.contains(
            "fresh cells, 5 samples in 2 groups (Vehicle 3, Group 2 2), collected in 2 batches;"
        ),
        "{paragraph}"
    );
    assert_eq!(
        line,
        "5 (Vehicle 3, Group 2 2); collected in 2 batches, as in the table below"
    );
    answers.groups = vec![DesignGroup::new("Vehicle", 1)];
    let (paragraph, line) = samples(&answers);
    assert!(
        paragraph.contains("1 sample in 1 group (Vehicle 1), collected in 1 batch;"),
        "{paragraph}"
    );
    assert_eq!(
        line,
        "1 (Vehicle 1); collected in 1 batch, as in the table below"
    );
}
