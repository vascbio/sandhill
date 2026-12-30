//! Script and Methods… (`p1-methods`, section 5), in the result's place:
//! the methods paragraph written from what ran, with Copy, and the script
//! that runs it again outside Sandhill, with Copy and Save to Project.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{HazardMethod, MeasureFacts, SurvivalTest};

use super::{Actions, PageData, note, title};
use crate::look;
use crate::quick::guided::reads::view::footer_bar;
use crate::quick::guided::view::{beside_notes, bold, column, t};
use crate::quick::measure::{MeasureUi, Outcome, Panel, spec, words};
use crate::quick::view::{gp, line, small_button};
use crate::welcome::widgets::Kind;

/// The script's file in the project.
pub fn script_file(outcome: &Outcome) -> String {
    format!("scripts/{}-compare.R", spec::stem(&outcome.spec.table))
}

/// The script for a result, dated today.
pub fn script(outcome: &Outcome) -> String {
    // The model that a gap brought in the suggested test's place.
    let gap = (outcome.result.checks.iter()).any(|c| c.kind == "gap_mixed");
    let ran = (gap && outcome.spec.test.is_none()).then_some(outcome.result.test.as_str());
    sandhill_daemon::quick::compare_script::compare_script_ran(
        &outcome.spec,
        &spec::stem(&outcome.spec.table),
        &sandhill_daemon::quick::design::today(),
        ran,
    )
}

fn boxed() -> View {
    let p = gp();
    view()
        .gap(px(look::GAP_6))
        .px(px(look::GAP_8))
        .py(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .max_w(px(820.0))
}

pub(super) fn body(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let head =
        column()
            .gap(px(look::GAP_4))
            .child(title(match d.facts.xy.as_ref().map(|x| x.kind) {
                Some(sandhill_proto::XyKind::Curve) => "Script and methods · Fit a curve",
                Some(sandhill_proto::XyKind::Line) => "Script and methods · Fit a line",
                Some(sandhill_proto::XyKind::Standard) => {
                    "Script and methods · Read off a standard curve"
                }
                None if d.facts.survival.is_some() => "Script and methods · Compare survival",
                None if d.facts.counts.is_some() => "Script and methods · Test the counts",
                None => "Script and methods · Compare groups",
            }));
    let a = a.clone();
    let results = view().child(dynamic(move || {
        let p = gp();
        let outcome = ui.outcome.get()?;
        let methods = words::typographic(&outcome.result.methods);
        let script = script(&outcome);
        let (copy_methods, copy_script, save) = (a.copy.clone(), a.copy.clone(), a.save_script.clone());
        let methods_text = methods.clone();
        let script_text = script.clone();
        Some(
            column()
                .gap(px(look::GAP_8))
                .pt(px(look::GAP_6))
                .child(
                    boxed()
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(look::GAP_6))
                                .child(bold("Methods"))
                                .child(view().flex_1())
                                .child(
                                    small_button("Copy", Kind::Plain, true, move || {
                                        copy_methods(methods_text.clone())
                                    })
                                    .test_id("measure-copy-methods"),
                                ),
                        )
                        .child(
                            t(methods)
                                .text_size(move || px(look::reading()))
                                .test_id("measure-methods-text"),
                        )
                        .child(line(
                            "Written by Sandhill from what ran, never by an AI. It also goes to methods.txt on Export….",
                            p.muted,
                        )),
                )
                .child(
                    boxed()
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(look::GAP_6))
                                .child(bold("Script"))
                                .child(t(script_file(&outcome)).text_color(p.muted))
                                .child(view().flex_1())
                                .child(
                                    small_button("Copy", Kind::Plain, true, move || {
                                        copy_script(script_text.clone())
                                    })
                                    .test_id("measure-copy-script"),
                                )
                                .child(
                                    small_button("Save to Project", Kind::Plain, true, move || {
                                        save()
                                    })
                                    .test_id("measure-save-script"),
                                ),
                        )
                        .child(
                            view()
                                .px(px(look::GAP_8))
                                .py(px(look::GAP_6))
                                .rounded(px(look::CONTROL_RADIUS))
                                .bg(p.ink(look::ROW_HOVER))
                                .child(
                                    text(script)
                                        .font_family(look::mono_family())
                                        .text_size(move || px(look::code()))
                                        .test_id("measure-script-text"),
                                ),
                        )
                        .child(line(
                            "scripts/sandhill-stats.R is a copy of the code Sandhill ran, saved beside it, so the two cannot drift.",
                            p.muted,
                        )),
                ),
        )
    }));
    let fd = d.clone();
    let about = move || {
        ui.outcome.with(|o| {
            let (needs, references) = about(&fd.facts, o.as_ref()?);
            Some(
                column()
                    .gap(px(look::GAP_8))
                    .child(note("What it needs", needs))
                    .child(note("References", references)),
            )
        })
    };
    let notes = view().child(dynamic(about));
    beside_notes(d.beside, head, results, notes)
}

