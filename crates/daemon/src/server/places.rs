//! What goes on in the background belongs to one analysis, by its path and
//! its number (`crate::quick::number`,
//! `docs/design/done/guide-background-plan.md`). Whenever an analysis is turned
//! to, what was started for another one at its path, or for this one at a
//! path that it has left, ends here: nothing of it is written, and it is
//! said where there is somebody to tell.

use anyhow::ensure;

use super::*;
use crate::quick::number::{self, There};
use crate::quick::step_run::{MOVED, REPLACED};

/// Why what was started for the analysis `number` at `at` has no place any
/// more, now that the one at `project`, whose number is `now`, is turned to.
pub(super) fn strayed(
    at: &str,
    number: Option<&str>,
    project: &str,
    now: Option<&str>,
) -> Option<&'static str> {
    let there = || number::there(Path::new(at), number);
    if at == project {
        (there() == There::Another).then_some(REPLACED)
    } else {
        (number.is_some() && number == now && there() != There::Same).then_some(MOVED)
    }
}

/// The project that `call` writes a window's choices into, or answers on its
/// pages: those of the analysis that the window has open.
fn chooses(call: &Call) -> Option<&str> {
    match call {
        Call::SaveQuickCard { project, .. }
        | Call::GuidedSave { project, .. }
        | Call::GuidedLocate { project, .. }
        | Call::GuidedFigureKeep { project, .. }
        | Call::GuidedDesignSave { project, .. }
        | Call::GuidedDesignSheet { project }
        | Call::SaveReads { project, .. }
        | Call::SaveAtacReads { project, .. }
        | Call::AddQpcrExports { project, .. }
        | Call::SaveQpcrPlates { project, .. }
        | Call::SaveQpcrTargets { project, .. }
        | Call::SaveQpcrSamples { project, .. }
        | Call::SaveQpcrWells { project, .. }
        | Call::SaveQpcrReferences { project, .. }
        | Call::AddBlotPictures { project, .. }
        | Call::SaveBlots { project, .. }
        | Call::FindBlotLanes { project, .. }
        | Call::SaveBlotLanes { project, .. }
        | Call::SaveBlotSamples { project, .. }
        | Call::MeasureBlotBands { project, .. }
        | Call::SaveBlotNormalise { project, .. }
        | Call::MakeBlotFigure { project, .. }
        | Call::SaveImages { project, .. }
        | Call::ChangeImagesFolder { project, .. }
        | Call::SaveImageChannels { project, .. }
        | Call::SaveImageSamples { project, .. }
        | Call::SaveImageQuality { project, .. }
        | Call::SetImageExclusion { project, .. }
        | Call::SetImageCellMarkers { project, .. }
        | Call::EditImageCells { project, .. }
        | Call::UndoImageCellFix { project, .. }
        | Call::UndoListedImageCellFix { project, .. }
        | Call::ConfirmImageCells { project, .. }
        | Call::SaveImageThresholds { project, .. }
        | Call::SetImageAreaMarkers { project, .. }
        | Call::SaveImageRegions { project, .. }
        | Call::SaveImageVesselSquares { project, .. }
        | Call::ConfirmImageVesselSquares { project, .. }
        | Call::SaveImageSingleStains { project, .. }
        | Call::ImportImageQuPath { project, .. }
        | Call::ApplyImageQuPath { project, .. }
        | Call::UndoImageQuPathRegion { project, .. }
        | Call::ApproveGuideRun { project, .. }
        | Call::ApprovedChoices { project, .. }
        | Call::DeclineGuideRun { project, .. } => Some(project),
        _ => None,
    }
}

impl Daemon {
    /// Refuses what the window on `connection` has chosen for an analysis
    /// when another one has its folder by now.
    pub(super) async fn same_analysis(&self, call: &Call, connection: u64) -> Result<()> {
        let Some(project) = chooses(call) else {
            return Ok(());
        };
        let project = projects::normalize(project)?;
        let Some(number) = self.windows.number(connection, &project) else {
            return Ok(());
        };
        let there = blocking(move || Ok(number::there(Path::new(&project), Some(&number))));
        ensure!(
            there.await? != There::Another,
            "This wasn’t saved: the analysis was deleted, and another one has its folder now. \
             Close it and open it again."
        );
        Ok(())
    }

    pub(super) async fn settle_place(&self, project: &str) {
        let now = number::read(Path::new(project)).ok().flatten();
        let now = now.as_deref();
        self.settle_cards(project, now).await;
        self.settle_runs(project, now);
    }

    /// Whether the session is of the analysis that is in its project now:
    /// `false` also for one that the analyst used in another that was there.
    pub(super) fn of_this_analysis(&self, session: &str, project: &str) -> bool {
        let number = self.journal.guide_session_number(session).ok().flatten();
        number::there(Path::new(project), number.as_deref()) != There::Another
    }
}
