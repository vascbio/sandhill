use std::collections::HashSet;

use proptest::prelude::*;
use sandhill_proto::{
    DesignAmount, DesignCells, DesignCollected, DesignFind, DesignGroup, DesignKept,
    DesignOrganism, DesignQuality, DesignRna, DesignTubes, WorkItOutChoice,
};

use super::*;

/// A human study: frozen tumour and normal tissue from 6 people, paired,
/// in batches (the drawings' made-up study).
fn tumour_and_normal() -> DesignAnswers {
    DesignAnswers {
        samples: Some(DesignSamples::Tissue),
        kept: Some(DesignKept::Frozen),
        organism: Some(DesignOrganism::Human),
        find: Some(DesignFind::Changed),
        rna: Some(DesignRna::Mrna),
        amount: Some(DesignAmount::Over100),
        quality: Some(DesignQuality::RinOver7),
        groups: vec![DesignGroup::new("Normal", 6), DesignGroup::new("Tumour", 6)],
        paired: true,
        collected: Some(DesignCollected::InBatches),
        ..DesignAnswers::default()
    }
}

/// Human whole blood not drawn yet, two groups of 4.
fn whole_blood() -> DesignAnswers {
    DesignAnswers {
        samples: Some(DesignSamples::WholeBlood),
        collected_in: Some(DesignTubes::NotYet),
        organism: Some(DesignOrganism::Human),
        find: Some(DesignFind::Changed),
        rna: Some(DesignRna::Mrna),
        amount: Some(DesignAmount::From10To100),
        quality: Some(DesignQuality::RinOver7),
        groups: vec![
            DesignGroup::new("Healthy", 4),
            DesignGroup::new("Sepsis", 4),
        ],
        collected: Some(DesignCollected::AtOnce),
        ..DesignAnswers::default()
    }
}

fn rules_of(answers: &DesignAnswers) -> Vec<String> {
    advise(answers)
        .suggestions
        .into_iter()
        .map(|s| s.rule)
        .collect()
}

#[test]
fn work_it_out_gives_hart_et_als_worked_example() {
    // α 0.05 two-sided, 90% power, 20 reads, σ 0.6, a 2-fold change: the
    // paper's 18 per group (only (ln Δ)² gives it).
    let n = per_group(1.96, 1.2816, 20.0, 0.6, 2.0);
    assert!((n - 17.93).abs() < 0.01, "{n}");
    assert_eq!(n.ceil() as u32, 18);
}

#[test]
fn work_it_out_gives_the_plans_table() {
    let table = work_it_out_table();
    let people: Vec<u32> = table.iter().map(|row| row.people).collect();
    let inbred: Vec<u32> = table.iter().map(|row| row.inbred).collect();
    assert_eq!(people, [30, 11, 5]);
    assert_eq!(inbred, [9, 3, 3]);
    assert_eq!(samples_per_group(2.0, DesignVariation::NotSure), 11);
}

#[test]
fn every_rule_names_a_setting_and_sources_that_exist_and_every_source_is_used() {
    let rules = rules();
    let settings: Vec<(GuidedKind, &str)> = rules
        .settings
        .iter()
        .map(|s| (s.kind, s.id.as_str()))
        .collect();
    let sources: HashSet<&str> = rules.sources.iter().map(|s| s.id.as_str()).collect();
    let mut used: HashSet<&str> = ["S8", "S9"].into_iter().collect();
    let mut ids = HashSet::new();
    for rule in &rules.rules {
        assert!(ids.insert(rule.id.as_str()), "{} twice", rule.id);
        assert!(
            settings.contains(&(rule.kind, rule.setting.as_str())),
            "{}",
            rule.id
        );
        assert_eq!(rule.checked.len(), 10, "{}", rule.id);
        for id in &rule.sources {
            assert!(sources.contains(id.as_str()), "{} cites {id}", rule.id);
            used.insert(id);
        }
        if rule.show {
            assert!(!rule.suggest.is_empty(), "{}", rule.id);
        }
        // Read quality compares the median with each reads rule's bound,
        // and Your reads the reads with each layout rule's.
        assert_eq!(
            rule.setting == "reads",
            rule.reads_from.is_some(),
            "{}",
            rule.id
        );
        assert_eq!(
            rule.setting == "layout",
            rule.length_from.is_some(),
            "{}",
            rule.id
        );
    }
    for source in &rules.sources {
        assert!(used.contains(source.id.as_str()), "{} unused", source.id);
        assert!(source.url.starts_with("https://"), "{}", source.id);
        assert!(
            !source.quote.is_empty() && !source.short.is_empty() && !source.citation.is_empty()
        );
        // Checked with the rules, or since (S28 again on 2026-12-07, Q901).
        assert_eq!(source.checked.len(), 10, "{}", source.id);
        assert!(source.checked >= rules.checked, "{}", source.id);
    }
    // Each setting's last rule matches anything, so every setting gets one.
    for setting in &rules.settings {
        let last = rules
            .rules
            .iter()
            .rfind(|rule| rule.kind == setting.kind && rule.setting == setting.id)
            .unwrap_or_else(|| panic!("{} has no rule", setting.id));
        let catch_all = last.when.iter().any(|alternative| alternative.is_empty());
        let covered_by_kind = matches!(setting.id.as_str(), "library" | "reads" | "samples");
        assert!(catch_all || covered_by_kind, "{} may get none", setting.id);
    }
}

