//! The drawings' made-up human study: PSA in the medium of LNCaP cells
//! given Vehicle, R1881, or R1881 with enzalutamide, in five
//! experiments, and its result as `stats.R` returns it (checked against
//! it in `crates/daemon/tests/compare_groups_r.rs`). The pages' tests and
//! the check aid's pictures (`quick measure-result`) use it.

use sandhill_proto::QuickResult;
use serde_json::json;

/// The table, as Excel copies it.
pub const PSA: &str = "\tVehicle\tR1881\tR1881 + Enza\r\n\
Exp 1\t5.2\t39.0\t12.4\r\n\
Exp 2\t2.3\t17.8\t5.9\r\n\
Exp 3\t3.3\t30.3\t9.0\r\n\
Exp 4\t3.1\t22.9\t10.0\r\n\
Exp 5\t4.4\t30.2\t10.1\r\n";

/// Its result, as `stats.R` returns it to the app.
pub fn psa_reply() -> QuickResult {
    QuickResult {
        sentence: Some("R1881 is 24.4 ng/mL above Vehicle (95% interval 17.9 to 30.9, p < 0.0001). R1881 + Enza is 5.82 ng/mL above Vehicle (95% interval −0.69 to 12.3, p = 0.08): by this test it cannot be told from Vehicle.".into()),
        facts: json!({
            "can_test": true,
            "why": "",
            "test": "ANOVA with the experiment as a block, then Dunnett's test",
            "overall": "Among the 3 groups: F(2, 8) = 54.6, p < 0.0001.",
            "comparisons": [
                {"comparison": "R1881 - Vehicle", "group": "R1881", "against": "Vehicle",
                 "estimate": 24.38, "ci_low": 17.9, "ci_high": 30.9, "p": 1.2e-5,
                 "p_adjusted": 1.585e-5, "test": "t", "correction": "dunnett"},
                {"comparison": "R1881 + Enza - Vehicle", "group": "R1881 + Enza", "against": "Vehicle",
                 "estimate": 5.82, "ci_low": -0.69, "ci_high": 12.3, "p": 0.05,
                 "p_adjusted": 0.07699, "test": "t", "correction": "dunnett"}
            ],
            "checks": [
                {"kind": "spread", "level": "warn", "text": "The groups do not vary alike: R1881's values spread 7.1 times wider than Vehicle's (SD 8.1 against 1.1). 3 groups of 5 that truly vary alike spread more than 3.9 times apart only 1 time in 20, and this test assumes one spread for all."}
            ],
            "spread": {"largest": "R1881", "smallest": "Vehicle", "sd_ratio": 7.08, "sd_limit": 3.93, "alike": false},
            "groups": [
                {"group": "Vehicle", "n": 5, "mean": 3.66, "sd": 1.1415},
                {"group": "R1881", "n": 5, "mean": 28.04, "sd": 8.08},
                {"group": "R1881 + Enza", "n": 5, "mean": 9.48, "sd": 2.36}
            ],
            "left_out_blocks": [],
            "methods": "PSA in the medium was measured in 5 independent experiments, each with every group. Values were compared as measured. Groups were compared with Vehicle by ANOVA with the experiment as a block, then Dunnett's test (two-sided; its p-values and intervals worked out exactly, by numerical integration). Figures show every value, the mean and its 95% confidence interval. No value was left out. R 4.6.2; ggplot2 4.0.5; Sandhill 0.1.0."
        }),
        figures: vec![sandhill_proto::GuidedFigure {
            file: "results/figures/psa-elisa-by-group.png".into(),
            label: "PSA in the medium by group".into(),
            plot: None,
            table: None,
        }],
        ..QuickResult::default()
    }
}

/// [`PSA`] with two chosen pairs (`two`), with one (`one`), with one by the
/// Tukey's test that a Guide brings (`tukey`), or each group with Vehicle by
/// the ranks (`ranks`).
pub fn psa_pairs_reply(which: &str) -> QuickResult {
    let replies = include_str!("made_up_replies/psa-pairs.json");
    let replies: serde_json::Value = serde_json::from_str(replies).expect("made-up replies");
    reply_of(&replies[which])
}

/// The approved drawing's table of several measures (`p1b-measures-table`):
/// IL-6, TNF and IL-1β in the medium of THP-1 cells, a human monocyte
/// line, given vehicle, LPS, or LPS with dexamethasone, in four
/// experiments (made up; `tests/fixtures/stats-several-measures.json`).
pub const CYTOKINES: &str = "Experiment\tGroup\tIL-6\tTNF\tIL-1β\nExp 1\tVehicle\t27.6\t5.2\t5.2\nExp 1\tLPS\t2189.7\t389.5\t199.9\nExp 1\tLPS + Dex\t25.2\t148.4\t150.2\nExp 2\tVehicle\t16.6\t19.4\t3.5\nExp 2\tLPS\t3137.8\t1282.2\t119.5\nExp 2\tLPS + Dex\t28\t251.1\t219\nExp 3\tVehicle\t36.4\t23.3\t5.2\nExp 3\tLPS\t4188.6\t781.2\t159.6\nExp 3\tLPS + Dex\t45.7\t677.1\t63\nExp 4\tVehicle\t20.9\t35.2\t10.5\nExp 4\tLPS\t1951.1\t856\t74\nExp 4\tLPS + Dex\t23.2\t259.9\t133\n";

