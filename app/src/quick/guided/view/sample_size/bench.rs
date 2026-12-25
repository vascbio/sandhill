//! Read a snapshot chosen on this Mac. Do not open, trust, save or run
//! the source project, or use its paths to decide which files to read.
use super::*;
use sandhill_proto::{
    BLOTS_SAMPLES, GUIDED_RECORD, GuidedKind, GuidedOutcome, ImageGroupTest, QPCR_SAMPLES,
};
use std::path::Path;

pub(super) fn assay(plan: &Value) -> bool {
    matches!(plan["design"].as_str(), Some("qpcr" | "blot"))
}

fn read(folder: &Path, relative: &str) -> Result<String, String> {
    let root = folder
        .canonicalize()
        .map_err(|_| "Choose an analysis folder.")?;
    let file = root.join(relative);
    let real = file
        .canonicalize()
        .map_err(|_| format!("This analysis needs {relative}."))?;
    let meta = real
        .metadata()
        .map_err(|_| "The pilot could not be read.")?;
    if real != file || !meta.is_file() || meta.len() > 16 * 1024 * 1024 {
        return Err(format!("Use an original {relative} file up to 16 MB."));
    }
    std::fs::read_to_string(real).map_err(|_| format!("Could not read {relative}."))
}

fn complete(step: &&GuidedStep) -> bool {
    matches!(step.status, GuidedStatus::Done | GuidedStatus::Warning)
}

fn columns(text: &str, levels: &[String]) -> (Vec<String>, Vec<String>) {
    let mut lines = text.lines();
    let names: Vec<_> = lines
        .next()
        .unwrap_or_default()
        .split('\t')
        .map(str::trim)
        .collect();
    let mut groups = Vec::new();
    let mut targets = Vec::new();
    if let (Some(g), Some(t)) = (
        names.iter().position(|v| *v == "group"),
        names.iter().position(|v| *v == "target"),
    ) {
        for line in lines {
            let row: Vec<_> = line.split('\t').map(str::trim).collect();
            if let (Some(&group), Some(&target)) = (row.get(g), row.get(t)) {
                if groups.len() < 7 && !groups.iter().any(|v| v == group) {
                    groups.push(group.to_owned());
                }
                if targets.len() < 9 && !targets.iter().any(|v| v == target) {
                    targets.push(target.to_owned());
                }
            }
        }
    }
    groups.sort_by_key(|g| levels.iter().position(|s| s == g).unwrap_or(usize::MAX));
    (groups, targets)
}