#[test]
fn frozen_human_tissue_in_pairs_gets_poly_a_and_six_per_group() {
    let answers = tumour_and_normal();
    let advice = advise(&answers);
    assert!(advice.complete);
    assert_eq!(
        advice.summary,
        "Poly(A), stranded · 20 to 30 million reads per sample · single-end 50 to 75, or paired-end at the same price · 6 per group, in pairs"
    );
    assert_eq!(advice.rail, "Poly(A) · SE 50–75 · 20–30M · 6 per group");
    assert_eq!(
        rules_of(&answers),
        [
            "library-poly-a",
            "strand-stranded",
            "reads-changed",
            "layout-genes",
            "samples-6-to-11",
            "pairs-paired",
            "batches-paired",
            "umis-no",
            "spike-ins-choice",
            "prep-tissue",
            "prep-quality-rin",
            "prep-together",
        ]
    );
    let library = &advice.suggestions[0];
    assert_eq!(library.label, "Library");
    assert_eq!(
        library
            .sources
            .iter()
            .map(|s| s.short.as_str())
            .collect::<Vec<_>>(),
        ["Conesa et al. 2016", "NEB’s poly(A) protocol"]
    );
    assert!(!library.rule_of_thumb);
    let reads = advice
        .suggestions
        .iter()
        .find(|s| s.setting == "reads")
        .unwrap();
    assert!(reads.rule_of_thumb);
    assert_eq!(
        advice.suggestions[4].suggest,
        "6 per group, as planned; 12 when small changes matter"
    );
}

#[test]
fn human_whole_blood_gets_rna_tubes_globin_removal_and_more_reads() {
    let answers = whole_blood();
    let rules = rules_of(&answers);
    for rule in [
        "library-blood",
        "tubes-not-yet",
        "reads-blood",
        "prep-blood",
        "samples-3-to-5",
    ] {
        assert!(rules.iter().any(|r| r == rule), "{rule} in {rules:?}");
    }
    for rule in [
        "globin-blood-rrna",
        "prep-tissue",
        "species-globin",
        "species-depletion",
    ] {
        assert!(!rules.iter().any(|r| r == rule), "{rule} in {rules:?}");
    }
    // Collected already in RNA tubes: no tubes line.
    let drawn = DesignAnswers {
        collected_in: Some(DesignTubes::RnaTubes),
        ..whole_blood()
    };
    assert!(!rules_of(&drawn).iter().any(|r| r == "tubes-not-yet"));
    // All RNA from blood: rRNA depletion, and the globin counts dropped.
    let all = DesignAnswers {
        rna: Some(DesignRna::All),
        ..whole_blood()
    };
    let rules = rules_of(&all);
    assert!(rules.iter().any(|r| r == "library-all-rna"));
    assert!(rules.iter().any(|r| r == "globin-blood-rrna"));
}

#[test]
fn human_ffpe_gets_rrna_depletion_dv200_and_a_third_more_reads() {
    let answers = DesignAnswers {
        kept: Some(DesignKept::Ffpe),
        quality: Some(DesignQuality::NotMeasured),
        ..tumour_and_normal()
    };
    assert!(answers.asks_dv200());
    let rules = rules_of(&answers);
    for rule in [
        "library-degraded",
        "quality-ffpe-unmeasured",
        "reads-degraded",
        "prep-quality-dv200",
    ] {
        assert!(rules.iter().any(|r| r == rule), "{rule} in {rules:?}");
    }
    assert!(!rules.iter().any(|r| r == "prep-tissue"));
    // A RIN pill on FFPE isn't an answer to its DV200 question.
    let rin = DesignAnswers {
        quality: Some(DesignQuality::RinOver7),
        ..answers.clone()
    };
    assert!(!rin.complete());
    let low = DesignAnswers {
        quality: Some(DesignQuality::Dv200Under30),
        ..answers
    };
    assert!(rules_of(&low).iter().any(|r| r == "quality-dv200-low"));
}

#[test]
fn under_ten_nanograms_of_human_rna_gets_a_low_input_kit_and_umis() {
    let answers = DesignAnswers {
        samples: Some(DesignSamples::Cells),
        kept: Some(DesignKept::Fresh),
        amount: Some(DesignAmount::Under10),
        ..tumour_and_normal()
    };
    let rules = rules_of(&answers);
    for rule in ["input-low", "umis-yes", "prep-cells"] {
        assert!(rules.iter().any(|r| r == rule), "{rule} in {rules:?}");
    }
}

#[test]
fn human_small_rna_gets_its_own_library_and_says_it_isnt_analysed_yet() {
    let answers = DesignAnswers {
        rna: Some(DesignRna::Small),
        ..tumour_and_normal()
    };
    let advice = advise(&answers);
    let rules: Vec<&str> = advice.suggestions.iter().map(|s| s.rule.as_str()).collect();
    for rule in [
        "library-small-rna",
        "extraction-small-rna",
        "reads-small-rna",
        "layout-small-rna",
        "umis-yes",
        "note-small-rna",
    ] {
        assert!(rules.contains(&rule), "{rule} in {rules:?}");
    }
    assert!(
        advice
            .summary
            .starts_with("Small RNA library · 10 million reads per sample · single-end 50")
    );
    let isoforms = DesignAnswers {
        find: Some(DesignFind::Splicing),
        ..tumour_and_normal()
    };
    let rules = rules_of(&isoforms);
    for rule in ["reads-splicing", "layout-isoforms", "note-isoforms"] {
        assert!(rules.iter().any(|r| r == rule), "{rule} in {rules:?}");
    }
}

