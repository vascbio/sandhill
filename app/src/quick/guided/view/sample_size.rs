//! Prospective two-group and paired planning (Q1831, Q1832).
mod bench;
use super::*;
use crate::look::FieldLook as _;
use serde_json::{Value, json};

fn draft(step: &GuidedStep) -> Value {
    if step.facts["draft"].is_object() {
        return step.facts["draft"].clone();
    }
    if let Some(QuickRequest::SampleSize { plan }) = step.requests.first() {
        return plan.clone();
    }
    json!({"design":"independent","power":"80","alpha":"5","fixed":"12","spread":"sd","purpose":"","unit":"","outcome":"","source":"","pilot":"","pilot_n":"","loss":"","delta":"","sd":""})
}

fn family(a: &Value) -> bool {
    matches!(a["design"].as_str(), Some("groups" | "factor"))
}

fn endpoint(a: &Value) -> bool {
    matches!(a["design"].as_str(), Some("binary" | "time"))
}

// Keep field IDs stable when a saved plan changes its measurement count.
const MEASURES: [[&str; 6]; 4] = [
    ["name1", "day1", "diff1", "spread1", "fail1", "use1"],
    ["name2", "day2", "diff2", "spread2", "fail2", "use2"],
    ["name3", "day3", "diff3", "spread3", "fail3", "use3"],
    ["name4", "day4", "diff4", "spread4", "fail4", "use4"],
];

fn measures(a: &Value) -> &'static [[&'static str; 6]] {
    &MEASURES[..match a["count"].as_str() {
        Some("3") => 3,
        Some("4") => 4,
        _ => 2,
    }]
}

fn allowed(a: &Value) -> bool {
    if a["import_error"].as_str().is_some_and(|v| !v.is_empty()) {
        return false;
    }
    if bench::assay(a) {
        return a["purpose"] == "next"
            && matches!(
                a["unit"].as_str(),
                Some("animal" | "patient" | "experiment")
            )
            && a["confirm"] == "samples"
            && a["mode"] != "fixed";
    }
    if a["design"] == "batch"
        && a["goal"] == "all"
        && bench::ATTACH
            .iter()
            .take(measures(a).len())
            .any(|k| a[*k].is_object())
    {
        return false;
    }
    a["purpose"] == "next"
        && (a["unit"] == "animal"
            || family(a) && matches!(a["unit"].as_str(), Some("cage" | "litter")))
        && a["batch"] != "confounded"
        && (!endpoint(a) || matches!(a["cause"].as_str(), Some("death" | "other")))
        && (a["design"] != "visits"
            || matches!(a["gaps"].as_str(), Some("none" | "single" | "drop")))
        && (a["design"] != "batch"
            || measures(a)
                .iter()
                .all(|row| matches!(a[row[5]].as_str(), Some("share" | "separate"))))
        && (a["design"] != "time" || a["hazards"] == "constant")
}

fn change(step: &mut GuidedStep, key: &str, value: &str) {
    let mut plan = draft(step);
    if plan[key] == value {
        return;
    }
    let old_design = plan["design"].clone();
    plan[key] = json!(value);
    if key == "gaps" {
        plan["miss"] = json!("");
    }
    if key == "focus" {
        plan["key_day"] = json!("");
    }
    if key == "goal" && plan["design"] == "batch" {
        plan["rho"] = json!("");
    }
    if key == "design" || key == "reset_pilot" {
        for k in bench::ATTACH.into_iter().chain([
            "imported",
            "import_error",
            "notes",
            "levels",
            "block_kind",
            "pair_unit",
            "confirm",
            "fold",
            "rho",
            "reset_pilot",
        ]) {
            plan[k] = json!("");
        }
        if bench::assay(&plan) {
            plan["unit"] = json!("");
            plan["mode"] = json!("automatic");
            plan["across"] = json!("holm");
            plan["pairs"] = json!("");
        }
    }
    if key == "unit" && bench::assay(&plan) {
        plan["confirm"] = json!("");
    }
    if bench::ATTACH.contains(&key) {
        plan["import_error"] = json!("");
    }
    if key == "design" || key == "reset_pilot" || (key == "spread" && !bench::assay(&plan)) {
        for k in ["sd", "pilot", "pilot_n", "source"] {
            plan[k] = json!("");
        }
    }
    if key == "design" {
        if endpoint(&plan)
            || !plan["cause"].is_null() && plan["cause"] != ""
            || matches!(old_design.as_str(), Some("visits" | "batch"))
            || matches!(value, "visits" | "batch")
        {
            plan["outcome"] = json!("");
        }
        if matches!(value, "visits" | "batch") {
            for id in MEASURES.iter().flatten() {
                plan[*id] = json!("");
            }
            for key in ["first", "second", "key_day", "rho", "miss", "gaps"] {
                plan[key] = json!("");
            }
            plan["focus"] = json!("pace");
            plan["count"] = json!("2");
        }
        plan["spread"] = if bench::assay(&plan) {
            json!("estimate")
        } else {
            json!("sd")
        };
        for (k, v) in [
            (
                "comparison",
                if value == "factor" {
                    "interaction"
                } else {
                    "control"
                },
            ),
            ("sham", "equal"),
            ("goal", "each"),
            ("batch", "schedule"),
            ("sex", "pooled"),
            ("row_kind", "custom"),
            ("means", ""),
            ("loss", ""),
            ("rows", "WT, KO"),
            ("cols", "Sham, Surgery"),
            ("names", ""),
            ("pairs", ""),
            ("capacity", ""),
            ("cluster", ""),
            ("cause", ""),
            ("rates", ""),
            ("days", ""),
            ("step", "1"),
            ("origin", ""),
            ("hazards", ""),
        ] {
            plan[k] = json!(v);
        }
        if plan["unit"] != "animal" {
            plan["unit"] = json!("");
        }
    }
    if key == "row_kind" {
        plan["rows"] = json!(if value == "sex_rows" {
            "Female, Male"
        } else {
            "WT, KO"
        });
        plan["sex"] = json!("pooled");
        plan["means"] = json!("");
    }
    if key == "comparison" {
        plan["sham"] = json!("equal");
        plan["goal"] = json!("each");
    }
    if key == "names" && value.split(',').count() == 2 && plan["sham"] == "half" {
        plan["sham"] = json!("equal");
    }
    if key == "batch" {
        plan["loss"] = json!("");
        plan["sham"] = json!("equal");
    }
    if key == "unit" && family(&plan) {
        for k in ["sd", "source", "cluster", "loss", "fixed"] {
            plan[k] = json!("");
        }
    }
    if key == "purpose" {
        plan["delta"] = json!("");
        plan["means"] = json!("");
    }
    if step.sentence.is_some() || step.status == GuidedStatus::Done {
        step.status = GuidedStatus::OutOfDate;
    }
    step.facts["draft"] = plan;
}