/// What the script needs in R, and what the result cites: R, what its kind
/// always uses (R's nls for a curve, Fisher's z for a line's correlation),
/// the papers of what only some results use, and the packages.
fn about(facts: &MeasureFacts, outcome: &Outcome) -> (String, String) {
    let r = &outcome.result;
    let kit: Vec<String> = ["nlme", "mvtnorm"]
        .into_iter()
        .filter(|p| r.versions.contains_key(*p))
        .map(String::from)
        .collect();
    let tests = match kit.len() {
        0 => "The tests use R alone".to_string(),
        n => format!(
            "The tests use R and its {} {} (in the Statistics kit)",
            if n == 1 { "package" } else { "packages" },
            words::list(&kit)
        ),
    };
    let (needs, cited) = match facts.xy.as_ref().map(|x| x.kind) {
        Some(sandhill_proto::XyKind::Line) => (
            "R 4.6 or later. The line and the correlation use R alone; the figure needs ggplot2. It runs outside Sandhill and gives the same line.tsv.".to_string(),
            " Fisher RA (1921), On the “probable error” of a coefficient of correlation deduced from a small sample, Metron 1:3–32.".to_string(),
        ),
        Some(kind) => (
            format!(
                "R 4.6 or later. The fits use R alone (its nls); the figure needs ggplot2. It runs outside Sandhill and gives the same {}.",
                if kind == sandhill_proto::XyKind::Standard {
                    "unknowns.tsv"
                } else {
                    "parameters.tsv"
                }
            ),
            " Bates DM, Watts DG (1988), Nonlinear Regression Analysis and Its Applications, Wiley.".to_string(),
        ),
        // Time to an event and counts (phase 4).
        None if facts.survival.is_some() => (
            "R 4.6 or later with its survival package (in the Statistics kit); the figure needs ggplot2. It runs outside Sandhill and gives the same groups.tsv.".to_string(),
            " Kaplan EL, Meier P (1958), Nonparametric estimation from incomplete observations, Journal of the American Statistical Association 53:457–481.".to_string(),
        ),
        None if facts.counts.is_some() => (
            "R 4.6 or later. The tests use R alone; the figure needs ggplot2. It runs outside Sandhill and gives the same counts.tsv.".to_string(),
            " Fisher RA (1935), The logic of inductive inference, Journal of the Royal Statistical Society 98:39–82. Wilson EB (1927), Probable inference, the law of succession, and statistical inference, Journal of the American Statistical Association 22:209–212. Newcombe RG (1998), Interval estimation for the difference between independent proportions: comparison of eleven methods, Statistics in Medicine 17:873–890.".to_string(),
        ),
        None => (
            format!("R 4.6 or later. {tests}; the figure needs ggplot2. It runs outside Sandhill and gives the same comparisons.tsv."),
            String::new(),
        ),
    };
    // R's own citation of each package, with the version that ran.
    let packages: String = [
        (
            "survival",
            "Therneau T, A Package for Survival Analysis in R",
        ),
        (
            "nlme",
            "Pinheiro J, Bates D, R Core Team, nlme: Linear and Nonlinear Mixed Effects Models",
        ),
        (
            "mvtnorm",
            "Genz A, Bretz F (2009), Computation of Multivariate Normal and t Probabilities, Springer",
        ),
    ]
    .into_iter()
    .filter_map(|(package, cited)| {
        let version = r.versions.get(package)?;
        Some(format!(" {cited} ({package} {version})."))
    })
    .collect();
    let papers = papers_of(outcome);
    (
        needs,
        format!(
            "R Core Team (2026), R: A Language and Environment for Statistical Computing.{cited}{papers}{packages} Wickham H (2016), ggplot2."
        ),
    )
}