#[test]
fn an_unfinished_plan_has_no_suggestions_yet() {
    let advice = advise(&DesignAnswers::first());
    assert!(!advice.complete);
    assert!(advice.suggestions.is_empty());
    assert_eq!(advice.work_it_out.len(), 3);
}

#[test]
fn the_sheet_lists_the_plan_and_every_planned_sample() {
    let answers = tumour_and_normal();
    let advice = advise(&answers);
    let sheet = Sheet::new("Tumour and normal", &answers, &advice, "2026-12-07");
    let text = sheet.text();
    assert!(text.starts_with("Sequencing request\nTumour and normal · 7 December 2026\n\n"));
    assert!(text.contains("Organism: Human (Homo sapiens)\n"));
    assert!(text.contains("Kind: Frozen tissue; total RNA, over 100 ng each, RIN over 7\n"));
    assert!(text.contains("Library: Poly(A) selection, stranded\n"));
    assert!(text.contains("Sample  Group   Person  Batch  RNA (ng/µl)  RIN\n"));
    assert!(text.contains("P1_N    Normal  P1\n"));
    assert!(text.contains("P6_T    Tumour  P6\n"));
    assert!(
        text.trim_end()
            .ends_with("please tell us if your usual settings differ.")
    );
    let csv = sheet.samples_csv();
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[0], "sample,group,person,batch");
    assert_eq!(lines[1], "P1_N,Normal,P1,");
    assert_eq!(lines.len(), 13);
    let md = sheet.summary_md();
    assert!(md.contains("- **Library:** Poly(A) selection, stranded. It keeps"));
    assert!(md.contains("[Conesa et al. 2016](https://doi.org/10.1186/s13059-016-0881-8)"));
    let qmd = sheet.qmd();
    assert!(qmd.contains("format:\n  typst:"));
    assert!(qmd.contains("engine: markdown"));
    assert!(!qmd.contains("```"), "no code chunks: Quarto starts no R");
    let paragraph = methods_paragraph(&answers, &advice, sandhill_proto::DesignStart::Planned);
    assert!(paragraph.starts_with("The experiment was planned in Sandhill before sequencing, with suggestions checked against published sources on 6 December 2026: frozen tissue, 12 samples in 2 groups (Normal 6, Tumour 6), paired, collected in batches; the suggested library was poly(A) selection, stranded;"), "{paragraph}");
    // Filled in for data already sequenced, it says so.
    let later = methods_paragraph(&answers, &advice, sandhill_proto::DesignStart::FromData);
    assert!(
        later.starts_with("The experiment's design was recorded in Sandhill after sequencing"),
        "{later}"
    );
}

#[test]
fn a_set_number_of_batches_fills_in_the_batch_column() {
    // Paired: a person's two samples share a batch.
    let mut answers = tumour_and_normal();
    answers.batches = Some(2);
    let advice = advise(&answers);
    let sheet = Sheet::new("Tumour and normal", &answers, &advice, "2026-12-07");
    let text = sheet.text();
    assert!(
        text.contains("Samples: 12 (Normal 6, Tumour 6); paired: one of each group from each of 6 people; collected in 2 batches, as in the table below\n"),
        "{text}"
    );
    assert!(text.contains("P1_N    Normal  P1      1\n"), "{text}");
    assert!(text.contains("P2_T    Tumour  P2      2\n"), "{text}");
    let csv = sheet.samples_csv();
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[0], "sample,group,person,batch");
    assert_eq!(
        &lines[1..4],
        ["P1_N,Normal,P1,1", "P2_N,Normal,P2,2", "P3_N,Normal,P3,1"]
    );
    assert_eq!(lines[7], "P1_T,Tumour,P1,1");
    let md = sheet.summary_md();
    assert!(md.contains("- **Batches:** 2\n"), "{md}");
    assert!(md.contains(r"| P2\_N | Normal | P2 | 2 |"), "{md}");
    let qmd = sheet.qmd();
    assert!(qmd.contains(r"| P2\_N | Normal | P2 | 2 |"), "{qmd}");
    let paragraph = methods_paragraph(&answers, &advice, sandhill_proto::DesignStart::Planned);
    assert!(
        paragraph.contains("paired, collected in 2 batches;"),
        "{paragraph}"
    );

    // Not paired: the dealing carries on from one group to the next.
    let mut answers = whole_blood();
    answers.collected = Some(DesignCollected::InBatches);
    answers.batches = Some(3);
    let advice = advise(&answers);
    let sheet = Sheet::new("Sepsis", &answers, &advice, "2026-12-07");
    let batches: Vec<String> = sheet
        .samples_csv()
        .lines()
        .skip(1)
        .map(|line| line.rsplit(',').next().unwrap().to_owned())
        .collect();
    assert_eq!(batches, ["1", "2", "3", "1", "2", "3", "1", "2"]);

    // Back to All at once: no Batch column, whatever was set.
    answers.collected = Some(DesignCollected::AtOnce);
    let sheet = Sheet::new("Sepsis", &answers, &advice, "2026-12-07");
    assert_eq!(sheet.samples_csv().lines().next(), Some("sample,group"));
}