/// Its result as `stats.R` returns it, with the known answers' numbers.
pub fn cytokines_reply() -> QuickResult {
    QuickResult {
        sentence: None,
        facts: json!({
            "can_test": true,
            "why": "",
            "test": "For each measure, ANOVA with the experiment as a block, then Dunnett's test; Holm's across the measures",
            "overall": "Among the 3 groups: IL-6 F(2, 6) = 763, p < 0.0001; TNF F(2, 6) = 83.3, p < 0.0001; IL-1β F(2, 6) = 43.9, p = 0.0003.",
            "comparisons": [
                            {
                                            "measure": "IL-6",
                                            "comparison": "LPS - Vehicle",
                                            "group": "LPS",
                                            "against": "Vehicle",
                                            "estimate": 112.6609,
                                            "ci_low": 76.132,
                                            "ci_high": 166.7168,
                                            "p": 7.211172303733804e-08,
                                            "p_adjusted": 7.211172303733804e-08,
                                            "p_across": 4.3267033822402823e-07,
                                            "test": "t",
                                            "correction": "dunnett",
                                            "sentence": "LPS is 113 times Vehicle (95% interval 76.1 to 167, p < 0.0001)."
                            },
                            {
                                            "measure": "IL-6",
                                            "comparison": "LPS + Dex - Vehicle",
                                            "group": "LPS + Dex",
                                            "against": "Vehicle",
                                            "estimate": 1.2104,
                                            "ci_low": 0.8179,
                                            "ci_high": 1.7911,
                                            "p": 0.3402718753386881,
                                            "p_adjusted": 0.3402718753386881,
                                            "p_across": 0.3402718753386881,
                                            "test": "t",
                                            "correction": "dunnett",
                                            "sentence": "LPS + Dex is 1.21 times Vehicle (95% interval 0.818 to 1.79, p = 0.34): by this test it cannot be told from Vehicle."
                            },
                            {
                                            "measure": "TNF",
                                            "comparison": "LPS - Vehicle",
                                            "group": "LPS",
                                            "against": "Vehicle",
                                            "estimate": 44.8228,
                                            "ci_low": 18.677,
                                            "ci_high": 107.5701,
                                            "p": 3.0085440879679126e-05,
                                            "p_adjusted": 3.0085440879679126e-05,
                                            "p_across": 0.00015042720439839563,
                                            "test": "t",
                                            "correction": "dunnett",
                                            "sentence": "LPS is 44.8 times Vehicle (95% interval 18.7 to 108, p = 0.0002)."
                            },
                            {
                                            "measure": "TNF",
                                            "comparison": "LPS + Dex - Vehicle",
                                            "group": "LPS + Dex",
                                            "against": "Vehicle",
                                            "estimate": 16.7787,
                                            "ci_low": 6.9914,
                                            "ci_high": 40.2672,
                                            "p": 0.00016668604893821382,
                                            "p_adjusted": 0.00016668604893821382,
                                            "p_across": 0.0006667441957528553,
                                            "test": "t",
                                            "correction": "dunnett",
                                            "sentence": "LPS + Dex is 16.8 times Vehicle (95% interval 6.99 to 40.3, p = 0.0007)."
                            },
                            {
                                            "measure": "IL-1β",
                                            "comparison": "LPS - Vehicle",
                                            "group": "LPS",
                                            "against": "Vehicle",
                                            "estimate": 23.0832,
                                            "ci_low": 7.6336,
                                            "ci_high": 69.8011,
                                            "p": 0.0003395539302724071,
                                            "p_adjusted": 0.0003395539302724071,
                                            "p_across": 0.0010186617908172213,
                                            "test": "t",
                                            "correction": "dunnett",
                                            "sentence": "LPS is 23.1 times Vehicle (95% interval 7.63 to 69.8, p = 0.001)."
                            },
                            {
                                            "measure": "IL-1β",
                                            "comparison": "LPS + Dex - Vehicle",
                                            "group": "LPS + Dex",
                                            "against": "Vehicle",
                                            "estimate": 22.9488,
                                            "ci_low": 7.5892,
                                            "ci_high": 69.3949,
                                            "p": 0.0003430772337360555,
                                            "p_adjusted": 0.0003430772337360555,
                                            "p_across": 0.0010186617908172213,
                                            "test": "t",
                                            "correction": "dunnett",
                                            "sentence": "LPS + Dex is 22.9 times Vehicle (95% interval 7.59 to 69.4, p = 0.001)."
                            }
            ],
            "checks": [],
            "groups": [
                {"measure": "IL-6", "group": "Vehicle", "n": 4},
                {"measure": "IL-6", "group": "LPS", "n": 4},
                {"measure": "IL-6", "group": "LPS + Dex", "n": 4}
            ],
            "left_out_blocks": [],
            "methods": "IL-6, TNF and IL-1β (In the medium) were measured in 4 independent experiments, each with every group. Values were compared as ratios (log2). Groups were compared with Vehicle by ANOVA with the experiment as a block, then Dunnett's test (two-sided; its p-values and intervals worked out exactly, by numerical integration). Figures show every value, the geometric mean and its 95% confidence interval. No value was left out. R 4.6.2; ggplot2 4.0.5. Each of the 3 measures was compared alike, and the p-values of all 6 comparisons were adjusted across the measures with Holm's method."
        }),
        figures: vec![sandhill_proto::GuidedFigure {
            file: "results/figures/cytokines-by-group.png".into(),
            label: "In the medium by group".into(),
            plot: None,
            table: None,
        }],
        ..QuickResult::default()
    }
}

// ---- Phase 2 (Q1146–Q1153) -----------------------------------------------------

/// The approved drawing's two things varied (`p2-two-way-table`): LNCaP
/// and PC-3 cells (PC-3 has no androgen receptor) under three
/// treatments in 3 experiments, viable cells after 5 days (thousands),
/// made up; the repeats' names in the first row.
pub const VIABLE: &str = "Treatment\tVehicle\tVehicle\tVehicle\tR1881\tR1881\tR1881\tR1881 + Enza\tR1881 + Enza\tR1881 + Enza\nCell line\tExp 1\tExp 2\tExp 3\tExp 1\tExp 2\tExp 3\tExp 1\tExp 2\tExp 3\nLNCaP\t52.2\t56.4\t36.8\t98.1\t127.1\t82.1\t61.4\t73.2\t39.5\nPC-3\t197.7\t265.6\t164.7\t182.9\t270.2\t144.7\t166.7\t248.6\t147.4\n";

