//! Experiment design for ChIP-seq, CUT&RUN and CUT&Tag (phase 5 of
//! `docs/design/chip-cut-plan.md`): the drawn plans get the drawn
//! suggestions, every combination of human answers one sourced suggestion
//! per setting, Not decided yet the three side by side, and the samples
//! list reads back in Your reads as planned.

use sandhill_proto::{
    ChipAcross, ChipCells, ChipCompareMark, ChipControlKind, ChipMethod, ChipPlan, ChipPlanMethod,
    ChipTarget, DesignCollected, DesignGroup, DesignKept, DesignOrganism, DesignSamples,
    GuidedKind,
};

use super::*;

fn chip(
    method: ChipPlanMethod,
    antibody: &str,
    cells: ChipCells,
    across: ChipAcross,
    groups: &[(&str, u32)],
) -> DesignAnswers {
    DesignAnswers {
        kind: GuidedKind::ChipCut,
        samples: Some(DesignSamples::Cells),
        kept: Some(DesignKept::Fresh),
        organism: Some(DesignOrganism::Human),
        groups: groups
            .iter()
            .map(|(name, n)| DesignGroup::new(name, *n))
            .collect(),
        collected: Some(DesignCollected::AtOnce),
        chip: Some(ChipPlan {
            method: Some(method),
            antibody: antibody.into(),
            cells: Some(cells),
            across: Some(across),
            ..ChipPlan::default()
        }),
        ..DesignAnswers::default()
    }
}

/// The drawing `design-cutrun`: AR CUT&RUN in fresh human LNCaP cells,
/// Vehicle and R1881, 3 of each, a change across the genome possible.
fn lncap_ar() -> DesignAnswers {
    chip(
        ChipPlanMethod::CutRun,
        "AR",
        ChipCells::From100000,
        ChipAcross::Yes,
        &[("Vehicle", 3), ("R1881", 3)],
    )
}

/// The drawing `design-chip-broad`: H3K27me3 ChIP-seq in frozen human
/// prostate tissue, normal and tumour, in two batches.
fn prostate_k27() -> DesignAnswers {
    DesignAnswers {
        samples: Some(DesignSamples::Tissue),
        kept: Some(DesignKept::Frozen),
        collected: Some(DesignCollected::InBatches),
        batches: Some(2),
        ..chip(
            ChipPlanMethod::ChipSeq,
            "H3K27me3",
            ChipCells::FromMillion,
            ChipAcross::No,
            &[("Normal", 3), ("Tumour", 3)],
        )
    }
}

/// The drawing `design-undecided`: AR in biopsies of 5,000 to 100,000
/// cells, before and on the drug.
fn biopsy_ar() -> DesignAnswers {
    chip(
        ChipPlanMethod::NotDecided,
        "AR",
        ChipCells::From5000,
        ChipAcross::No,
        &[("Before", 3), ("On drug", 3)],
    )
}

fn rules_of(answers: &DesignAnswers) -> Vec<String> {
    advise(answers)
        .suggestions
        .into_iter()
        .map(|s| s.rule)
        .collect()
}

fn suggested(advice: &DesignAdvice, setting: &str) -> String {
    advice
        .suggestions
        .iter()
        .find(|s| s.setting == setting)
        .map(|s| s.suggest.clone())
        .unwrap_or_default()
}

