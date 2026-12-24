//! Cells that are newer than their record. Until 2026-12-23 a step saved
//! over its old cells while the record still told of the run before; an R
//! that was killed in between left the two like that. Such an analysis is
//! recognised as it is opened, and the step is out of date (Juanjose,
//! 2026-12-23, `docs/design/done/guide-background-plan.md`, "Old results stay
//! whole").

use std::path::Path;
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result};
use sandhill_proto::{GuidedAnalysis, GuidedKind, GuidedStep, GuidedStepId};

use super::{guided, step_result};

/// The file's time and the record's may be from two computers' clocks: the
/// windows wrote the record until the background program did.
const TWO_CLOCKS_MS: i64 = 10 * 60 * 1000;
const ONE_CLOCK_MS: i64 = 5 * 1000;

/// Marks the first such step, and the ones after it. Every other project
/// stays as it is, to the byte.
pub(crate) fn opened(root: &Path) -> Result<()> {
    let found = |analysis: &GuidedAnalysis| first(root, analysis);
    if found(&guided::read(root)?).is_none() {
        return Ok(());
    }
    guided::write_run(root, |analysis| {
        let Some(id) = found(analysis) else {
            return Ok(guided::Change::none(()));
        };
        tracing::info!(
            "{}: {id:?}'s cells are newer than its record",
            root.display()
        );
        step_result::outdate_run(analysis, id);
        // So that a window with an older copy doesn't put it back.
        step_result::mark_written(analysis, id, None, crate::journal::now_ms());
        Ok(guided::Change {
            saves: true,
            ..guided::Change::none(())
        })
    })
    .context("The step whose cells are newer couldn't be marked")
}

/// The first step whose cells are newer than what the record says of them.
fn first(root: &Path, analysis: &GuidedAnalysis) -> Option<GuidedStepId> {
    if analysis.kind != GuidedKind::SingleCell {
        return None;
    }
    let times: Vec<_> = analysis
        .steps
        .iter()
        .filter_map(|step| Some((step, latest(step)?)))
        .collect();
    let time = |file: &str| {
        let found = root.join(file).symlink_metadata().ok()?;
        let at = found.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        found.is_file().then_some(at.as_millis() as i64)
    };
    let newer = times.iter().find_map(|(step, latest)| {
        let mut cells = step.outputs.iter().filter(|file| {
            let kind = Path::new(file).extension().and_then(|kind| kind.to_str());
            matches!(kind, Some("rds" | "h5ad"))
        });
        let newer = cells.any(|file| time(file).is_some_and(|at| at > *latest));
        newer.then_some(step.id)
    })?;
    // A project copied without its files' times has only new ones, and so
    // has one whose steps.R was run by hand, but for its figures. Another
    // step's file that is as old as its record says tells that this one
    // isn't; with no other step it can't be told.
    let kept = times.iter().any(|(step, latest)| {
        let figure = |file: &&String| step.figures.iter().any(|drawn| drawn.file == **file);
        let mut files = step.outputs.iter().filter(|file| !figure(file));
        step.id != newer && files.any(|file| time(file).is_some_and(|at| at <= *latest))
    });
    kept.then_some(newer)
}