/// [`CYTOKINES`] with every pair compared (`every`), or one chosen pair, LPS
/// with LPS + Dex (`chosen`).
pub fn cytokines_pairs_reply(which: &str) -> QuickResult {
    let replies = include_str!("made_up_replies/cytokines-pairs.json");
    let replies: serde_json::Value = serde_json::from_str(replies).expect("made-up replies");
    reply_of(&replies[which])
}

/// The approved drawing's wells (`p2-repeats-question`): an
/// androgen-responsive luciferase, 3 wells in each group of each of 3
/// experiments (thousand light units), made up.
pub const LUCIFERASE: &str = "\tVehicle\tR1881\tR1881 + Enza\nExp 1\t9.8\t104.8\t28.6\nExp 1\t9.1\t126.8\t28.0\nExp 1\t8.7\t135.3\t30.4\nExp 2\t9.1\t97.2\t24.1\nExp 2\t8.8\t84.1\t23.4\nExp 2\t10.1\t111.5\t24.2\nExp 3\t7.0\t82.6\t13.7\nExp 3\t7.9\t92.9\t14.7\nExp 3\t7.8\t97.5\t12.3\n";

/// The approved drawing's same people again (`p2-same-people`): CRP in the
/// blood of 6 people before knee surgery and on days 2 and 7 (mg/L),
/// Person 4's day 7 missing, made up.
pub const CRP: &str = "\tBefore\tDay 2\tDay 7\nPerson 1\t1.9\t97.2\t20.4\nPerson 2\t3.5\t92.9\t15.8\nPerson 3\t3.8\t80.6\t17.7\nPerson 4\t6.7\t308.2\t\nPerson 5\t0.8\t38.7\t6.1\nPerson 6\t4.8\t141.5\t22.7\n";

/// A reply as `stats.R` gave it (`made_up_replies/`, worked out by the
/// engine in R 4.6.2 from the tables above; no figure).
fn engine_reply(json: &str) -> QuickResult {
    reply_of(&serde_json::from_str(json).expect("a made-up reply"))
}

fn reply_of(v: &serde_json::Value) -> QuickResult {
    QuickResult {
        sentence: v["sentence"].as_str().map(String::from),
        facts: v["facts"].clone(),
        ..QuickResult::default()
    }
}

pub fn two_way_reply() -> QuickResult {
    engine_reply(include_str!("made_up_replies/two-way.json"))
}

/// The same table with every pair compared (`every`), or one chosen pair,
/// R1881 with R1881 + Enza (`chosen`); every place with every other
/// (`cells`), or each treatment with Vehicle over both lines (`main`).
pub fn two_way_pairs_reply(which: &str) -> QuickResult {
    let replies = include_str!("made_up_replies/two-way-pairs.json");
    let replies: serde_json::Value = serde_json::from_str(replies).expect("made-up replies");
    reply_of(&replies[which])
}

pub fn wells_reply() -> QuickResult {
    engine_reply(include_str!("made_up_replies/wells.json"))
}

pub fn gap_reply() -> QuickResult {
    engine_reply(include_str!("made_up_replies/gap.json"))
}

/// Phase 3's drawings, made up (`docs/design/ui/stats-graphs/phase3.py`):
/// docetaxel on PC-3 and DU145 (% of untreated), 3 experiments with both
/// cell lines in each, the series over their repeats.
pub const DOCETAXEL: &str = "Cell line\tPC-3\tPC-3\tPC-3\tDU145\tDU145\tDU145\nDocetaxel (nM)\tExp 1\tExp 2\tExp 3\tExp 1\tExp 2\tExp 3\n0.1\t97.5\t102.0\t93.6\t100.4\t98.6\t97.2\n0.3\t95.6\t96.6\t90.1\t99.9\t98.7\t99.7\n1\t78.8\t86.0\t80.8\t94.3\t99.1\t98.3\n3\t53.5\t62.9\t58.7\t95.9\t93.6\t87.9\n10\t28.2\t30.9\t35.3\t78.9\t80.5\t80.7\n30\t21.3\t26.2\t23.0\t60.7\t60.6\t65.6\n100\t22.3\t20.9\t20.8\t32.5\t38.3\t32.2\n300\t19.5\t19.9\t16.4\t18.7\t27.7\t22.1\n";

/// Enzalutamide on LNCaP cells (the first round's `dose-response`): one
/// series, 3 experiments.
pub const ENZA_DOSE: &str = "Enzalutamide (µM)\tExp 1\tExp 2\tExp 3\n0.01\t94.9\t101.3\t103.8\n0.03\t97.2\t94.0\t99.0\n0.1\t99.3\t101.8\t92.6\n0.3\t86.8\t94.8\t93.9\n1\t82.8\t80.6\t76.3\n3\t53.5\t64.9\t53.5\n10\t32.4\t31.0\t36.0\n30\t28.5\t26.5\t27.6\n100\t26.2\t27.8\t29.5\n";

/// HbA1c and mean glucose in 24 people, a person a row.
pub const HBA1C: &str = "Sample\tMean glucose (mmol/L)\tHbA1c (%)\nPerson 1\t5.2\t5.5\nPerson 2\t5.4\t4.9\nPerson 3\t5.6\t4.7\nPerson 4\t5.8\t5.0\nPerson 5\t5.9\t5.0\nPerson 6\t6.0\t5.6\nPerson 7\t6.3\t5.8\nPerson 8\t6.9\t5.7\nPerson 9\t8.2\t7.0\nPerson 10\t8.7\t7.7\nPerson 11\t9.2\t7.8\nPerson 12\t9.5\t7.0\nPerson 13\t9.6\t7.8\nPerson 14\t9.7\t7.6\nPerson 15\t10.1\t7.9\nPerson 16\t10.7\t8.2\nPerson 17\t10.9\t8.0\nPerson 18\t11.2\t8.3\nPerson 19\t11.4\t8.9\nPerson 20\t12.8\t9.1\nPerson 21\t13.2\t10.0\nPerson 22\t13.2\t10.5\nPerson 23\t14.2\t11.5\nPerson 24\t14.7\t10.4\n";