#[test]
fn the_drawn_cut_and_run_plan_gets_the_drawn_suggestions() {
    let answers = lncap_ar();
    check(&answers).unwrap();
    let advice = advise(&answers);
    assert!(advice.complete && answers.sheet_ready());
    assert_eq!(
        advice.summary,
        "CUT&RUN · 500,000 cells a tube · an IgG for each group · E. coli DNA, about 1% of the reads · 3 to 8 million reads a library · paired-end · 3 per group"
    );
    assert_eq!(advice.rail, "CUT&RUN · IgG · E. coli · 3 per group");
    assert_eq!(advice.rules_checked, "2026-12-11");
    assert_eq!(
        rules_of(&answers),
        [
            "chip-cells-cutrun-live",
            "chip-control-igg",
            "chip-spike-cutrun",
            "chip-reads-cutrun",
            "chip-layout-cut",
            "chip-replicates-planned",
            "chip-batches-together",
            "chip-antibody-cut",
            "chip-prep-cutrun-spike",
        ]
    );
    assert_eq!(
        suggested(&advice, "reads"),
        "3 to 8 million reads a library, as EpiCypher counts them, the IgG too: ask for 8 million read pairs"
    );
    assert_eq!(
        suggested(&advice, "batches"),
        "Process all 8 together, every library in each sequencing lane"
    );
    assert_eq!(
        suggested(&advice, "antibody"),
        "One shown to work in CUT&RUN: note its maker, catalogue number and lot"
    );
    let spike = advice
        .suggestions
        .iter()
        .find(|s| s.setting == "spike-in")
        .unwrap();
    assert!(spike.why.starts_with("Then a change in AR’s binding"));
    let sources: Vec<&str> = spike.sources.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(sources, ["C10", "C15"]);
    assert!(advice.compare.is_none() && advice.work_it_out.is_empty());
    // Input DNA instead (Q1250): MACS2's line, Sandhill's own rule.
    let mut input = answers.clone();
    input.chip.as_mut().unwrap().control = Some(ChipControlKind::InputDna);
    let advice = advise(&input);
    assert!(suggested(&advice, "control").starts_with("An Input DNA for each group: MACS2"));
    assert!(suggested(&advice, "reads").contains("the Input DNA too"));
    assert_eq!(advice.rail, "CUT&RUN · Input DNA · E. coli · 3 per group");
}

#[test]
fn the_drawn_chip_seq_plan_of_a_wide_mark_gets_its_inputs_by_batch() {
    let answers = prostate_k27();
    check(&answers).unwrap();
    let advice = advise(&answers);
    assert_eq!(
        advice.summary,
        "ChIP-seq · an Input DNA for each group in each batch · 45 million usable fragments: about 60 million reads · single-end 50 or longer · 3 per group, in 2 batches"
    );
    assert_eq!(
        advice.rail,
        "ChIP-seq · Input DNA · 60M reads · 3 per group"
    );
    assert_eq!(
        suggested(&advice, "replicates"),
        "3 per group, as planned; a wide mark’s peaks are kept where 2 replicates of a group agree"
    );
    assert_eq!(
        suggested(&advice, "batches"),
        "Normal and Tumour in each batch, each with its Input, written in the sample sheet"
    );
    assert!(rules_of(&answers).contains(&"chip-note-motifs".to_owned()));
    let reads = advice
        .suggestions
        .iter()
        .find(|s| s.setting == "reads")
        .unwrap();
    assert_eq!(reads.min_reads, Some(45_000_000));
    assert!(reads.rule_of_thumb);
    // A factor gets ENCODE's 20 million and Motifs.
    let mut ctcf = answers.clone();
    ctcf.chip.as_mut().unwrap().antibody = "CTCF".into();
    let advice = advise(&ctcf);
    assert!(suggested(&advice, "reads").starts_with("At least 20 million usable fragments"));
    assert!(!rules_of(&ctcf).contains(&"chip-note-motifs".to_owned()));
}

#[test]
fn not_decided_yet_shows_the_three_side_by_side_and_the_sheet_waits() {
    let answers = biopsy_ar();
    check(&answers).unwrap();
    assert!(answers.complete() && !answers.sheet_ready());
    let advice = advise(&answers);
    assert_eq!(advice.summary, "");
    assert_eq!(advice.rail, "Method not decided: CUT&RUN suggested");
    assert_eq!(rules_of(&answers), ["chip-method-few-factor"]);
    let compare = advice.compare.expect("the three side by side");
    assert_eq!(compare.best, [ChipMethod::CutRun]);
    assert_eq!(
        compare.heading,
        "CUT&RUN fits these answers best: 5,000 to 100,000 cells, and a transcription factor."
    );
    let labels: Vec<&str> = compare.rows.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Cells",
            "This antibody",
            "Control",
            "Reads a library",
            "Read layout",
            "Pipeline"
        ]
    );
    let marks: Vec<Option<ChipCompareMark>> =
        compare.rows[0].cells.iter().map(|c| c.mark).collect();
    assert_eq!(
        marks,
        [
            Some(ChipCompareMark::Warn),
            Some(ChipCompareMark::Ok),
            Some(ChipCompareMark::Ok)
        ]
    );
    assert_eq!(compare.rows[1].cells[2].mark, Some(ChipCompareMark::Warn));
    // Fixed samples point to ChIP-seq, and a row says why.
    let mut fixed = answers.clone();
    fixed.kept = Some(DesignKept::Fixed);
    let advice = advise(&fixed);
    let compare = advice.compare.unwrap();
    assert_eq!(compare.best, [ChipMethod::ChipSeq]);
    assert!(compare.rows.iter().any(|r| r.label == "Fixed samples"));
    // A histone mark in a million cells: any of the three.
    let mut mark = answers.clone();
    mark.chip.as_mut().unwrap().antibody = "H3K4me3".into();
    mark.chip.as_mut().unwrap().cells = Some(ChipCells::FromMillion);
    let compare = advise(&mark).compare.unwrap();
    assert_eq!(compare.best, ChipMethod::ALL);
    assert!(compare.heading.starts_with("Any of the three"));
}