fn edit(wb: &Workbench, key: &str, value: &str) {
    wb.guided_update(|a| {
        if let Some(step) = a.steps.first_mut() {
            change(step, key, value)
        }
    });
}

pub(super) fn run(s: &Shown, step: &GuidedStep, blocked: bool) -> View {
    let plan = draft(step);
    let wb = s.wb.clone();
    small_button(
        "Calculate",
        Kind::Primary,
        !blocked && allowed(&plan),
        move || {
            wb.guided_carry(
                Some(GuidedStepId::Quality),
                "Calculating sample size…",
                vec![QuickRequest::SampleSize { plan: plan.clone() }],
            );
        },
    )
    .test_id("guided-run")
}

pub(super) fn body(s: &Shown, step: &GuidedStep) -> View {
    let a = draft(step);
    let busy = s.busy();
    let input = |key: &'static str, label: &str, hint: &str| {
        let wb = s.wb.clone();
        let multiline = key == "pilot";
        let field = nsh_core::element::input()
            .multiline(multiline)
            .value(a[key].as_str().unwrap_or_default().to_owned())
            .on_change(move |v: &str| edit(&wb, key, v))
            .auto_correct(false)
            .placeholder(hint.to_string())
            .label(label.to_string())
            .test_id(&format!("size-{key}"))
            .field_look()
            .h(move || px(look::control_card() * if multiline { 3.0 } else { 1.0 }))
            .px(px(look::GAP_8))
            .text_size(move || px(look::small()))
            .disabled(busy)
            .flex_1();
        row().child(t(label).w(px(GUIDE_FORM_FIELD))).child(field)
    };
    let options = |key: &'static str, values: &[(&'static str, &str)]| {
        let mut r = row();
        for &(value, label) in values {
            let wb = s.wb.clone();
            r = r.child(
                crate::quick::view::pill(label, a[key] == value, move || edit(&wb, key, value))
                    .disabled(busy)
                    .test_id(&if key.starts_with("use") {
                        format!("size-{key}-{value}")
                    } else {
                        format!("size-{value}")
                    }),
            );
        }
        r
    };
    let mut page = column()
        .gap(px(look::GAP_12))
        .child(step_title(s, step.id))
        .child(options(
            "purpose",
            &[
                ("next", "Plan a new study"),
                ("observed", "Explain a completed study"),
            ],
        ));
    if s.q.not_ready {
        page = page.child(prose("Set up R in R and Python to calculate sample size."));
    }
    if a["purpose"] == "observed" {
        return page.child(prose("Report the observed difference and its confidence interval. Power calculated from the same result adds no evidence. For a new study, choose a meaningful difference in advance."));
    }
    page = page
        .child(options(
            "design",
            &[
                ("independent", "Two independent groups"),
                ("before", "Before and after"),
                ("pairs", "Matched animals"),
            ],
        ))
        .child(options(
            "design",
            &[
                ("groups", "Groups and surgery days"),
                ("factor", "Two factors"),
            ],
        ))
        .child(options(
            "design",
            &[
                ("binary", "Yes or no by a set day"),
                ("time", "Time to an event"),
            ],
        ))
        .child(options(
            "design",
            &[
                ("visits", "Several visits per animal"),
                ("batch", "Several measurements on one batch"),
            ],
        ));
    page = page.child(options(
        "design",
        &[("qpcr", "RT-qPCR"), ("blot", "Western blot")],
    ));
    let assay = bench::assay(&a);
    if assay {
        page=page.child(bold("What is one independent sample?"))
            .child(options("unit",&[("animal","Animal"),("patient","Patient"),("experiment","Independent experiment"),("well","Well or lane")]))
            .child(prose("Three wells from one sample count as one. Two lanes from that sample still count as one."));
        if a["unit"] == "well" {
            return page.child(prose(
                "Combine technical repeats in the original analysis first.",
            ));
        }
    } else {
        page = page
            .child(bold("What counts as one observation?"))
            .child(options(
                "unit",
                &[
                    ("animal", "One animal"),
                    ("well", "A section, well or reading"),
                ],
            ));
    }
    if family(&a) {
        page = page.child(options(
            "unit",
            &[
                ("cage", "One cage mean"),
                ("litter", "One litter mean"),
                ("clustered", "Related animals across groups"),
            ],
        ));
        if a["unit"] == "clustered" {
            return page.child(prose("These animals share a cage or litter across treatments. Compare groups needs a matching correlation model before we can give a count."));
        }
    }
    if a["unit"] == "well" {
        return page.child(prose("Combine technical repeats within each animal first. Three sections from one animal still count as one animal."));
    }
    if a["purpose"] != "next" || a["unit"] == "" {
        return page.child(prose("Confirm the study and independent unit first."));
    }
    let multi = family(&a);
    let event = endpoint(&a);
    let time = a["design"] == "time";
    let visits = a["design"] == "visits";
    let batch = a["design"] == "batch";
    let joint = batch && a["goal"] == "all";
    if let Some(message) = a["import_error"].as_str().filter(|m| !m.is_empty()) {
        page = page
            .child(line(message.to_string(), gp().err))
            .child(options("import_error", &[("", "Dismiss")]));
    }
    let paired = if assay {
        a["mode"] == "paired"
    } else {
        !visits && !batch && !event && !multi && a["design"] != "independent"
    };
    if assay {
        let blot = a["design"] == "blot";
        let get = |key: &str| a[key].as_str().unwrap_or_default();
        page = page.child(bench::choose(s, "pilot"));
        if a["imported"] == true {
            page = page
                .child(prose(format!(
                    "Read-only snapshot from {}. Test: {}. Across targets: {}. Pairs: {}.",
                    get("source"),
                    get("mode"),
                    get("across"),
                    if get("pairs").is_empty() {
                        "each against the first"
                    } else {
                        get("pairs")
                    }
                )))
                .child(options(
                    "reset_pilot",
                    &[("paste", "Use a pasted table instead")],
                ));
            if !get("notes").is_empty() {
                page = page.child(prose(get("notes").to_owned()));
            }
        } else {
            page=page.child(prose("Or paste a tab-separated table with headers sample, group, target and relative_log2. Use relative for positive linear values. Include block for pairs or blocks. Use distinct sample IDs."))
            .child(input("pilot","Sample rows","One normalised value per sample and target"))
            .child(options("mode",&[("automatic","Automatic"),("paired","Paired"),("blocked","Blocked")]));
            if blot {
                page = page.child(prose(
                    "Fixed point uses a shared reference. Its one-sample test is not supported.",
                ));
            }
            page = page.child(options(
                "across",
                &[
                    ("holm", "Holm across comparisons"),
                    ("none", "No extra adjustment"),
                ],
            ));
        }
        let (g, t) = bench::order(&a);
        if g.len() >= 2 {
            page = page.child(prose(format!(
                "Groups in order: {}. Targets: {}.",
                g.join(", "),
                t.join(", ")
            )));
            if g.len() > 2 && a["imported"] != true {
                page = page.child(input(
                    "pairs",
                    "Pairs",
                    "Blank for Dunnett vs first, or 1-2, 2-3 for Tukey",
                ));
            }
        }
        page = page.child(options(
            "confirm",
            &[
                ("samples", "These are independent samples"),
                ("technical", "Technical repeats"),
            ],
        ));
        if a["confirm"] == "technical" {
            return page.child(prose("Use one value per independent sample and target."));
        }
        if paired {
            page = page
                .child(bold("Where does each pair come from?"))
                .child(options(
                    "pair_unit",
                    &[
                        ("same", "One unit measured twice"),
                        ("different", "Two matched units"),
                    ],
                ));
        } else if a["mode"] == "blocked" {
            page = page.child(prose(
                "Every block needs every group. Allow for loss before arranging complete blocks.",
            ));
            if blot {
                page = page.child(input(
                    "capacity",
                    if a["block_kind"] == "experiment" {
                        "Per group/experiment"
                    } else {
                        "Per group/membrane"
                    },
                    "Independent samples, equal across groups",
                ));
            } else {
                page=page.child(prose("Use at least three groups, one sample per group per experiment. For two groups choose Welch or paired."));
            }
        }
        page=page.child(prose("SD measures how much normalised log2 values vary. A few samples give an uncertain SD. Try the upper limit too."))
        .child(options("spread",&[("estimate","Pilot SD"),("upper","95% upper limit")]))
        .child(prose("What change matters in a new study? For each target, give each later group’s fold relative to the first. Use 2 for double or 0.5 for half."))
        .child(input("fold","Fold change","In target order, separated by commas"));
        if t.len() > 1 && a["across"] == "holm" {
            page = page.child(input(
                "rho",
                "Target correlation",
                "Within groups, 0 to below 1, same for all targets",
            ));
        }
    } else if visits {
        page=page.child(prose("Two independent groups, with the same animals followed over time. For one group measured twice, choose Before and after."))
          .child(input("outcome","Measurement","What will you measure, and in which units?"))
          .child(input("days","Days","Two to eight days, e.g. 0, 7, 14"))
          .child(input("first","Group 1 means","One expected mean per day"))
          .child(input("second","Group 2 means","Use the same day order"))
          .child(bold("Which difference matters?"))
          .child(options("focus",&[("pace","Different recovery paths"),("day","One day matters most")]));
        if a["focus"] == "day" {
            page = page
                .child(input("key_day", "Main day", "Choose a day listed above"))
                .child(prose(
                    "Compare groups on this day, with Holm correction across all measured days.",
                ));
        } else {
            page = page.child(prose(
                "Do the groups change differently over time? A steady gap alone does not count.",
            ));
        }
        page=page.child(prose("SD describes how much animals vary within a group on a single day. Use a common SD and a similar correlation between any two days."))
        .child(input("sd","SD","Within each group and day"))
        .child(prose("If one animal starts above its group average, does it tend to stay above it? Estimate the correlation from paired visits in a pilot. Try several plans if unsure."))
        .child(input("rho","Correlation","0 for no link, closer to 1 for a stronger link"))
        .child(bold("Could later visits be missing?"))
        .child(options("gaps",&[("none","Complete visits"),("single","Occasional gaps"),("drop","Leaves follow-up")]))
        .child(options("gaps",&[("related","Death or illness affects follow-up")]));
        if a["gaps"] == "related" {
            return page.child(prose("When health affects who returns, treating missing readings as random can bias the comparison. Plan the event and follow-up together before choosing a count."));
        }
        if matches!(a["gaps"].as_str(), Some("single" | "drop")) {
            page=page.child(input("miss",if a["gaps"]=="drop"{"Withdrawal (%)"}else{"Missed visit (%)"},"Chance at each later visit among those still followed"))
            .child(prose("Keep the first reading. Gaps must be unrelated to the outcome. Fitting a mixed model to each simulated study may take several minutes."));
        }
    } else if batch {
        page=page.child(prose("Two independent groups. Each measurement gives one number per animal. SD describes the spread within a group. Enter signed differences as group 2 minus group 1."))
        .child(options("count",&[("2","Two measurements"),("3","Three"),("4","Four")]))
        .child(bold("What should reach the target power?"))
        .child(options("goal",&[("each","Each on its own"),("all","All in the same study")]));
        if joint {
            page=page.child(prose("Every test must detect its difference. Use a single shared batch. How closely do measurements on the same animal vary together within a group?"))
              .child(input("rho","Correlation","Common correlation from 0 to less than 1"));
        } else {
            page=page.child(prose("The largest requirement in each batch sets its size. This does not guarantee detecting all differences together."));
        }
        page=page.child(prose("Share tissue only if there is enough for both measurements. Different collection days and incompatible samples need separate batches."));
        for (i, &[name, day, diff, sd, fail, tissue]) in measures(&a).iter().enumerate() {
            page = page.child(bold(format!("Measurement {}", i + 1)));
            let key = bench::ATTACH[i];
            let attached = &a[key];
            if attached.is_object() {
                page = page
                    .child(prose(format!(
                        "{} · {}×. Recalculate for this batch with the same groups.",
                        attached["source"].as_str().unwrap_or_default(),
                        attached["fold"].as_str().unwrap_or_default()
                    )))
                    .child(options(key, &[("", "Remove sample plan")]));
                if joint {
                    page=page.child(prose("For RT-qPCR or blots, choose Each on its own. Joint power is not supported."));
                }
            } else {
                if !joint {
                    page = page.child(bench::choose(s, key));
                }
                page = page.child(input(name, "Name", "Measurement and units"));
            }
            page = page
                .child(input(day, "Collection day", "Day of tissue collection"))
                .child(options(
                    tissue,
                    &[
                        ("share", "Can share on this day"),
                        ("separate", "Needs its own animals"),
                    ],
                ));
            if !attached.is_object() {
                page = page
                    .child(input(
                        diff,
                        "Difference",
                        "Smallest meaningful change, including its sign",
                    ))
                    .child(input(sd, "SD", "Same units as the difference"));
            }
            page = page.child(input(
                fail,
                "Assay loss (%)",
                "Extra loss after shared losses",
            ));
        }
    } else if event {
        page = page
            .child(input("outcome", "Event", "What will count as an event?"))
            .child(input(
                "origin",
                "Starting point",
                "When does follow-up start?",
            ))
            .child(bold("What if an animal dies?"))
            .child(options(
                "cause",
                &[
                    ("death", "Death is the event"),
                    ("other", "No competing deaths"),
                    ("competing", "Death can prevent the event"),
                ],
            ));
        if a["cause"] == "competing" {
            return page.child(prose("Death from another cause can prevent the event. This needs a competing risks analysis. Counting these deaths as losses could bias the result."));
        }
        if a["cause"] == "death" {
            page = page.child(prose(
                "Count deaths from surgery as events. Leave them out of losses.",
            ));
        }
        if time {
            page=page.child(prose("Assume a constant event rate in each group and unrelated dropout. Follow animals until the event or last observation."))
            .child(options("hazards",&[("constant","Fits this study"),("cross","Rates cross or dropout is related")]));
            if a["hazards"] == "cross" {
                return page.child(prose("A single hazard ratio cannot describe crossing risks. Related dropout also needs a different analysis."));
            }
            page = page
                .child(input(
                    "days",
                    "Follow-up days",
                    "One duration or equally likely durations, e.g. 30, 20",
                ))
                .child(input("step", "Record every (days)", "Use equal intervals"))
                .child(input(
                    "rates",
                    "Event-free (%)",
                    "Still event-free at the longest follow-up, in group order",
                ));
        } else {
            page=page.child(input("days","Assessment day","Days from the starting point"))
                .child(input("rates","With event (%)","Expected percentage in each group, separated by commas"))
                .child(prose("An unknown outcome cannot count as a no. Only include losses unrelated to the outcome."));
        }
        page=page.child(prose("Use two or three independent groups of equal size. Enter groups 1 and 2 first for the planned comparison. With three groups, Holm adjusts all pairs."));
    } else if multi {
        let factor = a["design"] == "factor";
        let clusters = a["unit"] != "animal";
        if clusters {
            page=page.child(prose("Assign whole independent cages or litters. Use one mean per unit in Compare groups. Count loss of whole units."))
            .child(input("cluster","Animals per unit","Equal numbers in each cage or litter"));
        }
        page = page.child(input("outcome", "Measurement", "Outcome, time and unit"));
        if factor {
            page = page.child(options(
                "row_kind",
                &[
                    ("custom", "Name two rows"),
                    ("sex_rows", "Female and male rows"),
                ],
            ));
            if a["row_kind"] != "sex_rows" {
                page = page.child(input("rows", "Two rows", "WT, KO"));
            } else {
                page = page.child(prose("Enter female means first, then male means."));
            }
            page=page
            .child(input("cols","Two columns","Sham, Surgery"))
            .child(options("comparison",&[("interaction","Difference between changes"),("rows","Compare within each row")]))
            .child(prose("Enter both means for row 1, then both for row 2. Compare the two changes or test both rows with Holm. A third factor is not supported."));
        } else {
            page = page
                .child(input("names", "Group names", "Sham, Low, High"))
                .child(options(
                    "comparison",
                    &[
                        ("control", "Against first group"),
                        ("every", "Every pair"),
                        ("chosen", "Selected pairs"),
                    ],
                ));
            if a["comparison"] == "chosen" {
                page = page
                    .child(input("pairs", "Group numbers", "1-2, 2-3"))
                    .child(prose(
                        "Holm adjusts the selected pairs. Use up to six pairs.",
                    ));
            } else {
                page=page.child(prose("For 3–6 groups use Dunnett against the first or Tukey for every pair. Two groups use Welch with equal counts."));
            }
        }
        page=page.child(input("means","Expected means","Separate with commas, in group order"))
        .child(prose("Use differences worth detecting. SD measures the spread within groups. Use one common SD, after accounting for day if blocked. Unequal SDs are not supported."))
        .child(input("sd",if clusters {"SD of unit means"}else{"Residual SD"},"In measurement units"));
        if a["comparison"] != "interaction" {
            page=page.child(prose("Power is the chance of detecting real differences. Reaching the target for each comparison does not guarantee finding all of them."));
            page = page.child(options(
                "goal",
                &[
                    ("each", "Power for each"),
                    ("all", "Detect all together"),
                    ("any", "Detect at least one"),
                ],
            ));
        }
        page = page.child(bold("Surgery days")).child(options(
            "batch",
            &[
                ("schedule", "Schedule only"),
                ("block", "Block by day"),
                ("confounded", "Separate days by group"),
            ],
        ));
        if a["batch"] == "confounded" {
            return page.child(prose("Day and treatment would be inseparable. Mix treatments across days before calculating."));
        }
        let blocked = a["batch"] == "block";
        if blocked {
            page=page.child(prose("One unit per group on every day. Use complete days as matched rows. A missing unit loses a complete block. Mixed models for incomplete days are not supported."));
        }
        page = page.child(input(
            "capacity",
            "Animals per day",
            if blocked {
                "Enough for one complete set"
            } else {
                "Optional daily limit"
            },
        ));
        if a["row_kind"] != "sex_rows" {
            page = page.child(options(
                "sex",
                &[
                    ("pooled", "No sex split"),
                    ("balance", "Balance sexes and pool"),
                ],
            ));
        }
        if a["sex"] == "balance" {
            page=page.child(prose("Alternate the extra unit between sexes. To test sex differences, use sex as the row factor instead."));
        }
        if !factor && !blocked {
            page = page.child(bold("Sham or reference group"));
            if a["comparison"] == "control"
                && a["names"].as_str().unwrap_or("").split(',').count() != 2
            {
                page = page.child(options(
                    "sham",
                    &[
                        ("equal", "Equal sizes"),
                        ("half", "Half as many in first group"),
                        ("extra", "Additional descriptive sham"),
                    ],
                ));
            } else {
                page = page.child(options(
                    "sham",
                    &[
                        ("equal", "Equal sizes"),
                        ("extra", "Additional descriptive sham"),
                    ],
                ));
            }
            if a["sham"] == "extra" {
                page=page.child(prose("Leave this extra group out of the names and the tests. Its count is for preparation only."))
                .child(input("extra","Extra units","How many to prepare"))
                .child(input("reason","Reason","Why this count?"));
            }
        }
    } else {
        page=page .child(input("outcome","Measurement","Outcome, time and unit"))
 .child(input("delta","Difference","Smallest difference worth detecting"))
 .child(prose(if paired{"SD measures how much the differences within pairs vary. Use one difference per pair."}else{"SD measures how much individual values vary within a group. Use a common SD only if both groups have similar spread."}))
 .child(options("spread",&[("sd","SD"),("sem","SEM"),("table","Paste pilot table"),("range","Try several SDs")]));
        if a["spread"] == "table" {
            page=page.child(prose(if paired{"Paste three columns from Measurements, without headers. Pair ID, first value, second value. One row per pair."}else{"Paste three columns from Measurements without headers. Unique row ID, group A value, group B value. Equal numbers of independent animals. Rows are not matched."})).child(input("pilot","Pilot rows","ID and two values per line"));
        } else {
            let sem = a["spread"] == "sem";
            if sem {
                page=page.child(prose("Use only a mean’s standard error (SEM) on this scale. SD = SEM × √n. For pairs use the SEM of the differences."));
            }
            page = page.child(input(
                "sd",
                if sem { "SEM" } else { "SD" },
                if a["spread"] == "range" {
                    "Separate with commas, smallest to largest"
                } else {
                    "In measurement units"
                },
            ));
            if a["spread"] != "range" {
                page = page.child(input(
                    "pilot_n",
                    "Pilot size",
                    if sem {
                        "Required independent count"
                    } else {
                        "If known, per group or complete pairs"
                    },
                ));
            }
        }
    }
    if !assay || a["imported"] != true {
        page = page.child(input(
            "source",
            "Source",
            if visits || batch {
                "Sources for means, variation, correlations and losses"
            } else if event {
                "Study or pilot behind the percentages"
            } else {
                "Study or pilot behind the SD"
            },
        ));
    }
    page = page
        .child(prose(if multi && a["comparison"] != "interaction" {
            "Use two-sided comparisons."
        } else {
            "Power is the chance of detecting the difference if it is real. Use a two-sided test."
        }))
        .child(input("power", "Power (%)", "Above 50 and below 100"))
        .child(input("alpha", "False positive (%)", "Two-sided alpha"))
        .child(input(
            "loss",
            if visits {
                "Before visits (%)"
            } else if batch {
                "Shared loss (%)"
            } else if time {
                "Dropout (%)"
            } else if event {
                "Unknown (%)"
            } else if a["batch"] == "block" {
                "Block loss (%)"
            } else if paired {
                "Pair loss (%)"
            } else {
                "Loss (%)"
            },
            if visits {
                "Lost before the first reading, excluding later gaps"
            } else if batch {
                "Common to all measurements, counted once"
            } else if time {
                "By the longest follow-up if no event occurred"
            } else if event {
                "Expected share without a known outcome"
            } else if multi && a["batch"] != "block" {
                "One rate or comma-separated rates in group order"
            } else {
                "Expected loss, including exclusions"
            },
        ))
        .child(input(
            "fixed",
            if multi {
                "Available units/group"
            } else if paired {
                "Available pairs"
            } else {
                "Available per group"
            },
            if visits {
                "Entering follow-up per group"
            } else if time || joint {
                "Starting count for the reverse calculation"
            } else {
                "Evaluable units for the reverse calculation"
            },
        ))
        .child(after_stop(s, step));
    if let Some(err) = &s.q.error {
        page = page.child(line(err.clone(), gp().err));
    }
    if step.facts["n"].is_number() {
        let stale = step.status == GuidedStatus::OutOfDate;
        if stale {
            page = page.child(bold(
                "Inputs changed. Calculate again before using these results.",
            ));
        }
        page = page.child(results(step, stale, s.step_width()));
    }
    page
}