/// An IL-6 ELISA: 8 standards and a blank in duplicate wells, 8
/// patients' sera (diluted 2 times) without an X.
pub const IL6_ELISA: &str = "Sample\tIL-6 (pg/mL)\tWell 1\tWell 2\nStandard 1\t400\t2.169\t2.140\nStandard 2\t200\t1.527\t1.629\nStandard 3\t100\t1.049\t1.051\nStandard 4\t50\t0.623\t0.651\nStandard 5\t25\t0.363\t0.367\nStandard 6\t12.5\t0.201\t0.200\nStandard 7\t6.25\t0.121\t0.124\nStandard 8\t3.125\t0.078\t0.090\nBlank\t0\t0.048\t0.048\nPatient 1\t\t0.164\t0.158\nPatient 2\t\t0.309\t0.314\nPatient 3\t\t0.068\t0.076\nPatient 4\t\t0.764\t0.776\nPatient 5\t\t0.099\t0.101\nPatient 6\t\t1.303\t1.215\nPatient 7\t\t2.384\t2.453\nPatient 8\t\t0.464\t0.409\n";

/// The same with a blank that reads as high as the two lowest standards.
pub const HIGH_BLANK: &str = "Sample\tIL-6 (pg/mL)\tWell 1\tWell 2\nStandard 1\t400\t2.169\t2.140\nStandard 2\t200\t1.527\t1.629\nStandard 3\t100\t1.049\t1.051\nStandard 4\t50\t0.623\t0.651\nStandard 5\t25\t0.363\t0.367\nStandard 6\t12.5\t0.201\t0.200\nStandard 7\t6.25\t0.121\t0.124\nStandard 8\t3.125\t0.078\t0.090\nBlank\t0\t0.118\t0.124\nPatient 1\t\t0.164\t0.158\nPatient 2\t\t0.309\t0.314\nPatient 3\t\t0.068\t0.076\nPatient 4\t\t0.764\t0.776\nPatient 5\t\t0.099\t0.101\nPatient 6\t\t1.303\t1.215\nPatient 7\t\t2.384\t2.453\nPatient 8\t\t0.464\t0.409\n";

/// An ELISA whose standards hardly rise, a protein assay on a line whose
/// standards are scatter alone, 4 standards in one well each, and those with
/// each reading typed twice: what the engine gave on them is
/// [`standard_curves_reply`]'s.
pub const FLAT_ELISA: &str = "Sample\tIL-6 (pg/mL)\tWell 1\tWell 2\nStandard 1\t400\t0.134\t0.147\nStandard 2\t200\t0.132\t0.129\nStandard 3\t100\t0.127\t0.119\nStandard 4\t50\t0.113\t0.103\nStandard 5\t25\t0.109\t0.111\nStandard 6\t12.5\t0.106\t0.097\nStandard 7\t6.25\t0.103\t0.095\nStandard 8\t3.125\t0.105\t0.102\nBlank\t0\t0.096\t0.098\nPatient 1\t\t0.105\t0.105\nPatient 2\t\t0.107\t0.106\nPatient 3\t\t0.108\t0.11\nPatient 4\t\t0.116\t0.116\nPatient 5\t\t0.133\t0.129\nPatient 6\t\t0.136\t0.131\n";
pub const FLAT_BCA: &str = "Sample\tBSA (µg/mL)\tWell 1\tWell 2\nStandard 1\t200\t0.094\t0.100\nStandard 2\t150\t0.098\t0.101\nStandard 3\t100\t0.102\t0.107\nStandard 4\t50\t0.093\t0.093\nStandard 5\t25\t0.101\t0.108\nLysate 1\t\t0.096\t0.102\nLysate 2\t\t0.093\t0.101\nLysate 3\t\t0.096\t0.098\n";
pub const FEW_STANDARDS: &str = "Sample\tIL-6 (pg/mL)\tAbsorbance\nStandard 1\t400\t2.169\nStandard 2\t100\t1.049\nStandard 3\t25\t0.363\nStandard 4\t6.25\t0.121\nPatient 1\t\t0.164\nPatient 2\t\t1.303\n";
pub const TYPED_TWICE: &str = "Sample\tIL-6 (pg/mL)\tWell 1\tWell 2\nStandard 1\t400\t2.169\t2.169\nStandard 2\t100\t1.049\t1.049\nStandard 3\t25\t0.363\t0.363\nStandard 4\t6.25\t0.121\t0.121\nPatient 1\t\t0.164\t0.168\nPatient 2\t\t1.303\t1.291\n";

/// IL-6 on beads, read as fluorescence: standards up to 30,800, a blank, and
/// 3 patients with 2, 6 and 150 pg/mL.
pub const IL6_BEADS: &str = "Sample\tIL-6 (pg/mL)\tWell 1\tWell 2\nStandard 1\t2000\t28960\t32670\nStandard 2\t667\t19520\t21860\nStandard 3\t222\t9717\t11110\nStandard 4\t74.1\t3541\t3860\nStandard 5\t24.7\t1203\t1181\nStandard 6\t8.23\t383.8\t354.5\nStandard 7\t2.74\t132.9\t129.9\nStandard 8\t0.914\t61\t63.6\nBlank\t0\t32\t30.5\nPatient 1\t\t95.83\t105.8\nPatient 2\t\t277.3\t290.8\nPatient 3\t\t7390\t7610\n";

/// MYC mRNA after actinomycin D in HeLa cells (% of time 0), 3
/// experiments.
pub const MYC_ACTD: &str = "Minutes after actinomycin D\tExp 1\tExp 2\tExp 3\n0\t100.0\t100.0\t100.0\n15\t61.6\t64.4\t67.1\n30\t41.9\t45.5\t41.3\n45\t28.8\t32.1\t30.0\n60\t20.8\t21.7\t21.3\n90\t10.1\t13.6\t11.8\n120\t7.5\t8.5\t8.1\n";