/// The papers of what only some results use, each only where it was used:
/// Dunnett's test, Holm's adjustment (of more than one p: inside a measure
/// or a row, across them, or between curves, survival curves or rows of
/// counts), Benjamini and Hochberg's across ten measures or more, the
/// log-rank test's (whose sums Mantel–Haenszel's hazard ratio is made of),
/// Gehan's and Breslow's for the one of their name, Cox's model, where the
/// result holds a hazard ratio of it, or drLumi's, whose limit a standard
/// curve is held to, the weights of one (Azadeh's), or the line for an effect,
/// where a curve doesn't reach it (Inglese's).
fn papers_of(outcome: &Outcome) -> String {
    let r = &outcome.result;
    let made = &r.comparisons;
    let across = made.iter().filter(|c| c.p_across.is_some()).count() > 1;
    let discoveries = across && outcome.spec.measures.len() >= 10;
    let curves = r.xy.as_ref().map_or(0, |x| {
        x.comparisons.iter().filter(|c| c.p.is_some()).count()
    });
    let survival = r.survival.as_ref().map_or(0, |s| s.pairs.len());
    let counts = r.counts.as_ref().map_or(0, |c| c.pairs.len());
    let holm = words::made_by(made) == Some("holm")
        || (across && !discoveries)
        || [curves, survival, counts].iter().any(|n| *n > 1);
    let arms = r.survival.as_ref().filter(|s| s.p.is_some());
    let known = r.methods.contains("Sanz et al. 2017");
    let weighted = r.methods.contains("Azadeh et al. 2018");
    let effect = r.methods.contains("Inglese et al. (2006)");
    let gehan = arms.is_some_and(|s| s.test == SurvivalTest::Gehan);
    let haenszel = arms.is_some_and(|s| {
        s.hazard == HazardMethod::MantelHaenszel && s.pairs.iter().any(|p| p.hazard_ratio.is_some())
    });
    let mut papers = String::new();
    for (used, paper) in [
        (
            arms.is_some() && !gehan || haenszel,
            " Mantel N (1966), Evaluation of survival data and two new rank order statistics arising in its consideration, Cancer Chemotherapy Reports 50:163–170.",
        ),
        (
            gehan,
            " Gehan EA (1965), A generalized Wilcoxon test for comparing arbitrarily singly-censored samples, Biometrika 52:203–223. Breslow N (1970), A generalized Kruskal–Wallis test for comparing K samples subject to unequal patterns of censorship, Biometrika 57:579–594.",
        ),
        (
            made.iter().any(|c| c.correction == "dunnett"),
            " Dunnett CW (1955), A multiple comparison procedure for comparing several treatments with a control, Journal of the American Statistical Association 50:1096–1121.",
        ),
        (
            holm,
            " Holm S (1979), A simple sequentially rejective multiple test procedure, Scandinavian Journal of Statistics 6:65–70.",
        ),
        (
            discoveries,
            " Benjamini Y, Hochberg Y (1995), Controlling the false discovery rate: a practical and powerful approach to multiple testing, Journal of the Royal Statistical Society B 57:289–300.",
        ),
        (
            r.survival
                .as_ref()
                .is_some_and(|s| s.pairs.iter().any(|p| p.cox.is_some())),
            " Cox DR (1972), Regression models and life-tables, Journal of the Royal Statistical Society B 34:187–220.",
        ),
        (
            weighted,
            " Azadeh M et al. (2018), Calibration curves in quantitative ligand binding assays: recommendations and best practices for preparation, design, and editing of calibration curves, The AAPS Journal 20:22.",
        ),
        (
            effect,
            " Inglese J et al. (2006), Quantitative high-throughput screening: a titration-based approach that efficiently identifies biological activities in large chemical libraries, Proceedings of the National Academy of Sciences USA 103:11473–11478.",
        ),
        (
            known,
            " Sanz H et al. (2017), drLumi: An open-source package to manage data, calibrate, and conduct quality control of multiplex bead-based immunoassays data analysis, PLoS ONE 12:e0187901.",
        ),
    ] {
        if used {
            papers.push_str(paper);
        }
    }
    papers
}

pub(super) fn footer(ui: MeasureUi) -> View {
    let p = gp();
    let escape = ui;
    on_key("escape", move |_| escape.panel.set(Panel::None));
    let saved = ui.saved.get();
    footer_bar(
        Some(("step.done", p.ok)),
        saved.unwrap_or_else(|| "Nothing here changes the result.".into()),
        vec![
            small_button("Done", Kind::Primary, true, move || {
                ui.panel.set(Panel::None)
            })
            .test_id("measure-methods-done"),
        ],
    )
}

