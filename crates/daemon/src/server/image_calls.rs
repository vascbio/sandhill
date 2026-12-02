//! The phase 1 image Guide and the standalone read-only image view.

use anyhow::ensure;
use sandhill_proto::*;

use super::*;
use crate::quick::images::{self, TileRequest, Work};

impl Daemon {
    pub(super) async fn image_call(&self, call: Call) -> Result<Value> {
        let record = self.install_record();
        let state = self.state.root().to_path_buf();
        match call {
            Call::FindImages { folder } => {
                blocking(move || {
                    Ok(serde_json::to_value(images::find(&files::resolve(
                        &folder,
                    )?)?)?)
                })
                .await
            }
            Call::CreateImaging {
                parent,
                name,
                folder,
                sheet,
            } => {
                self.guided_create(
                    GuidedKind::Immunofluorescence,
                    GuidedLanguage::R,
                    parent,
                    name,
                    vec![folder],
                    sheet,
                )
                .await
            }
            Call::PlanImagingTools => {
                let _gate = self.imaging_tools_gate.lock().await;
                let in_use = self
                    .terminals
                    .list()
                    .iter()
                    .any(|job| job.running && job.title == images::TOOLS_JOB);
                let mut state = blocking(move || images::review(&record)).await?;
                if in_use {
                    state.tools.in_use = true;
                    state.tools.installed = None;
                    state
                        .tools
                        .problems
                        .push("A job is already making or repairing sandhill-imaging.".into());
                }
                let review = if state.tools.problems.is_empty()
                    && matches!(
                        state.tools.plan.state,
                        ReadsToolsState::NotInstalled | ReadsToolsState::NeedsRepair
                    ) {
                    let token = uuid::Uuid::new_v4().simple().to_string();
                    state.tools.review = Some(token.clone());
                    Some((token, state.tools.plan.clone()))
                } else {
                    None
                };
                *self.imaging_tools_review.lock().unwrap() = review;
                Ok(serde_json::to_value(state)?)
            }
            Call::RunImagingTools { review } => {
                let _gate = self.imaging_tools_gate.lock().await;
                ensure!(
                    !self
                        .terminals
                        .list()
                        .iter()
                        .any(|job| job.running && job.title == images::TOOLS_JOB),
                    "A job is already making or repairing sandhill-imaging."
                );
                let (_, plan) = self
                    .imaging_tools_review
                    .lock()
                    .unwrap()
                    .take()
                    .filter(|(token, _)| token == &review)
                    .context("Review sandhill-imaging before making changes.")?;
                let executable = self.options.executable.clone();
                self.quick_job(move |log| {
                    crate::quick::install::launch(
                        &executable,
                        &record,
                        crate::quick::install::Job::ReadsTools(plan),
                        log,
                        images::TOOLS_JOB,
                    )
                })
                .await
            }
            Call::ReadImageSampleSheet { path, worksheet } => {
                blocking(move || {
                    Ok(serde_json::to_value(images::sample_sheet(
                        &files::resolve(&path)?,
                        worksheet.as_deref(),
                    )?)?)
                })
                .await
            }
            Call::ReadImages {
                project,
                allow_scheduler_node,
                channel_endings,
            } => {
                if let Some(endings) = channel_endings {
                    let path = self
                        .reads_project(&project, "change how channel files are joined")
                        .await?;
                    blocking(move || images::save_endings(&path, endings)).await?;
                }
                self.image_work(&project, Work::Read, allow_scheduler_node)
                    .await
            }
            Call::ChangeImagesFolder {
                project,
                revision,
                folder,
            } => {
                let project = self
                    .reads_project(&project, "change the analysis's images folder")
                    .await?;
                let folder = crate::files::resolve(&folder)?;
                blocking(move || {
                    Ok(serde_json::to_value(images::change_folder(
                        &project, revision, &folder,
                    )?)?)
                })
                .await
            }
            Call::CheckImages {
                project,
                allow_scheduler_node,
            } => {
                self.image_work(&project, Work::Quality, allow_scheduler_node)
                    .await
            }
            Call::SaveImages {
                project,
                revision,
                assignments,
                projection,
                field_choice,
                manual_pixel_um,
                without_brightness,
            } => {
                let project = self
                    .reads_project(&project, "confirm the microscope images")
                    .await?;
                blocking(move || {
                    Ok(serde_json::to_value(images::save_images(
                        &project,
                        revision,
                        assignments,
                        projection,
                        field_choice,
                        manual_pixel_um,
                        without_brightness,
                    )?)?)
                })
                .await
            }
            Call::SaveImageChannels {
                project,
                revision,
                markers,
            } => {
                let project = self
                    .reads_project(&project, "name the microscope channels")
                    .await?;
                blocking(move || {
                    Ok(serde_json::to_value(images::save_channels(
                        &project, revision, markers,
                    )?)?)
                })
                .await
            }
            Call::SaveImageSamples {
                project,
                revision,
                samples,
            } => {
                let project = self
                    .reads_project(&project, "save the image samples")
                    .await?;
                blocking(move || {
                    Ok(serde_json::to_value(images::save_samples(
                        &project, revision, samples,
                    )?)?)
                })
                .await
            }
            Call::SaveImageQuality {
                project,
                revision,
                settings_confirmed,
                exclude_autofluorescence,
            } => {
                let project = self
                    .reads_project(&project, "save the image quality choices")
                    .await?;
                blocking(move || {
                    Ok(serde_json::to_value(images::save_quality(
                        &project,
                        revision,
                        settings_confirmed,
                        exclude_autofluorescence,
                    )?)?)
                })
                .await
            }
            Call::SetImageExclusion {
                project,
                revision,
                field,
                reason,
            } => {
                let project = self
                    .reads_project(&project, "change which fields are used")
                    .await?;
                blocking(move || {
                    Ok(serde_json::to_value(images::set_exclusion(
                        &project, revision, &field, reason,
                    )?)?)
                })
                .await
            }
            Call::OpenImage { source } => {
                let _limit = self.image_readers.acquire().await?;
                blocking(move || {
                    Ok(serde_json::to_value(images::open(
                        &record, &state, &source,
                    )?)?)
                })
                .await
            }
            Call::ReadImageTile {
                source,
                layer,
                channel,
                level,
                x,
                y,
            } => {
                let _limit = self.image_readers.acquire().await?;
                let request = TileRequest {
                    layer,
                    channel,
                    level,
                    x,
                    y,
                };
                let (file, width, height) =
                    blocking(move || images::tile(&record, &state, &source, request)).await?;
                let url = self.pages.serve(&file).await?;
                Ok(serde_json::to_value(ImageTile {
                    url,
                    width,
                    height,
                    encoding: "f64le".into(),
                })?)
            }
            Call::ReadImagePixel {
                source,
                layer,
                x,
                y,
            } => {
                let _limit = self.image_readers.acquire().await?;
                blocking(move || {
                    Ok(serde_json::to_value(images::pixel(
                        &record, &state, &source, layer, x, y,
                    )?)?)
                })
                .await
            }
            Call::ImageDisplayStorage { project } => {
                let project = PathBuf::from(projects::normalize(&project)?);
                blocking(move || Ok(json!({ "bytes":images::storage(&project)? }))).await
            }
            Call::DeleteImageDisplays { project } => {
                let project = self
                    .reads_project(&project, "delete the image display copies")
                    .await?;
                let _limit = self.image_readers.acquire_many(4).await?;
                blocking(move || Ok(json!({ "bytes":images::delete_storage(&project)? }))).await
            }
            _ => unreachable!("image calls are routed here"),
        }
    }

    async fn image_work(
        &self,
        path: &str,
        task: Work,
        allow_scheduler_node: bool,
    ) -> Result<Value> {
        ensure!(
            allow_scheduler_node || images::scheduler().is_none(),
            "Confirm that this node allows image processing before starting."
        );
        let project = self
            .reads_project(path, "process images in this project")
            .await?;
        let _gate = self.imaging_tools_gate.lock().await;
        let running = self.terminals.list().iter().any(|job| {
            job.running
                && job.project.as_deref().map(Path::new) == Some(project.as_path())
                && [Work::Read.title(), Work::Quality.title()].contains(&job.title.as_str())
        });
        ensure!(!running, "An image job is already running here.");
        let record = self.install_record();
        let executable = self.options.executable.clone();
        blocking({
            let project = project.clone();
            move || images::can_run(&project, task)
        })
        .await?;
        self.quick_job(move |log| {
            let path = project.to_string_lossy().into_owned();
            let mut launch = crate::quick::install::launch(
                &executable,
                &record,
                crate::quick::install::Job::Images(task, project),
                log,
                task.title(),
            )?;
            launch.project = Some(path);
            Ok(launch)
        })
        .await
    }
}