fn results(step: &GuidedStep, stale: bool, width: f32) -> View {
    let f = &step.facts;
    let value = |k: &str| f[k].as_f64().unwrap_or_default();
    let string = |k: &str| f[k].as_str().unwrap_or_default().to_owned();
    let original = match step.requests.first() {
        Some(QuickRequest::SampleSize { plan }) => plan,
        _ => &Value::Null,
    };
    let multi = f["family"] == true;
    let event = f["endpoint"] == true;
    let multiple = f["multi_measure"] == true;
    let paired = if f["assay"] == true {
        original["mode"] == "paired"
    } else {
        !multiple && !event && !multi && original["design"] != "independent"
    };
    let units = if multi {
        "units per full group"
    } else if paired {
        "pairs"
    } else {
        "per group"
    };
    let fixed = original["fixed"].as_str().unwrap_or_default();
    let mut panel = if f["assay"] == true {
        let mut result = column()
            .gap(px(look::GAP_8))
            .child(bold(string("allocation")))
            .child(prose(string("test")))
            .child(prose(string("summary")))
            .child(prose(string("assumptions")))
            .child(bold(string("reverse")));
        if !string("evidence").is_empty() {
            result = result.child(prose(string("evidence")));
        }
        result
    } else if multiple {
        let mut result = column()
            .gap(px(look::GAP_8))
            .child(bold(format!(
                "Prepare {} per group · {} animals in total",
                f["prepare"], f["total"]
            )))
            .child(prose(string("test")))
            .child(bold(string("allocation")))
            .child(prose(string("summary")));
        for key in ["assumptions", "evidence", "neighbours", "reverse"] {
            if !string(key).is_empty() {
                result = result.child(prose(string(key)));
            }
        }
        result
    } else if event {
        let mut result = column()
            .gap(px(look::GAP_8))
            .child(prose(string("test")))
            .child(prose(string("summary")))
            .child(bold(format!(
                "{} per group · {:.2}% power",
                f["n"],
                100. * value("power")
            )))
            .child(bold(format!(
                "Prepare {} per group · {} animals in total",
                f["prepare"], f["total"]
            )));
        for key in ["dip", "evidence", "neighbours", "assumptions"] {
            if !string(key).is_empty() {
                result = result.child(prose(string(key)));
            }
        }
        result
            .child(bold(format!(
                "With {fixed} per group · {:.2}% power",
                100. * value("fixed_power")
            )))
            .child(prose(string("reverse")))
    } else if multi {
        column().gap(px(look::GAP_8))
        .child(bold(format!("Prepare {} animals in total",f["total"])))
        .child(prose(string("test")))
        .child(bold(format!("Analyse → prepare ({})",string("units"))))
        .child(prose(string("allocation")))
        .child(prose(format!("Chance of retaining enough with independent losses: {:.1}%. Power assumes evaluable counts.",100.*value("enough"))))
        .child(bold(format!("{} · {:.2}% power",string("criterion"),100.*value("power"))))
        .child(prose(format!("Power at planned counts / {fixed} units per full group. {}",string("comparisons"))))
    } else {
        column().child(bold(format!("Analyse {} {units}  ·  {:.1}% power",f["n"],100.*value("power"))))
 .child(bold(format!("Prepare {} {units}  ·  {} animals in total",f["prepare"],f["total"])))
 .child(prose(format!("With independent losses, the chance of retaining enough is {:.1}%. Power assumes the full evaluable number.",100.*value("enough"))))
 .child(t(format!("SD → evaluable units    {}. Using the largest SD.",string("range"))))
    };
    if multi {
        for key in [
            "alternative",
            "neighbor",
            "reverse",
            "extra",
            "balance",
            "schedule",
            "uncertainty",
        ] {
            if !string(key).is_empty() {
                panel = panel.child(prose(string(key)));
            }
        }
    } else if !event && !multiple && f["assay"] != true {
        if f["small"] == true {
            panel = panel.child(line(
                "A small pilot gives an uncertain SD. Try a range before deciding.",
                gp().warn,
            ));
        }
        panel = panel
            .child(prose(string("pilot")))
            .child(bold(format!(
                "With {fixed} {units}  ·  {:.1}% power",
                100. * value("fixed_power")
            )))
            .child(t(format!(
                "Detectable difference at the target power: {:.3}",
                value("mde")
            )));
    }
    if let Some(points) = f["curve"].as_array().filter(|v| v.len() > 1) {
        let height = look::row() * 3.;
        let width = (width - 2. * look::PANE_PAD_X).clamp(look::row(), look::reading_measure());
        let end = points[points.len() - 1]["n"].as_f64().unwrap_or(3.).max(3.);
        let start = if multiple {
            points[0]["n"].as_f64().unwrap_or(2.)
        } else {
            2.
        };
        let x = move |n: f64| width * ((n - start) / (end - start).max(1.)) as f32;
        let y = move |p: f64| height * (1. - p as f32);
        let path: Vec<_> = points
            .iter()
            .map(|v| {
                (
                    x(v["n"].as_f64().unwrap_or(2.)),
                    y(v["p"].as_f64().unwrap_or_default()),
                )
            })
            .collect();
        let hit = x(value("n"));
        let goal = original["power"]
            .as_str()
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(80.);
        let graph = canvas(move || {
            let ink = |c: AdaptiveColor| {
                if nsh_core::element::dark() {
                    c.dark
                } else {
                    c.light
                }
            };
            let mut brush = Painter::new()
                .stroke_color(ink(gp().muted))
                .line_width(1.)
                .begin_path()
                .move_to(0., y(goal / 100.))
                .line_to(width, y(goal / 100.))
                .move_to(hit, 0.)
                .line_to(hit, height)
                .stroke()
                .stroke_color(ink(look::accent_mark()))
                .line_width(2.)
                .begin_path()
                .move_to(path[0].0, path[0].1);
            for &(x, y) in &path[1..] {
                brush = brush.line_to(x, y);
            }
            brush.stroke()
        })
        .w(px(width))
        .h(px(height));
        panel = panel
            .child(prose(format!(
                "Power (0–100%) · horizontal line at {goal}% · vertical line at {}",
                f["n"]
            )))
            .child(graph)
            .child(
                row()
                    .w(px(width))
                    .justify_between()
                    .child(t(format!("{start}")))
                    .child(t(units))
                    .child(t(format!("{end}"))),
            );
    }
    let methods = string("methods");
    let code = string("code");
    panel
        .child(prose(methods.clone()))
        .child(
            row()
                .child(small_button(
                    "Copy methods",
                    Kind::Plain,
                    !stale,
                    move || drop(set_clipboard_text(methods.clone())),
                ))
                .child(small_button(
                    "Copy R code",
                    Kind::Plain,
                    !stale,
                    move || drop(set_clipboard_text(code.clone())),
                )),
        )
        .opacity(if stale { 0.45 } else { 1. })
}

