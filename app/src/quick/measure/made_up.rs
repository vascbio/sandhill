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