/// The latest that the files of a step whose results stand can be from.
fn latest(step: &GuidedStep) -> Option<i64> {
    if !step_result::stands(step) {
        return None;
    }
    let ran = step
        .history
        .last()
        .filter(|line| line.stopped_ms.is_none())?;
    let clocks = if step.written.is_some() {
        ONE_CLOCK_MS
    } else {
        TWO_CLOCKS_MS
    };
    Some(ran.at_ms + clocks)
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};
    use std::time::Duration;

    use sandhill_proto::{GUIDED_RECORD, GuidedFigure, GuidedLanguage, GuidedStatus};

    use super::*;

    const CELLS: &str = "results/sc_clustered.rds";
    const EARLIER: &str = "results/sc_filtered.rds";
    const FIGURE: &str = "results/figures/umap.png";
    const RAN: i64 = 1_760_000_000_000;

    /// An analysis whose Clusters ran at `RAN` and the steps before it an
    /// hour earlier, with cells saved so many seconds after each.
    fn analysis(dir: &Path, clusters: i64, earlier: i64) -> std::path::PathBuf {
        let matrix = dir.join("ctrl/filtered_feature_bc_matrix");
        fs::create_dir_all(&matrix).unwrap();
        for file in ["barcodes.tsv", "features.tsv", "matrix.mtx"] {
            fs::write(matrix.join(file), "no real matrix\n").unwrap();
        }
        let samples = [matrix.to_string_lossy().into_owned()];
        let parent = dir.to_string_lossy();
        let (kind, r) = (GuidedKind::SingleCell, GuidedLanguage::R);
        let project = guided::create(kind, r, &parent, "PBMC", &samples, None).unwrap();
        fs::create_dir_all(project.join("results")).unwrap();
        let mut analysis = guided::read(&project).unwrap();
        for (id, file, ran, saved) in [
            (GuidedStepId::Quality, EARLIER, RAN - 3_600_000, earlier),
            (GuidedStepId::Clusters, CELLS, RAN, clusters),
            (
                GuidedStepId::Markers,
                "results/sc_markers.csv",
                RAN + 60_000,
                earlier,
            ),
        ] {
            let line = step_result::Line {
                at_ms: ran,
                ..Default::default()
            };
            step_result::ran(&mut analysis, id, line);
            let step = step_result::step_mut(&mut analysis, id).unwrap();
            step.status = GuidedStatus::Done;
            step.outputs = vec![file.into()];
            step.set_figures(vec![GuidedFigure {
                file: FIGURE.into(),
                label: "A figure".into(),
                plot: None,
                table: None,
            }]);
            fs::write(project.join(file), "no real cells\n").unwrap();
            let at = UNIX_EPOCH + Duration::from_millis((ran + saved * 1000) as u64);
            let file = File::options()
                .write(true)
                .open(project.join(file))
                .unwrap();
            file.set_modified(at).unwrap();
        }
        // Drawn long ago, which tells nothing.
        fs::create_dir_all(project.join("results/figures")).unwrap();
        fs::write(project.join(FIGURE), "no real figure").unwrap();
        let figure = File::options()
            .write(true)
            .open(project.join(FIGURE))
            .unwrap();
        figure.set_modified(UNIX_EPOCH).unwrap();
        guided::save(&project, analysis).unwrap();
        project
    }

    fn statuses(project: &Path) -> Vec<GuidedStatus> {
        let analysis = guided::read(project).unwrap();
        [
            GuidedStepId::Quality,
            GuidedStepId::Clusters,
            GuidedStepId::Markers,
        ]
        .map(|id| step_result::step(&analysis, id).unwrap().status)
        .to_vec()
    }

    #[test]
    fn cells_newer_than_their_record_put_the_step_out_of_date() {
        use GuidedStatus::{Done, OutOfDate};
        let dir = tempfile::tempdir().unwrap();
        let project = analysis(dir.path(), 3 * 3600, -5);
        opened(&project).unwrap();
        assert_eq!(statuses(&project), [Done, OutOfDate, OutOfDate]);
        // A changed choice had put it out of date already: Stop may not give
        // these cells back (Juanjose, 2026-12-24, Q1812).
        let other = tempfile::tempdir().unwrap();
        let waits = analysis(other.path(), 3 * 3600, -5);
        guided::write_run(&waits, |analysis| {
            step_result::outdate_choices(analysis, GuidedStepId::Clusters);
            Ok(guided::Change {
                saves: true,
                ..guided::Change::none(())
            })
        })
        .unwrap();
        let mixed = |project: &Path| {
            let analysis = guided::read(project).unwrap();
            let clusters = step_result::step(&analysis, GuidedStepId::Clusters);
            !step_result::stands(clusters.unwrap())
        };
        assert!(!mixed(&waits));
        opened(&waits).unwrap();
        assert!(mixed(&waits));
        // Once: the analyst sees it, and runs the step again.
        let record = fs::read(project.join(GUIDED_RECORD)).unwrap();
        opened(&project).unwrap();
        assert_eq!(fs::read(project.join(GUIDED_RECORD)).unwrap(), record);
    }

    #[test]
    fn every_other_project_stays_to_the_byte() {
        for (clusters, earlier, why) in [
            (-5, -5, "each saved before its record"),
            (4 * 60, -5, "another computer's clock"),
            (
                3 * 3600,
                3 * 3600,
                "copied without times, or steps.R run by hand",
            ),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let project = analysis(dir.path(), clusters, earlier);
            let record = fs::read(project.join(GUIDED_RECORD)).unwrap();
            opened(&project).unwrap();
            assert_eq!(
                fs::read(project.join(GUIDED_RECORD)).unwrap(),
                record,
                "{why}"
            );
            assert!(!project.join(".sandhill/staged").exists());
        }
        let dir = tempfile::tempdir().unwrap();
        let project = analysis(dir.path(), 3 * 3600, -5);
        for file in [CELLS, EARLIER] {
            fs::remove_file(project.join(file)).unwrap();
        }
        let record = fs::read(project.join(GUIDED_RECORD)).unwrap();
        opened(&project).unwrap();
        assert_eq!(fs::read(project.join(GUIDED_RECORD)).unwrap(), record);
    }
}
