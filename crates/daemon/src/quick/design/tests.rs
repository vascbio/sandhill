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
        // The numbers of Sandhill's own questions (Q1229) stay out of it.
        let question = |w: &str| w.len() > 4 && w.starts_with('Q') && w[1..].parse::<u32>().is_ok();
        for said in [&rule.suggest, &rule.why] {
            let mut words = said.split(|c: char| !c.is_ascii_alphanumeric());
            assert!(!words.any(question), "{}: {said}", rule.id);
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
        // Sandhill's own rule (Q1229, Q1234) names no source and says so.
        let own = rules().rules.iter().any(|r| r.id == s.rule && r.own);
        let ok = match s.group.as_str() {
            "suggest" => sourced || (own && s.why.starts_with("Sandhill’s own rule")),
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
            experiment: None,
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

// ---- Western blot and RT-qPCR (phase 5 of docs/design/western-qpcr-plan.md) ----

use sandhill_proto::{
    BlotControl, BlotImager, BlotPlan, GuidedOutcome, PlannedHolds, QpcrChemistry, QpcrPlan,
    QpcrPlanEfficiency, QpcrRole,
};

/// The drawings' made-up LNCaP blot: 3 groups of 3, one per experiment, a
/// fluorescence imager, total protein, 15 lanes, the series ticked.
fn lncap_blot() -> DesignAnswers {
    DesignAnswers {
        samples: Some(DesignSamples::Cells),
        organism: Some(DesignOrganism::Human),
        groups: vec![
            DesignGroup::new("Veh", 3),
            DesignGroup::new("R1881", 3),
            DesignGroup::new("Enza", 3),
        ],
        blot: Some(BlotPlan {
            protein: "PSA".into(),
            imager: Some(BlotImager::Fluorescence),
            control: Some(BlotControl::TotalProtein),
            lanes: Some(15),
            ..BlotPlan::default()
        }),
        ..DesignAnswers::first_for(GuidedKind::WesternBlot)
    }
}

/// The drawings' RT-qPCR plan: 3 genes of interest, 3 reference genes, 9
/// samples, 96 wells, a dye, efficiency measured here.
fn lncap_qpcr() -> DesignAnswers {
    DesignAnswers {
        organism: Some(DesignOrganism::Human),
        groups: vec![
            DesignGroup::new("Veh", 3),
            DesignGroup::new("R1881", 3),
            DesignGroup::new("Enza", 3),
        ],
        qpcr: Some(QpcrPlan {
            genes: vec!["KLK3".into(), "TMPRSS2".into(), "FKBP5".into()],
            references: vec!["GAPDH".into(), "HPRT1".into(), "TBP".into()],
            plate: Some(96),
            chemistry: Some(QpcrChemistry::Dye),
            efficiency: Some(QpcrPlanEfficiency::Measure),
        }),
        ..DesignAnswers::first_for(GuidedKind::Rtqpcr)
    }
}

fn texts(layout: &sandhill_proto::BenchLayout) -> Vec<&str> {
    layout.checks.iter().map(|c| c.text.as_str()).collect()
}

#[test]
fn the_dilution_series_is_ticked_at_first() {
    // Q1158: ticked by default, in a new plan and in an old record without it.
    let first = DesignAnswers::first_for(GuidedKind::WesternBlot);
    assert!(first.blot.as_ref().unwrap().series);
    assert!(first.qpcr.is_none());
    let read: BlotPlan = serde_json::from_str("{}").unwrap();
    assert!(read.series && read.own_experiments);
    // A Western blot plan keeps no sequencing answers, and back.
    let mut answers = lncap_blot();
    answers.rna = Some(DesignRna::Mrna);
    answers.paired = true;
    let kept = answers.for_kind(GuidedKind::WesternBlot);
    assert_eq!(kept.rna, None);
    assert!(!kept.paired && kept.blot.is_some());
    assert!(kept.for_kind(GuidedKind::BulkRnaseq).blot.is_none());
}

#[test]
fn the_drawn_blot_gets_the_drawn_suggestions_and_loading_order() {
    let answers = lncap_blot();
    assert!(answers.complete());
    let advice = advise(&answers);
    assert!(advice.complete);
    assert_eq!(advice.rules_checked, "2026-12-09");
    assert_eq!(
        advice.summary,
        "Total-protein stain · a dilution series, 40 to 2.5 µg · 20 µg a lane · 3 experiments, every group on the gel · the imager’s 16-bit file"
    );
    assert_eq!(
        rules_of(&answers),
        [
            "wb-control-total",
            "wb-series",
            "wb-load",
            "wb-experiments",
            "wb-order",
            "wb-picture",
            "wb-antibodies",
        ]
    );
    let series = advice
        .suggestions
        .iter()
        .find(|s| s.setting == "series")
        .unwrap();
    assert_eq!(
        series.suggest,
        "One pooled lysate at 40, 20, 10, 5 and 2.5 µg, in lanes 11 to 15"
    );
    assert_eq!(
        series
            .sources
            .iter()
            .map(|s| s.short.as_str())
            .collect::<Vec<_>>(),
        ["Butler et al. 2019", "Taylor and Posch 2014"]
    );
    let layout = advice.layout.as_ref().unwrap();
    assert_eq!(layout.gels(), 1);
    let names: Vec<&str> = layout.lanes.iter().map(|l| l.sample.as_str()).collect();
    assert_eq!(
        names,
        [
            "", "Veh_1", "R1881_1", "Enza_1", "Veh_2", "R1881_2", "Enza_2", "Veh_3", "R1881_3",
            "Enza_3", "Pool", "Pool", "Pool", "Pool", "Pool"
        ]
    );
    assert_eq!(layout.lanes[0].holds, PlannedHolds::Marker);
    assert_eq!(layout.lanes[4].experiment, Some(2));
    let series: Vec<f64> = layout.lanes[10..]
        .iter()
        .map(|l| l.load_ug.unwrap())
        .collect();
    assert_eq!(series, [40.0, 20.0, 10.0, 5.0, 2.5]);
    assert_eq!(
        texts(layout),
        [
            "The plan fits one gel of 15 lanes: a marker, 9 samples and 5 steps of the series.",
            "Every group is on the gel in each of the 3 experiments.",
        ]
    );
    let tsv = bench::loading_order_tsv(layout);
    let lines: Vec<&str> = tsv.lines().collect();
    assert_eq!(
        lines[0],
        "gel\tlane\tholds\tsample\tgroup\texperiment\tload_ug"
    );
    assert_eq!(lines[1], "1\t1\tmarker\t\t\t\t");
    assert_eq!(lines[2], "1\t2\tsample\tVeh_1\tVeh\t1\t20");
    assert_eq!(lines[15], "1\t15\tseries\tPool\t\t\t2.5");
    // The methods say what was planned, on the bench rules' day.
    let methods = bench::methods(&answers, &advice);
    assert!(
        methods.starts_with("The experiment was planned in Sandhill before the gel, with suggestions checked against published sources on 9 December 2026: 9 samples in 3 groups (Veh 3, R1881 3, Enza 3), on 1 gel of 15 lanes; the suggested loading control was a total-protein stain on the same membrane, read before the antibodies;"),
        "{methods}"
    );
}

#[test]
fn a_narrow_gel_moves_whole_experiments_and_warns_of_a_split() {
    // 10 lanes with the series: gel 1 holds the marker, experiment 1 and
    // the series; experiments 2 and 3 go to gel 2.
    let mut answers = lncap_blot();
    answers.blot.as_mut().unwrap().lanes = Some(10);
    let advice = advise(&answers);
    let layout = advice.layout.as_ref().unwrap();
    assert_eq!(layout.gels(), 2);
    let gel1: Vec<PlannedHolds> = layout
        .lanes
        .iter()
        .filter(|l| l.gel == 1)
        .map(|l| l.holds)
        .collect();
    assert_eq!(gel1.len(), 10);
    assert_eq!(
        gel1.iter().filter(|h| **h == PlannedHolds::Sample).count(),
        3
    );
    assert_eq!(
        gel1.iter().filter(|h| **h == PlannedHolds::Series).count(),
        5
    );
    assert!(
        layout
            .lanes
            .iter()
            .filter(|l| l.gel == 2)
            .all(|l| l.holds != PlannedHolds::Series)
    );
    assert_eq!(
        texts(layout),
        [
            "The dilution series is on gel 1 only: gel 2’s loads are judged by gel 1’s range, which can differ from blot to blot.",
            "The plan takes 2 gels of 10 lanes: a marker on each, 9 samples and 5 steps of the series on gel 1.",
            "Every group is on one gel in each of the 3 experiments.",
        ]
    );
    let series = advice
        .suggestions
        .iter()
        .find(|s| s.setting == "series")
        .unwrap();
    assert_eq!(
        series.suggest,
        "One pooled lysate at 40, 20, 10, 5 and 2.5 µg, in lanes 5 to 9 of gel 1"
    );
    assert!(
        advice
            .summary
            .contains("3 experiments, every group on each gel")
    );

    // 12 groups of one, 10 lanes, no series: the experiment is split.
    let mut wide = lncap_blot();
    wide.groups = (1..=12)
        .map(|i| DesignGroup::new(&format!("G{i}"), 1))
        .collect();
    let plan = wide.blot.as_mut().unwrap();
    plan.lanes = Some(10);
    plan.series = false;
    let layout = advise(&wide).layout.unwrap();
    assert_eq!(layout.gels(), 2);
    assert_eq!(
        texts(&layout)[0],
        "Experiment 1’s 12 groups don’t fit one gel of 10 lanes: they are split over gels 1 and 2, and can’t all be compared within a gel. Choose more lanes, or fewer groups."
    );
    assert_eq!(
        rules_of(&wide)[1..4],
        ["wb-series-off", "wb-load", "wb-experiments-few"]
    );
}

/// "An 8th plate", as the number is said (Juanjose, 2026-12-23).
#[test]
fn the_efficiency_plates_have_the_article_of_their_number() {
    for (wells, samples, targets, short, long) in [
        (96, 14, 7, "an 8th and a 9th", "An 8th and a 9th plate: "),
        (384, 90, 6, "a 7th", "A 7th plate: "),
        (384, 90, 7, "an 8th", "An 8th plate: "),
        (384, 90, 10, "an 11th", "An 11th plate: "),
        (384, 90, 17, "an 18th", "An 18th plate: "),
        (
            384,
            90,
            24,
            "a 25th and a 26th",
            "A 25th and a 26th plate: ",
        ),
    ] {
        let mut answers = lncap_qpcr();
        answers.groups = vec![
            DesignGroup::new("Veh", samples / 2),
            DesignGroup::new("R1881", samples / 2),
        ];
        let plan = answers.qpcr.as_mut().unwrap();
        plan.plate = Some(wells);
        plan.genes = (1..targets).map(|n| format!("GENE{n}")).collect();
        plan.references = vec!["GAPDH".into()];
        let advice = advise(&answers);
        let end = format!(": {} plates, and {short} for efficiency", targets);
        assert!(advice.summary.ends_with(&end), "{}", advice.summary);
        assert!(
            advice
                .suggestions
                .iter()
                .any(|s| s.suggest.starts_with(long)),
            "{long}"
        );
    }
}

#[test]
fn the_drawn_qpcr_plan_gets_the_drawn_plates() {
    let answers = lncap_qpcr();
    assert!(answers.complete());
    let advice = advise(&answers);
    assert_eq!(
        advice.summary,
        "3 wells per sample and gene · NTC and No-RT for every gene · each gene’s samples on one plate: 3 plates, and a 4th and a 5th for efficiency"
    );
    let layout = advice.layout.as_ref().unwrap();
    let targets: Vec<Vec<&str>> = layout
        .plates
        .iter()
        .map(|p| p.targets.iter().map(String::as_str).collect())
        .collect();
    assert_eq!(
        targets,
        [
            vec!["KLK3", "TMPRSS2"],
            vec!["FKBP5", "GAPDH"],
            vec!["HPRT1", "TBP"],
            vec!["KLK3", "TMPRSS2", "FKBP5", "GAPDH"],
            vec!["HPRT1", "TBP"],
        ]
    );
    let at = |plate: u32, well: &str| {
        layout
            .wells
            .iter()
            .find(|w| w.plate == plate && w.well == well)
            .map(|w| (w.holds, w.sample.as_str(), w.target.as_str(), w.quantity))
    };
    // As drawn: rows A–C one gene, D–F the other, the blanks in G and H.
    assert_eq!(at(1, "A1"), Some((QpcrRole::Sample, "Veh_1", "KLK3", None)));
    assert_eq!(
        at(1, "C9"),
        Some((QpcrRole::Sample, "Enza_3", "KLK3", None))
    );
    assert_eq!(
        at(1, "D1"),
        Some((QpcrRole::Sample, "Veh_1", "TMPRSS2", None))
    );
    assert_eq!(at(1, "G1"), Some((QpcrRole::Ntc, "", "KLK3", None)));
    assert_eq!(at(1, "G4"), Some((QpcrRole::Ntc, "", "TMPRSS2", None)));
    assert_eq!(at(1, "H6"), Some((QpcrRole::NoRt, "", "TMPRSS2", None)));
    assert_eq!(at(1, "A10"), None);
    assert_eq!(
        at(4, "C5"),
        Some((QpcrRole::Standard, "Pool", "KLK3", Some(0.0001)))
    );
    assert_eq!(
        at(4, "A6"),
        Some((QpcrRole::Standard, "Pool", "TMPRSS2", Some(1.0)))
    );
    assert_eq!(layout.wells.iter().filter(|w| w.plate == 4).count(), 60);
    assert_eq!(
        texts(layout),
        [
            "6 genes on 3 plates of 96: 54 sample wells and 12 blanks each.",
            "Each gene’s 9 samples are all on one plate.",
            "Plates 4 and 5 hold each gene’s 5 tenfold steps of a pooled cDNA, 3 wells a step.",
        ]
    );
    let plates = advice
        .suggestions
        .iter()
        .find(|s| s.setting == "plates")
        .unwrap();
    assert_eq!(
        plates.suggest,
        "Every sample of a gene on one plate: 2 genes to a plate, 3 plates"
    );
    let refs = advice
        .suggestions
        .iter()
        .find(|s| s.setting == "references")
        .unwrap();
    assert_eq!(
        refs.suggest,
        "Your 3, checked on these samples before anything is divided by them"
    );
    assert!(advice.suggestions.iter().any(|s| s.rule == "q-melt-dye"));
    let tsv = bench::plate_layout_tsv(layout);
    assert!(
        tsv.starts_with(
            "plate\twell\tholds\tsample\ttarget\tquantity\n1\tA1\tsample\tVeh_1\tKLK3\t\n"
        ),
        "{tsv}"
    );
    assert!(tsv.contains("\n1\tH1\tno-rt\t\tKLK3\t\n"));
    assert!(tsv.contains("\n4\tA5\tstandard\tPool\tKLK3\t0.0001\n"));
}

#[test]
fn many_samples_take_more_rows_and_too_many_wait_for_384_wells() {
    // 18 samples on 96: two bands of rows, one gene to a plate.
    let mut answers = lncap_qpcr();
    answers.groups = vec![
        DesignGroup::new("Veh", 6),
        DesignGroup::new("R1881", 6),
        DesignGroup::new("Enza", 6),
    ];
    answers.qpcr.as_mut().unwrap().efficiency = Some(QpcrPlanEfficiency::NotMeasured);
    let layout = advise(&answers).layout.unwrap();
    assert!(layout.fits);
    assert_eq!(layout.plates.len(), 6);
    let wells: Vec<&str> = layout
        .wells
        .iter()
        .filter(|w| w.plate == 1 && w.sample == "Enza_1")
        .map(|w| w.well.as_str())
        .collect();
    assert_eq!(wells, ["D1", "E1", "F1"]);
    // 27 samples don't fit one plate of 96 with their blanks.
    answers.groups = vec![
        DesignGroup::new("Veh", 9),
        DesignGroup::new("R1881", 9),
        DesignGroup::new("Enza", 9),
    ];
    let advice = advise(&answers);
    let layout = advice.layout.as_ref().unwrap();
    assert!(!layout.fits);
    assert_eq!(layout.checks[0].outcome, GuidedOutcome::Fail);
    assert!(rules_of(&answers).contains(&"q-plates-split".to_string()));
    // 384 wells take them, two genes to a plate.
    answers.qpcr.as_mut().unwrap().plate = Some(384);
    let layout = advise(&answers).layout.unwrap();
    assert!(layout.fits);
    assert!(layout.plates.iter().all(|p| p.targets.len() <= 2));
    assert_eq!(layout.plates.len(), 3);
}

#[test]
fn every_planned_well_and_lane_is_unique_and_on_its_plate() {
    for (groups, size) in [(1u32, 96u32), (4, 96), (8, 96), (2, 384), (13, 384)] {
        let mut answers = lncap_qpcr();
        answers.groups = vec![DesignGroup::new("A", groups), DesignGroup::new("B", groups)];
        answers.qpcr.as_mut().unwrap().plate = Some(size);
        let Some(layout) = advise(&answers).layout.filter(|l| l.fits) else {
            continue;
        };
        let (rows, cols) = sandhill_proto::plate_shape(size);
        let mut seen = HashSet::new();
        for w in &layout.wells {
            assert!(
                seen.insert((w.plate, w.well.clone())),
                "{} twice on plate {}",
                w.well,
                w.plate
            );
            let row = u32::from(w.well.as_bytes()[0] - b'A');
            let col: u32 = w.well[1..].parse().unwrap();
            assert!(
                row < rows && (1..=cols).contains(&col),
                "{} on {size}",
                w.well
            );
        }
    }
}

/// The real run's Starost plan: groups of 1 and 2, so 2 experiments, not
/// the smallest group's 1, and the starved group only in the first.
#[test]
fn unequal_groups_count_the_experiments_and_say_who_is_missing() {
    let mut answers = lncap_blot();
    answers.groups = vec![
        DesignGroup::new("Starved", 1),
        DesignGroup::new("EGF", 2),
        DesignGroup::new("Wort", 2),
    ];
    let advice = advise(&answers);
    assert!(
        advice
            .summary
            .contains("2 experiments, every group on the gel"),
        "{}",
        advice.summary
    );
    assert!(rules_of(&answers).contains(&"wb-experiments-few".to_string()));
    let layout = advice.layout.as_ref().unwrap();
    assert!(
        texts(layout).contains(&"Each of the 2 experiments has its groups together on the gel; Starved is in 1 of them."),
        "{:?}",
        texts(layout)
    );
    answers.groups = vec![DesignGroup::new("Veh", 1), DesignGroup::new("R1881", 1)];
    assert!(
        advise(&answers)
            .summary
            .contains("1 experiment, every group")
    );
}

/// The real run's PDF: a row of blanks is named by its kind, so its cells
/// hold only the gene and fit the printed column.
#[test]
fn the_printed_plate_names_its_blank_rows() {
    let answers = lncap_qpcr();
    let advice = advise(&answers);
    let qmd = bench::plate_layout_qmd(
        "LNCaP",
        "2026-12-09",
        &answers,
        advice.layout.as_ref().unwrap(),
    );
    assert!(
        qmd.contains("| G · NTC | KLK3 | KLK3 | KLK3 | TMPRSS2 | TMPRSS2 | TMPRSS2 |"),
        "{qmd}"
    );
    assert!(qmd.contains("| H · No-RT | KLK3 |"), "{qmd}");
    assert!(!qmd.contains("NTC TMPRSS2"));
}

/// Phase 5's real run: in Everything in one folder the sheet said to
/// install Quarto, on a Mac that had it; Sandhill looks only in its own R.
#[test]
fn no_pdf_says_where_quarto_is_looked_for() {
    assert!(no_pdf(None, true).contains("Sandhill’s own R has no Quarto"));
    assert!(no_pdf(None, true).contains("Plots and reports kit"));
    assert!(no_pdf(None, false).contains("install Quarto from https://quarto.org"));
    assert!(no_pdf(Some((1, 3)), true).contains("this Quarto is 1.3"));
}

#[path = "chip_tests.rs"]
mod chip_tests;