/// Docetaxel on cells that it doesn't change (made up), [`DOCETAXEL`] with
/// them between its two cell lines, and an mRNA that goes up after actinomycin D:
/// what the engine gave on them is [`no_response_reply`]'s.
pub const NO_EFFECT: &str = "Docetaxel (nM)\tExp 1\tExp 2\tExp 3\n0.1\t96.6\t102.1\t101.8\n0.3\t99.1\t100.0\t99.7\n1\t100.7\t99.1\t99.1\n3\t104.0\t98.5\t97.1\n10\t99.7\t93.7\t96.2\n30\t103.1\t100.6\t101.3\n100\t99.0\t99.0\t101.7\n300\t101.1\t101.3\t94.4\n";
pub const ONE_WITHOUT_EFFECT: &str = "Cell line\tPC-3\tPC-3\tPC-3\tPC-3 TxR\tPC-3 TxR\tPC-3 TxR\tDU145\tDU145\tDU145\nDocetaxel (nM)\tExp 1\tExp 2\tExp 3\tExp 1\tExp 2\tExp 3\tExp 1\tExp 2\tExp 3\n0.1\t97.5\t102.0\t93.6\t96.6\t102.1\t101.8\t100.4\t98.6\t97.2\n0.3\t95.6\t96.6\t90.1\t99.1\t100.0\t99.7\t99.9\t98.7\t99.7\n1\t78.8\t86.0\t80.8\t100.7\t99.1\t99.1\t94.3\t99.1\t98.3\n3\t53.5\t62.9\t58.7\t104.0\t98.5\t97.1\t95.9\t93.6\t87.9\n10\t28.2\t30.9\t35.3\t99.7\t93.7\t96.2\t78.9\t80.5\t80.7\n30\t21.3\t26.2\t23.0\t103.1\t100.6\t101.3\t60.7\t60.6\t65.6\n100\t22.3\t20.9\t20.8\t99.0\t99.0\t101.7\t32.5\t38.3\t32.2\n300\t19.5\t19.9\t16.4\t101.1\t101.3\t94.4\t18.7\t27.7\t22.1\n";
pub const MRNA_UP: &str = "Hours after actinomycin D\tExp 1\tExp 2\tExp 3\n0\t100.0\t100.0\t100.0\n1\t109.2\t106.1\t112.4\n2\t117.8\t111.9\t119.5\n4\t126.0\t119.4\t131.2\n6\t131.7\t125.2\t135.8\n8\t133.9\t126.8\t140.1\n";
/// Estradiol on a receptor that doesn't bind it (made up), alone and between two
/// that do.
pub const NO_BINDING: &str = "Estradiol (nM)\tExp 1\tExp 2\tExp 3\n0.1\t3.9\t7.7\t4.9\n0.2\t7.5\t6.4\t6.5\n0.3\t7.1\t7.7\t5.1\n0.5\t3.4\t7.7\t5.6\n1\t5.5\t9.9\t5.8\n2\t6.6\t1.7\t4.7\n5\t6.8\t7.9\t3.5\n10\t8.0\t8.3\t5.2\n";
pub const ONE_WITHOUT_BINDING: &str = "Receptor\tWT\tWT\tWT\tG521R\tG521R\tG521R\tD351Y\tD351Y\tD351Y\nEstradiol (nM)\tExp 1\tExp 2\tExp 3\tExp 1\tExp 2\tExp 3\tExp 1\tExp 2\tExp 3\n0.1\t39.6\t26.4\t27.6\t3.9\t7.7\t4.9\t8.9\t6.9\t5.2\n0.2\t51.1\t42.4\t46.7\t7.5\t6.4\t6.5\t16.7\t17.7\t15.6\n0.3\t63.4\t55.9\t63.9\t7.1\t7.7\t5.1\t23.6\t18.3\t23.1\n0.5\t74.6\t73.4\t76.0\t3.4\t7.7\t5.6\t37.5\t31.2\t28.9\n1\t95.6\t90.6\t89.9\t5.5\t9.9\t5.8\t45.4\t43.1\t45.9\n2\t106.0\t101.4\t100.3\t6.6\t1.7\t4.7\t59.7\t64.3\t61.7\n5\t112.5\t116.4\t111.9\t6.8\t7.9\t3.5\t77.8\t73.9\t79.7\n10\t116.8\t117.3\t115.7\t8.0\t8.3\t5.2\t84.8\t85.1\t91.9\n";

/// The reply on [`NO_EFFECT`] (`alone`), [`ONE_WITHOUT_EFFECT`] (`beside`),
/// [`MRNA_UP`] (`up`), [`NO_BINDING`] (`level`) or [`ONE_WITHOUT_BINDING`]
/// (`mutant`).
pub fn no_response_reply(which: &str) -> QuickResult {
    let replies = include_str!("made_up_replies/p3-no-response.json");
    let replies: serde_json::Value = serde_json::from_str(replies).expect("made-up replies");
    reply_of(&replies[which])
}

/// mRNAs after actinomycin D (made up): MYC, whose third experiment goes up, and it
/// between two that fall each time.
pub const ONE_GOES_UP: &str = "Hours after actinomycin D\tExp 1\tExp 2\tExp 3\n0\t100.0\t100.0\t100.0\n1\t70.4\t74.8\t110.4\n2\t51.2\t47.9\t109.8\n4\t24.1\t28.6\t113.9\n6\t14.3\t11.7\t115.6\n8\t5.2\t8.1\t113.7\n";
pub const ONE_GOES_UP_AMONG: &str = "Gene\tJUN\tJUN\tJUN\tMYC\tMYC\tMYC\tFOS\tFOS\tFOS\nHours after actinomycin D\tExp 1\tExp 2\tExp 3\tExp 1\tExp 2\tExp 3\tExp 1\tExp 2\tExp 3\n0\t100.0\t100.0\t100.0\t100.0\t100.0\t100.0\t100.0\t100.0\t100.0\n1\t82.4\t80.7\t85.1\t70.4\t74.8\t110.4\t58.2\t61.4\t55.9\n2\t64.8\t68.3\t66.6\t51.2\t47.9\t109.8\t36.1\t33.7\t38.8\n4\t45.1\t41.2\t43.9\t24.1\t28.6\t113.9\t11.9\t15.2\t13.4\n6\t30.2\t27.5\t31.8\t14.3\t11.7\t115.6\t6.3\t4.1\t7.7\n8\t19.8\t22.4\t17.9\t5.2\t8.1\t113.7\t2.8\t3.9\t1.6\n";