#[test]
fn the_summary_says_when_work_it_out_asks_for_more_than_the_plan() {
    let mut answers = tumour_and_normal();
    answers.work_it_out = Some(WorkItOutChoice {
        fold: 2.0,
        variation: DesignVariation::People,
    });
    let advice = advise(&answers);
    let md = Sheet::new("Tumour and normal", &answers, &advice, "2026-12-07").summary_md();
    assert!(
        md.contains("Your plan has 6 per group; Work It Out gives about 11 for a 2-fold change, though pairs need fewer.\n"),
        "{md}"
    );
    answers.work_it_out = Some(WorkItOutChoice {
        fold: 3.0,
        variation: DesignVariation::People,
    });
    let md = Sheet::new("Tumour and normal", &answers, &advice, "2026-12-07").summary_md();
    assert!(!md.contains("Your plan has"), "{md}");
}

#[test]
fn quarto_versions_read_from_its_first_line() {
    assert_eq!(quarto_version("1.6.40\n"), Some((1, 6)));
    assert_eq!(quarto_version("1.3.450"), Some((1, 3)));
    assert_eq!(quarto_version("v1"), None);
    assert!((1, 6) >= QUARTO_TYPST && (1, 3) < QUARTO_TYPST);
}

// ---- Every combination of answers ------------------------------------------

/// The kinds of samples with how they are kept: 11 in all.
fn kinds() -> Vec<DesignAnswers> {
    let mut out = Vec::new();
    for kept in [DesignKept::Fresh, DesignKept::Frozen] {
        out.push(DesignAnswers {
            samples: Some(DesignSamples::Cells),
            kept: Some(kept),
            ..DesignAnswers::default()
        });
    }
    for kept in DesignKept::ALL {
        for rich_in_blood in [false, true] {
            out.push(DesignAnswers {
                samples: Some(DesignSamples::Tissue),
                kept: Some(kept),
                rich_in_blood,
                ..DesignAnswers::default()
            });
        }
    }
    for tubes in DesignTubes::ALL {
        out.push(DesignAnswers {
            samples: Some(DesignSamples::WholeBlood),
            collected_in: Some(tubes),
            ..DesignAnswers::default()
        });
    }
    out
}

/// What must hold for any complete answers: every setting gets exactly one
/// rule, the ones always shown are shown, every suggestion has a source (a
/// step to prepare may be a rule of thumb instead) and a checked date.
fn check(answers: &DesignAnswers) -> Result<(), String> {
    if !answers.complete() {
        return Err(format!("incomplete: {answers:?}"));
    }
    for (setting, rule) in picked(answers) {
        let rule = rule.ok_or_else(|| format!("{} got no rule for {answers:?}", setting.id))?;
        if setting.always && !rule.show {
            return Err(format!("{} hidden for {answers:?}", setting.id));
        }
    }
    let advice = advise(answers);
    for s in &advice.suggestions {
        let sourced = !s.sources.is_empty();
        let ok = match s.group.as_str() {
            "suggest" => sourced,
            "prepare" => sourced || s.rule_of_thumb,
            _ => true,
        };
        if !ok || s.checked.len() != 10 {
            return Err(format!("{} lacks a source or date", s.rule));
        }
        if s.suggest.contains('{') {
            return Err(format!("{} left a placeholder", s.rule));
        }
    }
    let settings: HashSet<&str> = advice
        .suggestions
        .iter()
        .map(|s| s.setting.as_str())
        .collect();
    if settings.len() != advice.suggestions.len() {
        return Err("a setting shown twice".into());
    }
    Ok(())
}

