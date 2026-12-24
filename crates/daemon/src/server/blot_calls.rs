//! The Western blot Guide's calls: all run on this device, the pictures
//! read by sandhill-imaging's Python, with no R and no job.

use sandhill_proto::*;

use super::*;
use crate::quick::blots;
use crate::quick::staged::Stage;

impl Daemon {
    pub(super) async fn blot_call(&self, call: Call) -> Result<Value> {
        match call {
            Call::FindBlots { folder } => {
                blocking(move || {
                    Ok(serde_json::to_value(blots::find(&files::resolve(
                        &folder,
                    )?)?)?)
                })
                .await
            }
            Call::CreateBlots {
                parent,
                name,
                folder,
            } => {
                self.guided_create(
                    GuidedKind::WesternBlot,
                    GuidedLanguage::R,
                    parent,
                    name,
                    vec![folder],
                    None,
                )
                .await
            }
            Call::ReadBlots { project } => {
                let project = self.reads_project(&project, "read the blots").await?;
                blocking(move || Ok(serde_json::to_value(blots::read_project(&project)?)?)).await
            }
            Call::AddBlotPictures {
                project,
                revision,
                folder,
            } => {
                let project = self.reads_project(&project, "add the pictures").await?;
                blocking(move || {
                    Ok(serde_json::to_value(blots::add_pictures(
                        &project,
                        revision,
                        &files::resolve(&folder)?,
                    )?)?)
                })
                .await
            }
            Call::SaveBlots {
                project,
                revision,
                edits,
                confirm,
            } => {
                let project = self.reads_project(&project, "save the blots").await?;
                blocking(move || {
                    Ok(serde_json::to_value(blots::save_blots(
                        &project, revision, edits, confirm,
                    )?)?)
                })
                .await
            }
            Call::FindBlotLanes {
                project,
                revision,
                membrane,
                count,
                ends,
                turn,
            } => {
                let project = self.reads_project(&project, "find the lanes").await?;
                blocking(move || {
                    Ok(serde_json::to_value(blots::find_lanes(
                        &project, revision, membrane, count, ends, turn,
                    )?)?)
                })
                .await
            }
            Call::SaveBlotLanes {
                project,
                revision,
                membrane,
                lanes,
                marker_sizes,
                confirm,
            } => {
                let project = self.reads_project(&project, "save the lanes").await?;
                blocking(move || {
                    Ok(serde_json::to_value(blots::save_lanes(
                        &project,
                        revision,
                        membrane,
                        lanes,
                        marker_sizes,
                        confirm,
                    )?)?)
                })
                .await
            }
            Call::SaveBlotSamples {
                project,
                revision,
                samples,
            } => {
                let project = self.reads_project(&project, "save the samples").await?;
                blocking(move || {
                    Ok(serde_json::to_value(blots::save_samples(
                        &project, revision, samples,
                    )?)?)
                })
                .await
            }
            Call::MeasureBlotBands {
                project,
                revision,
                asks,
                fixes,
                background,
                confirm,
            } => {
                let project = self.reads_project(&project, "measure the bands").await?;
                blocking(move || {
                    Ok(serde_json::to_value(blots::measure_bands(
                        &project, revision, asks, fixes, background, confirm,
                    )?)?)
                })
                .await
            }
            Call::ReadBlotProfile {
                project,
                picture,
                lane,
            } => {
                let project = self.reads_project(&project, "read the profile").await?;
                blocking(move || {
                    Ok(serde_json::to_value(blots::read_profile(
                        &project, &picture, lane,
                    )?)?)
                })
                .await
            }
            Call::SaveBlotNormalise {
                project,
                revision,
                divide,
                show,
                reference,
                confirm,
            } => {
                let project = self.reads_project(&project, "even out the loading").await?;
                blocking(move || {
                    Ok(serde_json::to_value(blots::save_normalise(
                        &project, revision, divide, show, reference, confirm,
                    )?)?)
                })
                .await
            }
            Call::MakeBlotFigure {
                project,
                revision,
                options,
            } => {
                let project = self.reads_project(&project, "make the blot figure").await?;
                let id = uuid::Uuid::new_v4().simple().to_string();
                let stage = Stage::new(Path::new(&project), &self.stage_name(&id));
                blocking(move || {
                    Ok(serde_json::to_value(blots::make_figure(
                        &project, revision, options, &stage,
                    )?)?)
                })
                .await
            }
            Call::PreviewBlotFigure {
                project,
                revision,
                options,
            } => {
                let project = self
                    .reads_project(&project, "preview the blot figure")
                    .await?;
                blocking(move || {
                    Ok(serde_json::to_value(blots::preview_figure(
                        &project, revision, options,
                    )?)?)
                })
                .await
            }
            _ => unreachable!("not a Western blot call"),
        }
    }
}