/// The reply on [`ONE_GOES_UP`] (`one`) or [`ONE_GOES_UP_AMONG`] (`among`).
pub fn one_goes_up_reply(which: &str) -> QuickResult {
    let replies = include_str!("made_up_replies/p3-one-goes-up.json");
    let replies: serde_json::Value = serde_json::from_str(replies).expect("made-up replies");
    reply_of(&replies[which])
}

/// Estradiol on a receptor that binds it too weakly to level off in these X (made
/// up), alone and beside the wild type.
pub const WEAK_BINDING: &str = "Estradiol (nM)\tExp 1\tExp 2\tExp 3\n0.5\t2.5\t1.9\t2.9\n1\t4.6\t5.1\t4.7\n2\t10.1\t10.1\t7.3\n3\t13.1\t15.1\t10.7\n5\t21.0\t21.3\t17.0\n8\t29.8\t32.2\t26.3\n10\t35.4\t37.2\t31.0\n";
pub const WEAK_BESIDE_WT: &str = "Receptor\tWT\tWT\tWT\tG400V\tG400V\tG400V\nEstradiol (nM)\tExp 1\tExp 2\tExp 3\tExp 1\tExp 2\tExp 3\n0.5\t35.8\t41.3\t38.0\t2.5\t1.9\t2.9\n1\t58.8\t57.5\t57.4\t4.6\t5.1\t4.7\n2\t81.3\t74.7\t82.3\t10.1\t10.1\t7.3\n3\t89.8\t87.0\t91.3\t13.1\t15.1\t10.7\n5\t100.7\t99.5\t98.0\t21.0\t21.3\t17.0\n8\t104.5\t102.4\t108.2\t29.8\t32.2\t26.3\n10\t110.4\t108.8\t105.8\t35.4\t37.2\t31.0\n";

/// The reply on [`WEAK_BINDING`] (`alone`) or [`WEAK_BESIDE_WT`] (`beside`).
pub fn weak_binding_reply(which: &str) -> QuickResult {
    let replies = include_str!("made_up_replies/p3-beyond.json");
    let replies: serde_json::Value = serde_json::from_str(replies).expect("made-up replies");
    reply_of(&replies[which])
}

/// [`DOCETAXEL`] with PC-3's first experiment typed three times, and an ELISA with
/// each sample's reading typed twice.
pub const ONE_COPIED: &str = "Cell line\tPC-3\tPC-3\tPC-3\tDU145\tDU145\tDU145\nDocetaxel (nM)\tExp 1\tExp 2\tExp 3\tExp 1\tExp 2\tExp 3\n0.1\t97.5\t97.5\t97.5\t100.4\t98.6\t97.2\n0.3\t95.6\t95.6\t95.6\t99.9\t98.7\t99.7\n1\t78.8\t78.8\t78.8\t94.3\t99.1\t98.3\n3\t53.5\t53.5\t53.5\t95.9\t93.6\t87.9\n10\t28.2\t28.2\t28.2\t78.9\t80.5\t80.7\n30\t21.3\t21.3\t21.3\t60.7\t60.6\t65.6\n100\t22.3\t22.3\t22.3\t32.5\t38.3\t32.2\n300\t19.5\t19.5\t19.5\t18.7\t27.7\t22.1\n";
pub const SAMPLES_COPIED: &str = "Sample\tIL-6 (pg/mL)\tWell 1\tWell 2\nStandard 1\t400\t2.169\t2.14\nStandard 2\t100\t1.049\t1.051\nStandard 3\t25\t0.363\t0.357\nStandard 4\t6.25\t0.121\t0.128\nPatient 1\t\t0.164\t0.164\nPatient 2\t\t1.303\t1.303\nPatient 3\t\t0.588\t0.588\nPatient 4\t\t0.892\t0.892\n";

/// The reply on [`ONE_COPIED`] (`experiments`) or [`SAMPLES_COPIED`] (`samples`).
pub fn typed_twice_reply(which: &str) -> QuickResult {
    let replies = include_str!("made_up_replies/p3-typed-twice.json");
    let replies: serde_json::Value = serde_json::from_str(replies).expect("made-up replies");
    reply_of(&replies[which])
}

/// [`DOCETAXEL`] upside down: the cells that it killed, so that both curves rise.
pub const DOCETAXEL_KILLED: &str = "Cell line\tPC-3\tPC-3\tPC-3\tDU145\tDU145\tDU145\nDocetaxel (nM)\tExp 1\tExp 2\tExp 3\tExp 1\tExp 2\tExp 3\n0.1\t2.5\t-2.0\t6.4\t-0.4\t1.4\t2.8\n0.3\t4.4\t3.4\t9.9\t0.1\t1.3\t0.3\n1\t21.2\t14.0\t19.2\t5.7\t0.9\t1.7\n3\t46.5\t37.1\t41.3\t4.1\t6.4\t12.1\n10\t71.8\t69.1\t64.7\t21.1\t19.5\t19.3\n30\t78.7\t73.8\t77.0\t39.3\t39.4\t34.4\n100\t77.7\t79.1\t79.2\t67.5\t61.7\t67.8\n300\t80.5\t80.1\t83.6\t81.3\t72.3\t77.9\n";