#[test]
fn every_combination_of_answers_gets_one_suggestion_per_setting() {
    let mut n = 0;
    for kind in kinds() {
        let qualities = if kind.asks_dv200() {
            DesignQuality::DV200
        } else {
            DesignQuality::RIN
        };
        // Human only: other species' rules are written, never tested
        // (window.md, 2026-11-28; the plan's section 8).
        for organism in [DesignOrganism::Human] {
            for find in DesignFind::ALL {
                for rna in DesignRna::ALL {
                    for amount in DesignAmount::ALL {
                        for quality in qualities {
                            for size in [2, 4, 6, 12] {
                                let answers = DesignAnswers {
                                    organism: Some(organism),
                                    find: Some(find),
                                    rna: Some(rna),
                                    amount: Some(amount),
                                    quality: Some(quality),
                                    groups: vec![
                                        DesignGroup::new("Control", size),
                                        DesignGroup::new("Treated", size),
                                    ],
                                    collected: Some(DesignCollected::InBatches),
                                    paired: size % 4 == 0,
                                    ..kind.clone()
                                };
                                check(&answers).unwrap();
                                n += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(n, 11 * 4 * 3 * 4 * 4 * 4);
}

fn answers_strategy() -> impl Strategy<Value = DesignAnswers> {
    (
        0..11usize,
        0..4usize,
        0..3usize,
        0..4usize,
        0..4usize,
        proptest::collection::vec(1u32..40, 1..5),
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(
            |(kind, find, rna, amount, quality, sizes, paired, batches)| {
                let kind = kinds().swap_remove(kind);
                let qualities = if kind.asks_dv200() {
                    DesignQuality::DV200
                } else {
                    DesignQuality::RIN
                };
                DesignAnswers {
                    organism: Some(DesignOrganism::Human),
                    find: Some(DesignFind::ALL[find]),
                    rna: Some(DesignRna::ALL[rna]),
                    amount: Some(DesignAmount::ALL[amount]),
                    quality: Some(qualities[quality]),
                    groups: sizes
                        .iter()
                        .enumerate()
                        .map(|(ix, &n)| DesignGroup::new(&format!("Group {ix}"), n))
                        .collect(),
                    paired,
                    collected: Some(if batches {
                        DesignCollected::InBatches
                    } else {
                        DesignCollected::AtOnce
                    }),
                    ..kind
                }
            },
        )
}

proptest! {
    #[test]
    fn any_answers_get_one_sourced_suggestion_per_setting(answers in answers_strategy()) {
        prop_assert_eq!(check(&answers), Ok(()));
    }

    #[test]
    fn work_it_out_never_suggests_fewer_than_three(
        fold in 1.05f64..20.0,
        inbred in any::<bool>(),
    ) {
        let variation = if inbred { DesignVariation::Inbred } else { DesignVariation::People };
        prop_assert!(samples_per_group(fold, variation) >= 3);
    }

    #[test]
    fn work_it_out_needs_more_samples_for_smaller_changes(a in 1.05f64..10.0, b in 1.05f64..10.0) {
        let (small, big) = if a < b { (a, b) } else { (b, a) };
        prop_assert!(
            samples_per_group(small, DesignVariation::People)
                >= samples_per_group(big, DesignVariation::People)
        );
    }
}

// ---- When the reads come ---------------------------------------------------

fn arrived(names: &[(&str, bool)]) -> Vec<sandhill_proto::ReadsSample> {
    names
        .iter()
        .map(|(name, paired)| sandhill_proto::ReadsSample {
            name: (*name).into(),
            included: true,
            lanes: vec![sandhill_proto::ReadsLane {
                lane: "L001".into(),
                run: None,
                read1: sandhill_proto::ReadsFile {
                    path: format!("/data/{name}_R1.fastq.gz"),
                    bytes: 1,
                },
                read2: paired.then(|| sandhill_proto::ReadsFile {
                    path: format!("/data/{name}_R2.fastq.gz"),
                    bytes: 1,
                }),
            }],
            sample_name: None,
            kit: None,
            expected_cells: None,
        })
        .collect()
}

/// The lines Your reads shows for `samples` read `length` long.
fn compare(
    answers: &DesignAnswers,
    samples: &[sandhill_proto::ReadsSample],
    length: u32,
) -> Vec<String> {
    let advice = advise(answers);
    compare_reads(
        answers,
        &advice.suggestions,
        &sequenced(answers, samples, Some(length)),
    )
}

#[test]
fn the_reads_that_came_are_compared_with_the_planned_samples() {
    let answers = DesignAnswers {
        groups: vec![DesignGroup::new("Normal", 2), DesignGroup::new("Tumour", 2)],
        ..tumour_and_normal()
    };
    // All as planned: nothing to say.
    let all = arrived(&[
        ("P1_N", true),
        ("P2_N", true),
        ("P1_T", true),
        ("P2_T", true),
    ]);
    assert!(compare(&answers, &all, 150).is_empty());
    // One short, one new.
    let short = arrived(&[
        ("P1_N", true),
        ("P2_N", true),
        ("P1_T", true),
        ("P3_T", true),
    ]);
    assert_eq!(
        compare(&answers, &short, 150),
        [
            "Planned 4 samples; 4 arrived. P2_T is missing.",
            "P3_T wasn’t in the plan."
        ]
    );
    // Names the plan doesn't know: the sample sheet matches them.
    let renamed = arrived(&[("control1", true), ("treated1", false)]);
    assert_eq!(
        compare(&answers, &renamed, 75),
        [
            "Planned 4 samples; 2 arrived.",
            "None of the samples is named as planned: Your reads matches the sample sheet to them."
        ]
    );
}

#[test]
fn single_end_or_short_reads_against_the_plan_get_one_line() {
    let answers = DesignAnswers {
        groups: vec![DesignGroup::new("Normal", 2), DesignGroup::new("Tumour", 2)],
        ..tumour_and_normal()
    };
    let single = arrived(&[
        ("P1_N", false),
        ("P2_N", false),
        ("P1_T", false),
        ("P2_T", false),
    ]);
    // Changed genes: single-end 75 is what the plan suggests.
    assert!(compare(&answers, &single, 75).is_empty());
    // Shorter than ENCODE's 50 bases.
    assert_eq!(
        compare(&answers, &single, 36),
        [
            "Planned reads of 50 bases or longer; these reads are single-end 36. They are counted as they are."
        ]
    );
    // Splicing asks for pairs of 100 or longer.
    let isoforms = DesignAnswers {
        find: Some(DesignFind::Splicing),
        ..answers
    };
    assert_eq!(
        compare(&isoforms, &single, 75),
        [
            "Planned paired-end, 2×100 or longer; these reads are single-end 75. They are counted as they are."
        ]
    );
    let pairs = arrived(&[
        ("P1_N", true),
        ("P2_N", true),
        ("P1_T", true),
        ("P2_T", true),
    ]);
    assert_eq!(
        compare(&isoforms, &pairs, 75),
        [
            "Planned paired-end, 2×100 or longer; these reads are 2×75. They are counted as they are."
        ]
    );
    assert!(compare(&isoforms, &pairs, 150).is_empty());
    let mixed = arrived(&[
        ("P1_N", true),
        ("P2_N", false),
        ("P1_T", true),
        ("P2_T", true),
    ]);
    assert_eq!(
        compare(&isoforms, &mixed, 150),
        [
            "Planned paired-end, 2×100 or longer; some of these reads are single-end. They are counted as they are."
        ]
    );
}

#[test]
fn the_report_says_how_the_reads_differ_in_one_sentence() {
    let answers = DesignAnswers {
        find: Some(DesignFind::Splicing),
        ..tumour_and_normal()
    };
    let advice = advise(&answers);
    let names: Vec<(String, bool)> = design_sample_names(&answers.groups, true)
        .into_iter()
        .flatten()
        .filter(|name| name != "P4_T")
        .map(|name| (name, true))
        .collect();
    let names: Vec<(&str, bool)> = names.iter().map(|(n, p)| (n.as_str(), *p)).collect();
    let came = sequenced(&answers, &arrived(&names), Some(75));
    assert_eq!(
        as_sequenced(&answers, &advice.suggestions, &came).as_deref(),
        Some(
            "The reads arrived as paired-end 2×75 (paired-end, 2×100 or longer was planned), and 11 of the 12 planned samples were sequenced (P4_T was not)."
        )
    );
    let all: Vec<(String, bool)> = design_sample_names(&answers.groups, true)
        .into_iter()
        .flatten()
        .map(|name| (name, true))
        .collect();
    let all: Vec<(&str, bool)> = all.iter().map(|(n, p)| (n.as_str(), *p)).collect();
    let came = sequenced(&answers, &arrived(&all), Some(150));
    assert_eq!(as_sequenced(&answers, &advice.suggestions, &came), None);
}

// ---- Bulk ATAC-seq -----------------------------------------------------------

/// A human ATAC-seq plan: fresh LNCaP cells, vehicle against R1881, 3 each,
/// 50,000 cells or more (the drawings' made-up study).
fn lncap() -> DesignAnswers {
    DesignAnswers {
        kind: GuidedKind::BulkAtacseq,
        samples: Some(DesignSamples::Cells),
        kept: Some(DesignKept::Fresh),
        cells: Some(DesignCells::From50000),
        organism: Some(DesignOrganism::Human),
        find: Some(DesignFind::OpenRegions),
        groups: vec![DesignGroup::new("Vehicle", 3), DesignGroup::new("R1881", 3)],
        collected: Some(DesignCollected::AtOnce),
        ..DesignAnswers::default()
    }
}

#[test]
fn fresh_human_cells_for_atac_seq_get_fifty_thousand_cells_and_paired_reads() {
    let answers = lncap();
    assert!(answers.complete());
    let advice = advise(&answers);
    assert_eq!(
        rules_of(&answers),
        [
            "atac-cells-live",
            "atac-reads-open",
            "atac-layout",
            "atac-replicates-planned",
            "atac-batches-together",
            "atac-prep-cells"
        ]
    );
    assert_eq!(
        advice.summary,
        "50,000 live cells · at least 25 million usable fragments: about 50 million read pairs · paired-end 2×50 or longer · 3 per group"
    );
    assert_eq!(
        advice.rail,
        "50,000 cells · 50M pairs · 2×50 or longer · 3 per group"
    );
    let batches = advice
        .suggestions
        .iter()
        .find(|s| s.setting == "batches")
        .unwrap();
    assert_eq!(
        batches.suggest,
        "Transpose, amplify and sequence all 6 together, every sample in each sequencing lane"
    );
    let layout = advice
        .suggestions
        .iter()
        .find(|s| s.setting == "layout")
        .unwrap();
    assert_eq!((layout.paired, layout.length_from), (Some(true), Some(50)));
    // No RNA-seq rule answers an ATAC-seq plan.
    assert!(
        advice
            .suggestions
            .iter()
            .all(|s| s.rule.starts_with("atac-"))
    );
}

#[test]
fn frozen_human_heart_for_atac_seq_gets_nuclei_and_the_mitochondria_line() {
    let answers = DesignAnswers {
        samples: Some(DesignSamples::Tissue),
        kept: Some(DesignKept::Frozen),
        mito_rich: true,
        cells: Some(DesignCells::Under5000),
        groups: vec![
            DesignGroup::new("Healthy", 2),
            DesignGroup::new("Failing", 2),
        ],
        collected: Some(DesignCollected::InBatches),
        ..lncap()
    };
    assert_eq!(
        rules_of(&answers),
        [
            "atac-nuclei",
            "atac-few-cells",
            "atac-reads-open",
            "atac-layout",
            "atac-replicates-two",
            "atac-batches-spread",
            "atac-mitochondria",
            "atac-prep-nuclei"
        ]
    );
    assert!(
        advise(&answers)
            .summary
            .starts_with("Omni-ATAC on 50,000 nuclei · ")
    );
}

#[test]
fn human_footprints_and_nucleosomes_get_deeper_reads_and_say_they_arent_analysed_yet() {
    for find in [DesignFind::Footprints, DesignFind::Nucleosomes] {
        let answers = DesignAnswers {
            find: Some(find),
            ..lncap()
        };
        let advice = advise(&answers);
        let reads = advice
            .suggestions
            .iter()
            .find(|s| s.setting == "reads")
            .unwrap();
        assert_eq!(reads.suggest, "200 million reads or more per sample");
        assert_eq!(reads.rule_of_thumb, find == DesignFind::Nucleosomes);
        let note = advice
            .suggestions
            .iter()
            .find(|s| s.group == "note")
            .unwrap();
        assert!(
            note.suggest.contains("aren’t in Sandhill yet"),
            "{}",
            note.suggest
        );
    }
}

#[test]
fn an_atac_seq_plan_keeps_only_its_own_answers() {
    let answers = DesignAnswers {
        paired: true,
        rna: Some(DesignRna::Mrna),
        kept: Some(DesignKept::Ffpe),
        find: Some(DesignFind::Changed),
        ..lncap()
    }
    .for_kind(GuidedKind::BulkAtacseq);
    assert!(!answers.paired);
    assert_eq!(
        (answers.rna, answers.kept, answers.find),
        (None, None, None)
    );
    assert!(!answers.complete());
    // And the RNA-seq plan forgets ATAC-seq's.
    let rna = DesignAnswers {
        cells: Some(DesignCells::Under5000),
        ..tumour_and_normal()
    }
    .for_kind(GuidedKind::BulkRnaseq);
    assert_eq!(rna.cells, None);
    assert!(rna.complete());
}

#[test]
fn the_atac_seq_sheet_has_replicates_and_cells_to_count() {
    let answers = DesignAnswers {
        collected: Some(DesignCollected::InBatches),
        batches: Some(3),
        ..lncap()
    };
    let advice = advise(&answers);
    let sheet = Sheet::new("LNCaP androgen", &answers, &advice, "2026-12-07");
    assert_eq!(
        sheet.samples_csv(),
        "sample,group,replicate,batch\nVehicle_1,Vehicle,1,1\nVehicle_2,Vehicle,2,2\nVehicle_3,Vehicle,3,3\nR1881_1,R1881,1,1\nR1881_2,R1881,2,2\nR1881_3,R1881,3,3\n"
    );
    let text = sheet.text();
    assert!(
        text.contains("Kind: Fresh cells; 50,000 or more cells or nuclei each\n"),
        "{text}"
    );
    assert!(
        text.contains("Library: ATAC-seq; 50,000 live cells per sample, counted just before\n"),
        "{text}"
    );
    assert!(
        text.contains("Sample     Group    Replicate  Batch  Cells counted"),
        "{text}"
    );
    let summary = sheet.summary_md();
    assert!(
        summary.contains("- **Cells or nuclei per sample:** 50,000 or more"),
        "{summary}"
    );
    assert!(!summary.contains("**Paired:**"), "{summary}");
    let methods = methods_paragraph(&answers, &advice, sandhill_proto::DesignStart::Planned);
    assert!(
        methods.contains("the suggested library was ATAC-seq, 50,000 live cells per sample, counted just before; paired-end, 2×50 or longer; at least 25 million usable fragments"),
        "{methods}"
    );
}

#[test]
fn single_end_atac_seq_reads_against_the_plan_say_the_peaks_are_found_as_they_are() {
    let answers = lncap();
    let names: Vec<(String, bool)> = design_sample_names(&answers.groups, false)
        .into_iter()
        .flatten()
        .map(|name| (name, false))
        .collect();
    let names: Vec<(&str, bool)> = names.iter().map(|(n, p)| (n.as_str(), *p)).collect();
    assert_eq!(
        compare(&answers, &arrived(&names), 50),
        [
            "Planned paired-end, 2×50 or longer; these reads are single-end 50. Sandhill finds the peaks in them as they are."
        ]
    );
}

/// Every complete human ATAC-seq plan: the kinds of samples, how many
/// cells, what to find, one to four replicates, at once or in batches.
fn atac_combinations() -> Vec<DesignAnswers> {
    let mut out = Vec::new();
    for (samples, kept, mito) in [
        (DesignSamples::Cells, DesignKept::Fresh, false),
        (DesignSamples::Cells, DesignKept::Frozen, false),
        (DesignSamples::Tissue, DesignKept::Fresh, false),
        (DesignSamples::Tissue, DesignKept::Frozen, false),
        (DesignSamples::Tissue, DesignKept::Fresh, true),
        (DesignSamples::Tissue, DesignKept::Frozen, true),
    ] {
        for cells in DesignCells::ALL {
            for find in DesignFind::ATAC {
                for size in 1..=4 {
                    for collected in DesignCollected::ALL {
                        out.push(DesignAnswers {
                            samples: Some(samples),
                            kept: Some(kept),
                            mito_rich: mito,
                            cells: Some(cells),
                            find: Some(find),
                            groups: vec![
                                DesignGroup::new("Vehicle", size),
                                DesignGroup::new("R1881", size + 1),
                            ],
                            collected: Some(collected),
                            ..lncap()
                        });
                    }
                }
            }
        }
    }
    out
}

#[test]
fn every_atac_seq_combination_gets_one_suggestion_per_setting() {
    let all = atac_combinations();
    assert_eq!(all.len(), 6 * 4 * 3 * 4 * 2);
    for answers in &all {
        check(answers).unwrap();
        let advice = advise(answers);
        // Cells or nuclei, never both and never neither.
        let on = advice
            .suggestions
            .iter()
            .filter(|s| matches!(s.setting.as_str(), "cells" | "nuclei"))
            .count();
        assert_eq!(on, 1, "{answers:?}");
        assert!(
            advice
                .suggestions
                .iter()
                .all(|s| s.rule.starts_with("atac-"))
        );
    }
}

proptest! {
    #[test]
    fn any_atac_seq_plan_gets_one_sourced_suggestion_per_setting(
        pick in 0..(6usize * 4 * 3 * 4 * 2),
        sizes in proptest::collection::vec(1u32..40, 1..6),
    ) {
        let answers = DesignAnswers {
            groups: sizes
                .iter()
                .enumerate()
                .map(|(ix, &n)| DesignGroup::new(&format!("Group {ix}"), n))
                .collect(),
            ..atac_combinations().swap_remove(pick)
        };
        prop_assert_eq!(check(&answers), Ok(()));
    }
}

/// A human plan and the reads that came for it: some planned samples, some
/// not planned, each paired or single-end, read `length` long.
fn plan_and_reads() -> impl Strategy<Value = (DesignAnswers, Vec<(String, bool)>, Option<u32>)> {
    (
        proptest::collection::vec(1u32..6, 1..4),
        any::<bool>(),
        any::<bool>(),
        proptest::collection::vec((any::<bool>(), any::<bool>()), 0..30),
        proptest::collection::vec(any::<bool>(), 0..3),
        20u32..200,
    )
        .prop_map(|(sizes, paired, splicing, picks, extras, length)| {
            let answers = DesignAnswers {
                find: Some(if splicing {
                    DesignFind::Splicing
                } else {
                    DesignFind::Changed
                }),
                groups: sizes
                    .iter()
                    .enumerate()
                    .map(|(ix, &n)| DesignGroup::new(&format!("Group {ix}"), n))
                    .collect(),
                paired,
                ..tumour_and_normal()
            };
            let planned: Vec<String> = design_sample_names(&answers.groups, answers.paired)
                .into_iter()
                .flatten()
                .collect();
            let mut came: Vec<(String, bool)> = planned
                .iter()
                .zip(&picks)
                .filter(|(_, (arrives, _))| *arrives)
                .map(|(name, (_, pairs))| (name.clone(), *pairs))
                .collect();
            for (ix, pairs) in extras.iter().enumerate() {
                came.push((format!("Extra_{}", ix + 1), *pairs));
            }
            let length = (!came.is_empty()).then_some(length);
            (answers, came, length)
        })
}

proptest! {
    /// The comparison of the reads with the plan: every planned name is
    /// either missing or arrived; the layout line shows exactly when the
    /// plan asked for pairs and a sample is single-end, or the reads are
    /// shorter than suggested; and Your reads' lines and the report's
    /// sentence say something exactly when the other does.
    #[test]
    fn the_reads_are_compared_with_any_human_plan((answers, came, length) in plan_and_reads()) {
        let names: Vec<(&str, bool)> = came.iter().map(|(n, p)| (n.as_str(), *p)).collect();
        let samples = arrived(&names);
        let advice = advise(&answers);
        let got = sequenced(&answers, &samples, length);
        let planned: Vec<String> = design_sample_names(&answers.groups, answers.paired)
            .into_iter()
            .flatten()
            .collect();
        prop_assert_eq!(got.planned as usize, planned.len());
        prop_assert_eq!(got.samples as usize, came.len());
        let arrived_planned = came.iter().filter(|(n, _)| planned.contains(n)).count();
        prop_assert_eq!(got.missing.len() + arrived_planned, planned.len());
        prop_assert_eq!(got.extra.len(), came.len() - arrived_planned);
        let layout = advice.suggestions.iter().find(|s| s.setting == "layout").unwrap();
        let single = came.iter().any(|(_, pairs)| !pairs);
        let short = matches!((layout.length_from, length), (Some(from), Some(n)) if n < from);
        let differs = (layout.paired == Some(true) && single) || short;
        let lines = compare_reads(&answers, &advice.suggestions, &got);
        prop_assert_eq!(lines.iter().any(|l| l.starts_with("Planned ") && l.contains("; these reads") || l.contains("some of these reads")), differs, "{:?}", lines);
        let sentence = as_sequenced(&answers, &advice.suggestions, &got);
        prop_assert_eq!(lines.is_empty(), sentence.is_none(), "{:?} / {:?}", lines, sentence);
        if came.is_empty() {
            prop_assert!(lines.is_empty());
        }
    }
}