fn snapshot(folder: &Path, design: &str) -> Result<Value, String> {
    let data = read(folder, GUIDED_RECORD)?;
    let analysis: GuidedAnalysis =
        serde_json::from_str(&data).map_err(|_| "Choose a Sandhill analysis folder.")?;
    if design == "batch" {
        let step = analysis
            .steps
            .iter()
            .find(|s| s.id == GuidedStepId::Quality)
            .filter(complete);
        if analysis.kind == GuidedKind::SampleSize
            && let Some(QuickRequest::SampleSize { plan }) = step.and_then(|s| s.requests.first())
            && assay(plan)
            && plan["unit"] == "animal"
            && plan["mode"] != "paired"
        {
            return Ok(plan.clone());
        }
        return Err(
            "Choose a calculated RT-qPCR or Western blot sample plan for independent animals."
                .into(),
        );
    }
    let (kind, file) = if design == "blot" {
        (GuidedKind::WesternBlot, BLOTS_SAMPLES)
    } else {
        (GuidedKind::Rtqpcr, QPCR_SAMPLES)
    };
    if analysis.kind != kind {
        return Err("Choose a finished analysis of the selected type.".into());
    }
    let step = analysis
        .steps
        .iter()
        .find(|s| s.id == GuidedStepId::CompareGroups)
        .filter(complete)
        .ok_or("Finish Compare groups in the pilot first. Out-of-date results cannot be used.")?;
    let settings = step
        .requests
        .iter()
        .find_map(|r| match r {
            QuickRequest::QpcrCompare { settings, .. } if settings.blots == (design == "blot") => {
                Some(settings)
            }
            _ => None,
        })
        .ok_or("The pilot has no saved Compare groups settings.")?;
    let config = &settings.comparison;
    let mode=match config.test {
        ImageGroupTest::Automatic=>"automatic",
        ImageGroupTest::Paired=>"paired",
        ImageGroupTest::Blocked=>"blocked",
        ImageGroupTest::Fixed=>return Err("Fixed point shares a reference on each blot. This planner cannot reproduce its one-sample test.".into()),
        _=>return Err("The pilot uses an unsupported test.".into())
    };
    let text = read(folder, file)?;
    let header = text
        .lines()
        .next()
        .unwrap_or_default()
        .split('\t')
        .collect::<Vec<_>>();
    let selected = ["sample", "group", "target", "block", "relative_log2"]
        .map(|key| header.iter().position(|h| *h == key));
    let [Some(s), Some(g), Some(t), Some(b), Some(v)] = selected else {
        return Err("This file lacks normalised sample values.".into());
    };
    let mut pilot = "sample\tgroup\ttarget\tblock\trelative_log2".to_owned();
    let mut experiments = false;
    for line in text.lines().skip(1).filter(|line| !line.is_empty()) {
        let row: Vec<_> = line.split('\t').collect();
        if row.len() != header.len() {
            return Err("A sample row is incomplete.".into());
        }
        if settings.blots
            && mode == "blocked"
            && let Some(m) = header.iter().position(|h| *h == "blot")
        {
            experiments |= row[m] != row[b];
        }
        pilot.push('\n');
        pilot.push_str(&[row[s], row[g], row[t], row[b], row[v]].join("\t"));
    }
    let mut order = settings.group_levels.clone();
    if let Some(reference) = &config.reference {
        order.insert(0, reference.clone());
    }
    let (groups, _) = columns(&pilot, &order);
    let index = |name: &String| {
        groups
            .iter()
            .position(|s| s == name)
            .map(|i| i + 1)
            .ok_or("A comparison names a group missing from this pilot.")
    };
    let pairs = config
        .pairs
        .iter()
        .map(|[x, y]| Ok(format!("{}-{}", index(x)?, index(y)?)))
        .collect::<Result<Vec<_>, &str>>()?
        .join(", ");
    let mut notes = Vec::new();
    for step in &analysis.steps {
        notes.extend(
            step.checks
                .iter()
                .filter(|c| c.outcome != GuidedOutcome::Pass)
                .map(|c| c.text.clone()),
        );
        notes.extend(
            step.left_out
                .iter()
                .map(|v| format!("{} left out: {}", v.sample, v.reason)),
        );
    }
    let day = chrono::Utc::now().date_naive().to_string();
    Ok(
        json!({"pilot":pilot,"levels":groups,"pairs":pairs,"mode":mode,
        "block_kind":if experiments {"experiment"}else{"membrane"},
        "across":config.adjustment,"notes":notes.join(" "),
        "source":format!("{} · {file} · {day}",analysis.name),"imported":true}),
    )
}

pub(super) fn insert(step: &mut GuidedStep, key: &str, value: Result<Value, String>) {
    let mut plan = draft(step);
    match value {
        Ok(value) => {
            plan["import_error"] = json!("");
            if key == "pilot" {
                for (k, v) in value.as_object().unwrap() {
                    plan[k] = v.clone();
                }
                for k in ["confirm", "fold", "rho", "capacity", "pair_unit"] {
                    plan[k] = json!("");
                }
            } else {
                plan[key] = value;
            }
        }
        Err(message) => plan["import_error"] = json!(message),
    }
    if step.sentence.is_some() || step.status == GuidedStatus::Done {
        step.status = GuidedStatus::OutOfDate;
    }
    step.facts["draft"] = plan;
}