pub fn docetaxel_killed_reply() -> QuickResult {
    engine_reply(include_str!("made_up_replies/p3-rising.json"))
}

/// Their results, as the engine gave them on these tables.
pub fn docetaxel_reply() -> QuickResult {
    engine_reply(include_str!("made_up_replies/p3-docetaxel.json"))
}

/// The same, with a third cell line (`three`), that one with nothing
/// compared (`none`), or with every number of the two curves compared
/// (`every`).
pub fn curves_reply(which: &str) -> QuickResult {
    let replies = include_str!("made_up_replies/p3-lines.json");
    let replies: serde_json::Value = serde_json::from_str(replies).expect("made-up replies");
    reply_of(&replies[which])
}

/// [`DOCETAXEL`] with 22Rv1 beside it, in the same three experiments.
pub fn three_lines() -> String {
    let more = [
        "22Rv1\t22Rv1\t22Rv1",
        "Exp 1\tExp 2\tExp 3",
        "98.9\t101.2\t96.4",
        "96.1\t97.8\t99.0",
        "84.6\t91.9\t88.2",
        "66.3\t74.8\t64.1",
        "38.5\t47.9\t39.6",
        "25.1\t29.4\t27.3",
        "21.7\t23.5\t20.2",
        "20.4\t18.8\t19.6",
    ];
    let lines = DOCETAXEL.lines().zip(more);
    lines.map(|(a, b)| format!("{a}\t{b}\n")).collect()
}

pub fn enza_dose_reply() -> QuickResult {
    engine_reply(include_str!("made_up_replies/p3-enza-dose.json"))
}

pub fn hba1c_reply() -> QuickResult {
    engine_reply(include_str!("made_up_replies/p3-hba1c.json"))
}

/// The reply on [`FLAT_ELISA`] (`flat`), [`FLAT_BCA`] (`line`),
/// [`FEW_STANDARDS`] (`few`), or [`IL6_BEADS`]: weighted (`beads`), as before
/// (`before`), and with a well that reads 0 (`zero`); or [`HIGH_BLANK`]
/// (`blank`) or [`TYPED_TWICE`] (`copies`).
pub fn standard_curves_reply(which: &str) -> QuickResult {
    let replies = include_str!("made_up_replies/p3-standard-curves.json");
    let replies: serde_json::Value = serde_json::from_str(replies).expect("made-up replies");
    reply_of(&replies[which])
}

pub fn il6_elisa_reply() -> QuickResult {
    engine_reply(include_str!("made_up_replies/p3-il6-elisa.json"))
}

pub fn myc_actd_reply() -> QuickResult {
    engine_reply(include_str!("made_up_replies/p3-myc-actd.json"))
}

// ---- Phase 4 (Q1194–Q1200) -----------------------------------------------------

/// The approved drawing's time to an event (`p4-survival-table`):
/// Freireich's 6-MP trial, 42 people with leukaemia in remission (real,
/// public: MASS's gehan), one row a person, the two arms in turn.
pub const REMISSION: &str = "\tWeeks\tRelapsed\tTreatment\nPatient 1\t6\t1\t6-MP\nPatient 2\t1\t1\tPlacebo\nPatient 3\t6\t1\t6-MP\nPatient 4\t1\t1\tPlacebo\nPatient 5\t6\t1\t6-MP\nPatient 6\t2\t1\tPlacebo\nPatient 7\t6\t0\t6-MP\nPatient 8\t2\t1\tPlacebo\nPatient 9\t7\t1\t6-MP\nPatient 10\t3\t1\tPlacebo\nPatient 11\t9\t0\t6-MP\nPatient 12\t4\t1\tPlacebo\nPatient 13\t10\t1\t6-MP\nPatient 14\t4\t1\tPlacebo\nPatient 15\t10\t0\t6-MP\nPatient 16\t5\t1\tPlacebo\nPatient 17\t11\t0\t6-MP\nPatient 18\t5\t1\tPlacebo\nPatient 19\t13\t1\t6-MP\nPatient 20\t8\t1\tPlacebo\nPatient 21\t16\t1\t6-MP\nPatient 22\t8\t1\tPlacebo\nPatient 23\t17\t0\t6-MP\nPatient 24\t8\t1\tPlacebo\nPatient 25\t19\t0\t6-MP\nPatient 26\t8\t1\tPlacebo\nPatient 27\t20\t0\t6-MP\nPatient 28\t11\t1\tPlacebo\nPatient 29\t22\t1\t6-MP\nPatient 30\t11\t1\tPlacebo\nPatient 31\t23\t1\t6-MP\nPatient 32\t12\t1\tPlacebo\nPatient 33\t25\t0\t6-MP\nPatient 34\t12\t1\tPlacebo\nPatient 35\t32\t0\t6-MP\nPatient 36\t15\t1\tPlacebo\nPatient 37\t32\t0\t6-MP\nPatient 38\t17\t1\tPlacebo\nPatient 39\t34\t0\t6-MP\nPatient 40\t22\t1\tPlacebo\nPatient 41\t35\t0\t6-MP\nPatient 42\t23\t1\tPlacebo\n";

/// The approved drawing's counts (`p4-counts-table`): 30 organoid lines,
/// each from its own patient, by KRAS and response to cetuximab (made up).
pub const CETUXIMAB: &str =
    "\tResponded\tDid not respond\nKRAS wild-type\t11\t5\nKRAS mutant\t2\t12\n";

/// The approved drawing's larger table (`p4-counts-larger`): the same 30
/// lines by tumour stage (made up).
pub const STAGES: &str =
    "\tResponded\tDid not respond\nStage II\t7\t2\nStage III\t5\t6\nStage IV\t1\t9\n";