/// Every human combination of the answers: one suggestion per setting,
/// each sourced (or Sandhill's own), none hidden that must show.
#[test]
fn every_chip_combination_gets_one_suggestion_per_setting() {
    let mut n = 0;
    for method in ChipPlanMethod::ALL {
        for antibody in ["AR", "H3K4me3", "H3K27me3", "AR and FOXA1"] {
            for control in [None, Some(ChipControlKind::InputDna)] {
                for samples in [DesignSamples::Cells, DesignSamples::Tissue] {
                    for kept in DesignKept::CHIP {
                        for cells in ChipCells::ALL {
                            for across in ChipAcross::ALL {
                                for (collected, batches, size) in [
                                    (DesignCollected::AtOnce, None, 1),
                                    (DesignCollected::InBatches, None, 2),
                                    (DesignCollected::InBatches, Some(2), 3),
                                ] {
                                    let mut answers = chip(
                                        method,
                                        antibody,
                                        cells,
                                        across,
                                        &[("A", size), ("B", size)],
                                    );
                                    answers.samples = Some(samples);
                                    answers.kept = Some(kept);
                                    answers.collected = Some(collected);
                                    answers.batches = batches;
                                    answers.chip.as_mut().unwrap().control = control;
                                    check(&answers).unwrap();
                                    let advice = advise(&answers);
                                    assert_eq!(
                                        advice.compare.is_some(),
                                        method == ChipPlanMethod::NotDecided,
                                        "{answers:?}"
                                    );
                                    if method != ChipPlanMethod::NotDecided {
                                        assert!(advice.summary.starts_with(method.label()));
                                        for setting in ["cells", "control", "reads", "layout"] {
                                            assert!(
                                                advice
                                                    .suggestions
                                                    .iter()
                                                    .any(|s| s.setting == setting),
                                                "{setting} for {answers:?}"
                                            );
                                        }
                                    }
                                    n += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(n, 4 * 4 * 2 * 2 * 3 * 5 * 2 * 3);
}

#[test]
fn a_chip_plan_keeps_only_its_own_answers() {
    let mut answers = DesignAnswers {
        paired: true,
        cells: Some(sandhill_proto::DesignCells::From50000),
        find: Some(sandhill_proto::DesignFind::Changed),
        kept: Some(DesignKept::Ffpe),
        ..lncap_ar()
    };
    answers = answers.for_kind(GuidedKind::ChipCut);
    assert!(!answers.paired && answers.cells.is_none() && answers.find.is_none());
    assert_eq!(answers.kept, None);
    assert_eq!(answers.chip.as_ref().unwrap().antibody, "AR");
    // Fixed is ChIP's own: an RNA-seq plan drops it, and the ChIP answers.
    let rna = lncap_ar().for_kind(GuidedKind::BulkRnaseq);
    assert!(rna.chip.is_none());
    let mut fixed = lncap_ar();
    fixed.kept = Some(DesignKept::Fixed);
    assert_eq!(fixed.for_kind(GuidedKind::BulkRnaseq).kept, None);
    // A new plan's groups aren't called Control: Your reads would take
    // its libraries for controls.
    let first = DesignAnswers::first_for(GuidedKind::ChipCut);
    assert!(first.groups.iter().all(|g| !g.name.contains("Control")));
    assert!(!first.complete());
}

#[test]
fn the_sheet_lists_every_library_and_the_methods_say_the_plan() {
    let answers = lncap_ar();
    let advice = advise(&answers);
    let sheet = Sheet::new("LNCaP AR CUT&RUN", &answers, &advice, "2026-12-11");
    let text = sheet.text();
    assert!(text.contains("Libraries: 8 CUT&RUN libraries from fresh cells, 500,000 cells a tube: 6 with an antibody to AR (transcription factor): Vehicle 3, R1881 3; 2 IgG controls, one for each group\n"), "{text}");
    assert!(text.contains("Organism: Human (Homo sapiens)\n"));
    assert!(text.contains("Spike-in: E. coli DNA in every tube, about 1% of the reads"));
    assert!(text.contains("Reads: Paired-end; 2×25 is enough, 2×50 is common\n"));
    assert!(
        text.contains(
            "Sample       Group    Replicate  Antibody  Control      Batch  DNA (ng/µl)\n"
        ),
        "{text}"
    );
    assert!(
        text.contains("R1881_IgG    –        –          IgG       –            1\n"),
        "{text}"
    );
    let csv = sheet.samples_csv();
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[0], "sample,group,replicate,antibody,control,batch");
    assert_eq!(lines[1], "Vehicle_1,Vehicle,1,AR,Vehicle_IgG,1");
    assert_eq!(lines[8], "R1881_IgG,,,IgG,,1");
    assert_eq!(lines.len(), 9);
    let md = sheet.summary_md();
    assert!(md.contains("- **Method:** CUT&RUN\n"));
    assert!(
        md.contains("- **Antibody against:** AR (transcription factor, guessed from its name)\n")
    );
    assert!(md.contains("## The libraries\n"));
    assert!(md.contains("[EpiCypher’s spike-in guide](https://support.epicypher.com/docs/optimizing-e-coli-spike-in-dna)"));
    assert_eq!(
        methods_paragraph(&answers, &advice, sandhill_proto::DesignStart::Planned),
        "The experiment was planned in Sandhill before sequencing, with suggestions checked against published sources on 11 December 2026: CUT&RUN of AR in fresh cells, 500,000 cells a tube, Vehicle and R1881, 3 of each, an IgG for each group and E. coli DNA, about 1% of the reads; paired-end, 3 to 8 million reads a library."
    );
    // ChIP-seq in batches: each Input by its batch, both in the list.
    let answers = prostate_k27();
    let csv = chip::samples_csv(&answers);
    assert!(
        csv.contains("\nNormal_1,Normal,1,H3K27me3,Normal_Input_b1,1\n"),
        "{csv}"
    );
    assert!(csv.contains("\nTumour_Input_b2,,,Input,,2\n"), "{csv}");
}

/// The key check: the plan's samples list, read back by Your reads' own
/// sheet kind, gives each library its planned group, replicate, antibody
/// and control, and each control its kind (IgG, and Input DNA by batch).
#[test]
fn the_samples_list_reads_back_in_your_reads_as_planned() {
    let dir = tempfile::tempdir().unwrap();
    for (answers, method) in [
        (lncap_ar(), ChipMethod::CutRun),
        (prostate_k27(), ChipMethod::ChipSeq),
    ] {
        let path = dir.path().join("samples.csv");
        std::fs::write(&path, chip::samples_csv(&answers)).unwrap();
        let libraries = sandhill_proto::design_chip_libraries(&answers);
        let samples: Vec<sandhill_proto::ReadsSample> = libraries
            .iter()
            .map(|l| sandhill_proto::ReadsSample {
                name: l.name.clone(),
                included: true,
                lanes: vec![sandhill_proto::ReadsLane {
                    lane: "L001".into(),
                    run: None,
                    read1: sandhill_proto::ReadsFile {
                        path: format!("/nowhere/{}_R1.fastq.gz", l.name),
                        bytes: 1,
                    },
                    read2: Some(sandhill_proto::ReadsFile {
                        path: format!("/nowhere/{}_R2.fastq.gz", l.name),
                        bytes: 1,
                    }),
                }],
                sample_name: None,
                kit: None,
                expected_cells: None,
                experiment: None,
            })
            .collect();
        let antibody = answers.chip.as_ref().unwrap().antibody.clone();
        let read = crate::quick::reads::chip_samples::suggest(
            &samples,
            Some(path.to_str().unwrap()),
            method,
            Some(&antibody),
        )
        .unwrap();
        assert!(read.unticked.is_empty(), "{:?}", read.unticked);
        assert_eq!(read.choice.antibody, antibody);
        assert_eq!(read.choice.target, answers.chip.as_ref().unwrap().target());
        for library in &libraries {
            let row = read
                .assignments
                .iter()
                .find(|r| r.sample == library.name)
                .unwrap_or_else(|| panic!("{} read back", library.name));
            assert_eq!(row.control_kind, library.control_kind, "{}", library.name);
            if library.is_control() {
                continue;
            }
            assert_eq!(Some(&row.group), library.group.as_ref(), "{}", library.name);
            assert_eq!(Some(row.replicate), library.replicate, "{}", library.name);
            assert_eq!(row.antibody.as_deref(), Some(antibody.as_str()));
            assert_eq!(row.control, library.control, "{}", library.name);
        }
    }
}

#[test]
fn the_reads_that_came_are_compared_as_libraries() {
    let answers = lncap_ar();
    let advice = advise(&answers);
    let names = planned_names(&answers);
    let all: Vec<sandhill_proto::ReadsSample> = names
        .iter()
        .map(|name| sandhill_proto::ReadsSample {
            name: name.clone(),
            included: true,
            lanes: vec![sandhill_proto::ReadsLane {
                lane: "L001".into(),
                run: None,
                read1: sandhill_proto::ReadsFile {
                    path: format!("/data/{name}_R1.fastq.gz"),
                    bytes: 1,
                },
                read2: Some(sandhill_proto::ReadsFile {
                    path: format!("/data/{name}_R2.fastq.gz"),
                    bytes: 1,
                }),
            }],
            sample_name: None,
            kit: None,
            expected_cells: None,
            experiment: None,
        })
        .collect();
    let lines = compare_reads(
        &answers,
        &advice.suggestions,
        &sequenced(&answers, &all, Some(42)),
    );
    assert_eq!(
        lines,
        [
            "Planned 8 libraries; all 8 arrived.",
            "Planned paired-end, 2×50 or longer; these reads are 2×42. They are used as they are."
        ]
    );
    let seven: Vec<_> = all
        .iter()
        .filter(|s| s.name != "R1881_IgG")
        .cloned()
        .collect();
    let came = sequenced(&answers, &seven, Some(50));
    assert_eq!(
        compare_reads(&answers, &advice.suggestions, &came),
        ["Planned 8 libraries; 7 arrived. R1881_IgG is missing."]
    );
    assert_eq!(
        as_sequenced(&answers, &advice.suggestions, &came).as_deref(),
        Some("7 of the 8 planned libraries were sequenced (R1881_IgG was not).")
    );
}

#[test]
fn a_plans_antibody_sets_its_steps_before_the_reads() {
    let dir = tempfile::tempdir().unwrap();
    let project = crate::quick::guided::create_plan(
        GuidedKind::ChipCut,
        dir.path().to_str().unwrap(),
        "Prostate H3K27me3 ChIP",
    )
    .unwrap();
    let steps = |project: &std::path::Path| -> Vec<GuidedStepId> {
        crate::quick::guided::read(project)
            .unwrap()
            .steps
            .iter()
            .map(|s| s.id)
            .collect()
    };
    let with_motifs = steps(&project);
    assert_eq!(with_motifs.len(), 11);
    save(&project, prostate_k27()).unwrap();
    let marks = steps(&project);
    assert_eq!(marks.len(), 10);
    assert!(!marks.contains(&GuidedStepId::Motifs));
    assert_eq!(
        crate::quick::guided::read(&project).unwrap().chip_target(),
        ChipTarget::BroadMark
    );
    save(&project, lncap_ar()).unwrap();
    assert_eq!(steps(&project), with_motifs);
    // Not decided yet: no sheet.
    save(&project, biopsy_ar()).unwrap();
    let err = write_sheet(&project, "2026-12-11").unwrap_err();
    assert!(
        format!("{err:#}").contains("Choose a method first"),
        "{err:#}"
    );
}