pub(super) fn choose(s: &Shown, key: &'static str) -> View {
    let wb = s.wb.clone();
    let label = if key == "pilot" {
        "Choose finished analysis…"
    } else {
        "Use saved sample plan…"
    };
    small_button(label, Kind::Plain, !s.busy(), move || {
        let picked = crate::checks::pick_paths(
            nsh_core::file_dialog::OpenDialog::folders().button_label("Use Pilot"),
        );
        let Some(before) = wb.guided_analysis() else {
            return;
        };
        let chosen = wb.clone();
        wb.task(async move {
            let Ok(Some(paths)) = picked.await else {
                return;
            };
            let Some(folder) = paths.first() else { return };
            let Some(step) = before.steps.first() else {
                return;
            };
            let plan = draft(step);
            let result = snapshot(folder, plan["design"].as_str().unwrap_or_default());
            chosen.guided_update(|a| {
                if a.name == before.name
                    && a.kind == before.kind
                    && let Some(step) = a.steps.first_mut()
                    && draft(step) == plan
                {
                    insert(step, key, result.clone());
                }
            });
        });
    })
}

pub(super) fn order(plan: &Value) -> (Vec<String>, Vec<String>) {
    let levels: Vec<String> = serde_json::from_value(plan["levels"].clone()).unwrap_or_default();
    columns(plan["pilot"].as_str().unwrap_or_default(), &levels)
}

pub(super) fn checked(step: &mut GuidedStep, key: &str, path: &str) {
    let plan = draft(step);
    insert(
        step,
        key,
        snapshot(Path::new(path), plan["design"].as_str().unwrap_or_default()),
    );
}
pub(super) const ATTACH: [&str; 4] = ["attached1", "attached2", "attached3", "attached4"];

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::fs;

    #[test]
    fn sample_size_import_reads_only_finished_sample_tables() {
        for (design, kind, file) in [
            ("qpcr", GuidedKind::Rtqpcr, QPCR_SAMPLES),
            ("blot", GuidedKind::WesternBlot, BLOTS_SAMPLES),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let record = root.join(GUIDED_RECORD);
            let table = root.join(file);
            for path in [&record, &table] {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
            }
            let rows = "sample\tgroup\ttarget\tblock\trelative_log2\tlanes\na\tB\tX\t1\t2\t4\nb\tA\tX\t1\t3\t4\n";
            fs::write(&table, rows).unwrap();
            let mut step = GuidedStep::new(GuidedStepId::CompareGroups);
            step.requests.push(QuickRequest::QpcrCompare {
                table: String::new(),
                settings: Box::new(sandhill_proto::QpcrCompareSettings {
                    output: String::new(),
                    file: String::new(),
                    comparison: sandhill_proto::ImageComparison {
                        reference: Some("A".into()),
                        pairs: vec![["B".into(), "A".into()]],
                        ..Default::default()
                    },
                    group_levels: vec![],
                    blots: design == "blot",
                }),
            });
            for status in [GuidedStatus::OutOfDate, GuidedStatus::Done] {
                step.status = status;
                let data =
                    json!({"version":1,"name":"Synthetic","inputs":[],"kind":kind,"steps":[step]})
                        .to_string();
                fs::write(&record, &data).unwrap();
                let result = snapshot(root, design);
                if status == GuidedStatus::Done {
                    let v = result.unwrap();
                    assert_eq!(v["pairs"], "2-1");
                    assert_eq!(v["across"], "holm");
                    assert!(!v["pilot"].as_str().unwrap().contains("lanes"));
                } else {
                    assert!(result.is_err());
                }
                assert_eq!(fs::read_to_string(&record).unwrap(), data);
                assert_eq!(fs::read_to_string(&table).unwrap(), rows);
            }
        }
    }
    proptest! {
        #[test]
        fn sample_size_preview_keeps_target_order(ids in prop::collection::vec(0u8..8,1..30)) {
            let mut rows=String::from("group\ttarget");
            let mut first=Vec::new();
            for id in ids {
                rows.push_str(&format!("\nA\t{id}"));
                if !first.contains(&id.to_string()){first.push(id.to_string());}
            }
            prop_assert_eq!(columns(&rows,&[]).1,first);
        }
    }
}