/// Phase 5's drawings (`p5-*`), made up but for Freireich's trial in its
/// pairs (public): colonies counted after KRAS was knocked down in three
/// human colorectal cancer lines (measurements, or counts?); one organoid
/// line's viability at four doses (X and Y, or groups?); and the trial as
/// it was run, 21 pairs with one person on each treatment.
pub const COLONIES: &str = "Colonies in a well\tsiCtrl\tsiKRAS\tsiKRAS + Cetuximab\nRKO\t182\t64\t71\nLoVo\t143\t58\t49\nLS174T\t126\t52\t60\n";

pub const VIABILITY4: &str = "Cetuximab (µg/mL)\tExp 1\tExp 2\tExp 3\n0\t98.4\t102.1\t99.5\n0.1\t91.2\t95.4\t88.7\n1\t62.5\t70.1\t58.9\n10\t31.8\t40.2\t35.5\n";

pub const REMISSION_PAIRS: &str = "Pair\tWeeks\tRelapsed\tTreatment\n1\t1\t1\tPlacebo\n1\t10\t1\t6-MP\n2\t22\t1\tPlacebo\n2\t7\t1\t6-MP\n3\t3\t1\tPlacebo\n3\t32\t0\t6-MP\n4\t12\t1\tPlacebo\n4\t23\t1\t6-MP\n5\t8\t1\tPlacebo\n5\t22\t1\t6-MP\n6\t17\t1\tPlacebo\n6\t6\t1\t6-MP\n7\t2\t1\tPlacebo\n7\t16\t1\t6-MP\n8\t11\t1\tPlacebo\n8\t34\t0\t6-MP\n9\t8\t1\tPlacebo\n9\t32\t0\t6-MP\n10\t12\t1\tPlacebo\n10\t25\t0\t6-MP\n11\t2\t1\tPlacebo\n11\t11\t0\t6-MP\n12\t5\t1\tPlacebo\n12\t20\t0\t6-MP\n13\t4\t1\tPlacebo\n13\t19\t0\t6-MP\n14\t15\t1\tPlacebo\n14\t6\t1\t6-MP\n15\t8\t1\tPlacebo\n15\t17\t0\t6-MP\n16\t23\t1\tPlacebo\n16\t35\t0\t6-MP\n17\t5\t1\tPlacebo\n17\t6\t1\t6-MP\n18\t11\t1\tPlacebo\n18\t13\t1\t6-MP\n19\t4\t1\tPlacebo\n19\t9\t0\t6-MP\n20\t1\t1\tPlacebo\n20\t6\t0\t6-MP\n21\t8\t1\tPlacebo\n21\t10\t0\t6-MP\n";

/// Their results, as the engine gave them on the app's own requests.
pub fn remission_reply() -> QuickResult {
    engine_reply(include_str!("made_up_replies/p4-remission.json"))
}

pub fn cetuximab_reply() -> QuickResult {
    engine_reply(include_str!("made_up_replies/p4-cetuximab.json"))
}

pub fn stages_reply() -> QuickResult {
    engine_reply(include_str!("made_up_replies/p4-stages.json"))
}

/// A table pasted and answered as its drawing answers it, with the
/// request its figure would be drawn by (`MeasureFacts::drawn`).
pub fn answered(text: &str, name: &str) -> (super::grid::Grid, sandhill_proto::MeasureFacts) {
    use sandhill_proto::{CountIs, Known, NumbersAre, OneRowIs, XyKind, XyRepeat};
    let mut grid = super::grid::Grid::new(3, 5);
    grid.paste(text);
    let mut f = sandhill_proto::MeasureFacts::new(Vec::new(), true, true);
    super::spec::follow(&mut f, &super::grid::Grid::new(3, 5), &grid);
    if let Some(x) = f.xy.as_mut() {
        x.repeat_is = Some(Known::told(match x.kind {
            XyKind::Standard => XyRepeat::Wells,
            _ => XyRepeat::Experiment,
        }));
        f.values_name = Some(Known::told("Viability".into()));
        f.unit = Some("% of untreated".into());
    }
    if let Some(s) = f.survival.as_mut() {
        s.event_value = Some(Known::told("1".into()));
    }
    if f.counts.is_some() {
        f.numbers = Some(Known::told(NumbersAre::Counts));
        f.values_name = Some(Known::told("Organoid lines".into()));
    }
    if let Some(c) = f.counts.as_mut() {
        c.each_is = Some(Known::told(CountIs::Person));
    }
    if f.xy.is_none() && f.survival.is_none() && f.counts.is_none() {
        f.one_row_is = Some(Known::told(OneRowIs::Experiment));
        if f.values_name.is_none() && text == PSA {
            f.values_name = Some(Known::told("PSA in the medium".into()));
            f.unit = Some("ng/mL".into());
        }
    }
    let file = format!("tables/{name}.tsv");
    f.drawn = super::spec::compare_spec(&file, &f, &grid, "0.1.0").map(Box::new);
    (grid, f)
}

/// Phase 5's figure page (`p5-figure-page`, its check): four of the
/// drawings' tables, a figure of each kind, answered and drawn.
pub fn page_tables() -> Vec<sandhill_proto::QuickCardTable> {
    [
        ("psa-elisa", PSA),
        ("docetaxel", DOCETAXEL),
        ("cetuximab", CETUXIMAB),
        ("remission", REMISSION),
    ]
    .into_iter()
    .map(|(name, text)| {
        let (_, facts) = answered(text, name);
        let mut t: sandhill_proto::QuickCardTable = serde_json::from_value(serde_json::json!({
            "name": name,
            "file": format!("tables/{name}.tsv"),
            "kind": {"value": "measurements", "from": "told"}
        }))
        .expect("a card table");
        t.measure = Some(facts);
        t
    })
    .collect()
}

/// The engine's reply on phase 5's page and on Freireich's pairs.
pub fn page_reply() -> QuickResult {
    engine_reply(include_str!("made_up_replies/p5-page.json"))
}

pub fn pairs_reply() -> QuickResult {
    engine_reply(include_str!("made_up_replies/p5-pairs.json"))
}