pub(crate) fn check(
    wb: &Workbench,
    step: &GuidedStep,
    cmd: &str,
    arg: &str,
) -> Result<Option<String>, String> {
    if cmd == "size" {
        let (key, value) = arg.split_once(' ').ok_or("Give a field and value.")?;
        if key == "load" || bench::ATTACH.contains(&key) {
            wb.guided_update(|a| {
                if let Some(step) = a.steps.first_mut() {
                    bench::checked(step, if key == "load" { "pilot" } else { key }, value)
                }
            });
        } else {
            edit(wb, key, value);
        }
    } else {
        let plan = draft(step);
        if !allowed(&plan) {
            return Err("Confirm the study and unit first.".into());
        }
        wb.guided_carry(
            Some(GuidedStepId::Quality),
            "Calculating sample size…",
            vec![QuickRequest::SampleSize { plan }],
        );
    }
    Ok(None)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sample_size_edit_preserves_previous_result_until_recalculated() {
        let mut step = GuidedStep::new(GuidedStepId::Quality);
        step.status = GuidedStatus::Done;
        step.requests.push(QuickRequest::SampleSize {
            plan: json!({"delta":"10","fixed":"12"}),
        });
        step.facts = json!({"total":38});
        change(&mut step, "delta", "9");
        assert_eq!(step.status, GuidedStatus::OutOfDate);
        assert_eq!(step.facts["total"], 38);
        assert_eq!(draft(&step)["fixed"], "12");
        assert_eq!(draft(&step)["delta"], "9");
    }
    #[test]
    fn sample_size_requires_prospective_independent_units() {
        let mut a = draft(&GuidedStep::new(GuidedStepId::Quality));
        assert!(!allowed(&a));
        a["unit"] = json!("animal");
        a["purpose"] = json!("next");
        assert!(allowed(&a));
        a["purpose"] = json!("observed");
        assert!(!allowed(&a));
        a["purpose"] = json!("next");
        a["unit"] = json!("well");
        assert!(!allowed(&a));
    }

    #[test]
    fn sample_size_event_plans_need_independent_follow_up() {
        let mut s = GuidedStep::new(GuidedStepId::Quality);
        for (key, value) in [
            ("purpose", "next"),
            ("unit", "animal"),
            ("design", "binary"),
            ("rates", "20,80"),
            ("cause", "competing"),
        ] {
            change(&mut s, key, value);
        }
        assert!(!allowed(&draft(&s)));
        change(&mut s, "cause", "death");
        assert!(allowed(&draft(&s)));
        change(&mut s, "design", "time");
        assert_eq!(draft(&s)["rates"], "");
        change(&mut s, "cause", "other");
        assert!(!allowed(&draft(&s)));
        change(&mut s, "hazards", "constant");
        assert!(allowed(&draft(&s)));
        change(&mut s, "hazards", "cross");
        assert!(!allowed(&draft(&s)));
    }

    #[test]
    fn sample_size_follow_up_and_shared_tissue_are_explicit() {
        let mut s = GuidedStep::new(GuidedStepId::Quality);
        for (key, value) in [
            ("purpose", "next"),
            ("unit", "animal"),
            ("design", "visits"),
            ("gaps", "related"),
        ] {
            change(&mut s, key, value);
        }
        assert!(!allowed(&draft(&s)));
        change(&mut s, "gaps", "single");
        change(&mut s, "miss", "5");
        assert!(allowed(&draft(&s)));
        change(&mut s, "gaps", "drop");
        assert_eq!(draft(&s)["miss"], "");
        change(&mut s, "rho", "0.8");
        change(&mut s, "design", "batch");
        assert_eq!(draft(&s)["rho"], "");
        assert!(!allowed(&draft(&s)));
        change(&mut s, "use1", "share");
        change(&mut s, "use2", "separate");
        assert!(allowed(&draft(&s)));
        change(&mut s, "count", "3");
        assert!(!allowed(&draft(&s)));
        change(&mut s, "design", "independent");
        assert!(allowed(&draft(&s)));
    }

    #[test]
    fn sample_size_bench_units_and_pilots_cannot_cross_designs() {
        let mut s = GuidedStep::new(GuidedStepId::Quality);
        for (key, value) in [("purpose", "next"), ("design", "qpcr"), ("unit", "patient")] {
            change(&mut s, key, value);
        }
        assert!(!allowed(&draft(&s)));
        change(&mut s, "confirm", "samples");
        assert!(allowed(&draft(&s)));
        change(&mut s, "pilot", "old");
        change(&mut s, "design", "blot");
        assert_eq!(draft(&s)["pilot"], "");
        assert!(!allowed(&draft(&s)));
        change(&mut s, "unit", "experiment");
        change(&mut s, "confirm", "samples");
        assert!(allowed(&draft(&s)));
        change(&mut s, "mode", "fixed");
        assert!(!allowed(&draft(&s)));
        change(&mut s, "design", "independent");
        assert!(!allowed(&draft(&s)));
    }
    #[test]
    fn sample_size_switches_do_not_reuse_a_block_loss_or_cluster_sd() {
        let mut s = GuidedStep::new(GuidedStepId::Quality);
        for (key, value) in [
            ("purpose", "next"),
            ("design", "groups"),
            ("unit", "cage"),
            ("sd", "5"),
            ("loss", "10"),
            ("sham", "half"),
            ("batch", "block"),
        ] {
            change(&mut s, key, value);
        }
        assert_eq!(draft(&s)["sham"], "equal");
        assert_eq!(draft(&s)["loss"], "");
        assert!(allowed(&draft(&s)));
        change(&mut s, "batch", "confounded");
        assert!(!allowed(&draft(&s)));
        change(&mut s, "design", "factor");
        assert_eq!(draft(&s)["comparison"], "interaction");
        change(&mut s, "unit", "animal");
        assert_eq!(draft(&s)["sd"], "");
        change(&mut s, "design", "independent");
        assert!(!family(&draft(&s)));
    }
}