#[cfg(test)]
mod tests {
    use sandhill_proto::{Known, QuickResult, RepeatIs, SurvivalResult};

    use super::*;
    use crate::quick::measure::made_up as m;

    /// "What it needs" and the references name every package of R's and
    /// every paper that the result used, and no other.
    #[test]
    fn the_notes_name_what_the_result_used() {
        const ALONE: &str = "The tests use R alone;";
        const NLME: &str = "The tests use R and its package nlme (in the Statistics kit);";
        const BOTH: &str =
            "The tests use R and its packages nlme and mvtnorm (in the Statistics kit);";
        const SURVIVAL: &str = "with its survival package (in the Statistics kit);";
        let versions = |mut r: QuickResult, more: &[&str]| {
            for p in more {
                r.facts["versions"][*p] = "1.2.3".into();
            }
            r
        };
        let arms = |change: fn(&mut SurvivalResult)| {
            let mut r = versions(m::remission_reply(), &["survival"]);
            let mut s: SurvivalResult =
                serde_json::from_value(r.facts["survival"].clone()).unwrap();
            change(&mut s);
            r.facts["survival"] = serde_json::to_value(s).expect("a result");
            r
        };
        let papers = [
            "Dunnett CW (1955)",
            "Mantel N (1966)",
            "Gehan EA (1965)",
            "Breslow N (1970)",
            "Cox DR (1972)",
            "Therneau T, A Package for Survival Analysis in R (survival 1.2.3).",
            "R Core Team, nlme: Linear and Nonlinear Mixed Effects Models (nlme ",
            "Genz A, Bretz F (2009), Computation of Multivariate Normal and t Probabilities, Springer (mvtnorm 1.2.3).",
            "Sanz H et al. (2017), drLumi",
        ];
        const FITS: &str = "The fits use R alone (its nls);";
        for (what, text, reply, needs, cited) in [
            ("no gap", m::VIABLE, m::two_way_reply(), ALONE, "100000000"),
            ("a gap", m::CRP, m::gap_reply(), NLME, "100000100"),
            (
                "one that Dunnett’s needs more for",
                m::CRP,
                versions(m::gap_reply(), &["mvtnorm"]),
                BOTH,
                "100000110",
            ),
            (
                "several measures, one with a gap",
                m::CYTOKINES,
                versions(m::cytokines_reply(), &["nlme"]),
                NLME,
                "100000100",
            ),
            (
                "two arms",
                m::REMISSION,
                arms(|_| ()),
                SURVIVAL,
                "010011000",
            ),
            (
                "Gehan’s test",
                m::REMISSION,
                arms(|s| s.test = SurvivalTest::Gehan),
                SURVIVAL,
                "001111000",
            ),
            (
                "Gehan’s with Mantel–Haenszel’s ratio",
                m::REMISSION,
                arms(|s| {
                    (s.test, s.hazard) = (SurvivalTest::Gehan, HazardMethod::MantelHaenszel);
                    s.pairs[0].cox = None;
                }),
                SURVIVAL,
                "011101000",
            ),
            (
                "one curve",
                m::REMISSION,
                arms(|s| {
                    (s.p, s.statistic) = (None, None);
                    s.pairs.clear();
                }),
                SURVIVAL,
                "000001000",
            ),
            (
                "an ELISA",
                m::IL6_ELISA,
                m::il6_elisa_reply(),
                FITS,
                "000000001",
            ),
            (
                "standards that tell nothing",
                m::FLAT_ELISA,
                m::standard_curves_reply("flat"),
                FITS,
                "000000001",
            ),
            (
                "too few standards",
                m::FEW_STANDARDS,
                m::standard_curves_reply("few"),
                FITS,
                "000000000",
            ),
        ] {
            let (grid, mut facts) = m::answered(text, "made-up");
            if let Some(t) = facts.two_way.as_mut() {
                t.repeat_is = Some(Known::told(RepeatIs::Experiment));
            }
            let spec = spec::compare_spec("tables/made-up.tsv", &facts, &grid, "0.1.0");
            let read = (facts.clone(), grid);
            let outcome = Outcome::from_reply(spec.expect(what), read, 1, &reply).unwrap();
            let (said, references) = about(&facts, &outcome);
            assert!(said.contains(needs), "{what}: {said}");
            let found: String = papers
                .iter()
                .map(|p| if references.contains(p) { '1' } else { '0' })
                .collect();
            assert_eq!(found, cited, "{what}: {references}");
        }
    }
}
