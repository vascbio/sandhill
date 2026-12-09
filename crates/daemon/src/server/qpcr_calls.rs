//! The RT-qPCR Guide's calls: all run on this device, in the background
//! program itself, with no R and no job.

use sandhill_proto::*;

use super::*;
use crate::quick::qpcr;

impl Daemon {
    pub(super) async fn qpcr_call(&self, call: Call) -> Result<Value> {
        match call {
            Call::FindQpcr { folder } => {
                blocking(move || {
                    Ok(serde_json::to_value(qpcr::find(&files::resolve(
                        &folder,
                    )?)?)?)
                })
                .await
            }
            Call::CreateQpcr {
                parent,
                name,
                folder,
            } => {
                self.guided_create(
                    GuidedKind::Rtqpcr,
                    GuidedLanguage::R,
                    parent,
                    name,
                    vec![folder],
                    None,
                )
                .await
            }
            Call::AddQpcrExports { project, folder } => {
                let project = self.reads_project(&project, "add the exports").await?;
                blocking(move || {
                    Ok(serde_json::to_value(qpcr::add_exports(
                        &project,
                        &files::resolve(&folder)?,
                    )?)?)
                })
                .await
            }
            Call::ReadQpcr { project } => {
                let project = self.reads_project(&project, "read the plates").await?;
                blocking(move || Ok(serde_json::to_value(qpcr::read_project(&project)?)?)).await
            }
            Call::SaveQpcrPlates {
                project,
                revision,
                edits,
                confirm,
            } => {
                let project = self.reads_project(&project, "save the plates").await?;
                blocking(move || {
                    Ok(serde_json::to_value(qpcr::save_plates(
                        &project, revision, edits, confirm,
                    )?)?)
                })
                .await
            }
            Call::SaveQpcrTargets {
                project,
                revision,
                targets,
            } => {
                let project = self.reads_project(&project, "save the targets").await?;
                blocking(move || {
                    Ok(serde_json::to_value(qpcr::save_targets(
                        &project, revision, targets,
                    )?)?)
                })
                .await
            }
            Call::SaveQpcrSamples {
                project,
                revision,
                samples,
            } => {
                let project = self.reads_project(&project, "save the samples").await?;
                blocking(move || {
                    Ok(serde_json::to_value(qpcr::save_samples(
                        &project, revision, samples,
                    )?)?)
                })
                .await
            }
            Call::SaveQpcrWells {
                project,
                revision,
                left_out,
                confirm,
            } => {
                let project = self
                    .reads_project(&project, "save the wells left out")
                    .await?;
                blocking(move || {
                    Ok(serde_json::to_value(qpcr::save_wells(
                        &project, revision, left_out, confirm,
                    )?)?)
                })
                .await
            }
            Call::SaveQpcrReferences {
                project,
                revision,
                used,
                confirm,
            } => {
                let project = self
                    .reads_project(&project, "save the reference genes")
                    .await?;
                blocking(move || {
                    Ok(serde_json::to_value(qpcr::save_references(
                        &project, revision, used, confirm,
                    )?)?)
                })
                .await
            }
            _ => unreachable!("not an RT-qPCR call"),
        }
    }
}
