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
            "methods": "IL-6, TNF and IL-1β (In the medium) were measured in 4 independent experiments, each with every group. Values were compared as ratios (log2). Groups were compared with Vehicle by ANOVA with the experiment as a block, then Dunnett's test (two-sided; its p-values and intervals worked out exactly, by numerical integration). Figures show every value, the mean and its 95% confidence interval. No value was left out. R 4.6.2; ggplot2 4.0.5. Each of the 3 measures was compared alike, and the p-values of all 6 comparisons were adjusted across the measures with Holm's method."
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
    let v: serde_json::Value = serde_json::from_str(json).expect("a made-up reply");
    QuickResult {
        sentence: v["sentence"].as_str().map(String::from),
        facts: v["facts"].clone(),
        ..QuickResult::default()
    }
}

pub fn two_way_reply() -> QuickResult {
    engine_reply(include_str!("made_up_replies/two-way.json"))
}

pub fn wells_reply() -> QuickResult {
    engine_reply(include_str!("made_up_replies/wells.json"))
}

pub fn gap_reply() -> QuickResult {
    engine_reply(include_str!("made_up_replies/gap.json"))
}
