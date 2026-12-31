//! The image Guide and the standalone read-only image view.

use anyhow::ensure;
use sandhill_proto::*;

use super::*;
use crate::quick::approved::{By, Job};
use crate::quick::images::{self, TileRequest, Tools, Work};

fn same_image_project(job: &TerminalInfo, project: &Path, resolved: &Path) -> bool {
    job.project.as_deref().map(Path::new).is_some_and(|path| {
        path == project || path.canonicalize().is_ok_and(|path| path == resolved)
    })
}

impl Daemon {
    /// The steps that an agent can ask for too: `connection` says who
    /// starts them.
    pub(super) async fn image_step(self: &Arc<Self>, call: Call, connection: u64) -> Result<Value> {
        let (project, work, allow_scheduler_node, author) = match call {
            Call::CheckImages {
                project,
                allow_scheduler_node,
                author,
            } => (project, Work::Quality, allow_scheduler_node, author),
            Call::FindImageCells {
                project,
                revision,
                settings,
                trial,
                replace_fixes,
                allow_scheduler_node,
                author,
            } => {
                let work = Work::Find(revision, settings, trial, replace_fixes);
                (project, work, allow_scheduler_node, author)
            }
            Call::CompareImageGroups {
                project,
                revision,
                comparison,
                allow_scheduler_node,
                author,
            } => {
                let work = Work::Compare(revision, Box::new(comparison));
                (project, work, allow_scheduler_node, author)
            }
            _ => unreachable!("not a step of Immunofluorescence"),
        };
        let agent = author.map(|author| (author, connection));
        self.image_work(&project, work, allow_scheduler_node, agent)
            .await
    }

    pub(super) async fn image_call(self: &Arc<Self>, call: Call) -> Result<Value> {
        let record = self.install_record();
        let state = self.state.root().to_path_buf();
        let nucleus = matches!(&call, Call::ReadImageNucleusOutlines { .. });
        let preview_qupath = matches!(&call, Call::PlanImageQuPathImport { .. });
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
            Call::PlanImagingTools
            | Call::PlanImageCellTools { .. }
            | Call::PlanImagingAddon { .. } => {
                let _gate = self.imaging_tools_gate.lock().await;
                let tools = match call {
                    Call::PlanImageCellTools { finder } => Tools::for_finder(finder),
                    Call::PlanImagingAddon {
                        addon: ImagingAddon::BioFormats,
                    } => Tools::BioFormats,
                    Call::PlanImagingAddon {
                        addon: ImagingAddon::Nvidia,
                    } => Tools::Nvidia,
                    _ => Tools::Readers,
                };
                let in_use = self
                    .terminals
                    .list()
                    .iter()
                    .any(|job| job.running && job.title == images::TOOLS_JOB);
                let (mut review, install) = blocking(move || tools.review(&record)).await?;
                let state = &mut review.imaging;
                if in_use {
                    state.tools.in_use = true;
                    state.tools.installed = None;
                    state
                        .tools
                        .problems
                        .push("A job is already making or repairing sandhill-imaging.".into());
                }
                let approval = if state.tools.problems.is_empty()
                    && matches!(
                        state.tools.plan.state,
                        ReadsToolsState::NotInstalled | ReadsToolsState::NeedsRepair
                    ) {
                    let token = uuid::Uuid::new_v4().simple().to_string();
                    state.tools.review = Some(token.clone());
                    Some((token, install, state.tools.plan.clone()))
                } else {
                    None
                };
                *self.imaging_tools_review.lock().unwrap() = approval;
                let mut reply = serde_json::to_value(review)?;
                if tools == Tools::Nvidia {
                    reply["nvidia"] = images::graphics_review();
                }
                Ok(reply)
            }
            Call::ImageToolsProgress => {
                let running = self
                    .terminals
                    .list()
                    .iter()
                    .any(|job| job.running && job.title == images::TOOLS_JOB);
                blocking(move || Tools::progress(&record, running)).await
            }
            Call::DownloadImageToolsBundle { target } => {
                let (path, checksum) = images::transfer::download_paths(&record);
                let executable = self.options.executable.clone();
                let installing = self
                    .quick_job_started({
                        let path = path.clone();
                        let checksum = checksum.clone();
                        move |log| {
                            crate::quick::install::launch(
                                &executable,
                                &record,
                                crate::quick::install::Job::ImageToolsBundle(
                                    target, path, checksum,
                                ),
                                log,
                                "Download imaging cell-finder tools",
                            )
                        }
                    })
                    .await?;
                Ok(serde_json::to_value(ImageToolsDownload {
                    installing,
                    path: path.to_string_lossy().into_owned(),
                    checksum_file: checksum.to_string_lossy().into_owned(),
                })?)
            }
            Call::ReceiveImageToolsBundle {
                review,
                size,
                offset,
                data,
            } => {
                let _gate = self.imaging_tools_gate.lock().await;
                ensure!(
                    self.imaging_tools_review
                        .lock()
                        .unwrap()
                        .as_ref()
                        .is_some_and(
                            |(token, tools, _)| token == &review && tools.bundle_target().is_some()
                        ),
                    "Review sandhill-imaging before sending a cell-finder bundle."
                );
                blocking(move || {
                    Ok(serde_json::to_value(images::transfer::receive(
                        &record, &review, size, offset, &data,
                    )?)?)
                })
                .await
            }
            Call::RunImagingTools { ref review }
            | Call::RunImagingToolsFromFile { ref review, .. } => {
                let _gate = self.imaging_tools_gate.lock().await;
                ensure!(
                    !self
                        .terminals
                        .list()
                        .iter()
                        .any(|job| job.running && job.title == images::TOOLS_JOB),
                    "A job is already making or repairing sandhill-imaging."
                );
                let (_, tools, plan) = self
                    .imaging_tools_review
                    .lock()
                    .unwrap()
                    .take()
                    .filter(|(token, ..)| token == review)
                    .context("Review sandhill-imaging before making changes.")?;
                let (model_file, bundle_sha256) = match call {
                    Call::RunImagingToolsFromFile {
                        model_file,
                        bundle_sha256,
                        ..
                    } => (Some(crate::files::resolve(&model_file)?), bundle_sha256),
                    _ => (None, None),
                };
                let executable = self.options.executable.clone();
                self.quick_job(move |log| {
                    crate::quick::install::launch(
                        &executable,
                        &record,
                        crate::quick::install::Job::ImagingTools(
                            tools,
                            plan,
                            model_file,
                            bundle_sha256,
                        ),
                        log,
                        images::TOOLS_JOB,
                    )
                })
                .await
            }
            Call::SetImageCellMarkers {
                project,
                revision,
                markers,
            } => {
                let project = self
                    .reads_project(&project, "choose markers to measure in cells")
                    .await?;
                blocking(move || {
                    Ok(serde_json::to_value(images::set_markers(
                        &project, revision, markers,
                    )?)?)
                })
                .await
            }
            Call::TryOtherImageFields {
                project,
                revision,
                allow_scheduler_node,
            } => {
                self.image_work(
                    &project,
                    Work::TryOtherFields(revision),
                    allow_scheduler_node,
                    None,
                )
                .await
            }
            Call::ReadImageOutlines {
                project,
                field,
                trial,
                level,
                x,
                y,
                threshold,
                second_threshold,
                classical_trial,
            }
            | Call::ReadImageNucleusOutlines {
                project,
                field,
                trial,
                level,
                x,
                y,
                threshold,
                second_threshold,
                classical_trial,
            } => {
                let project = self.reads_project(&project, "read cell outlines").await?;
                let _limit = self.image_readers.acquire().await?;
                let (file, width, height) = blocking(move || {
                    images::outlines(
                        &record,
                        &project,
                        images::OutlineRequest {
                            field,
                            trial,
                            classical_trial,
                            at: [level, x, y],
                            thresholds: [threshold, second_threshold],
                            nucleus,
                        },
                    )
                })
                .await?;
                let url = self.pages.serve(&file).await?;
                Ok(serde_json::to_value(ImageTile {
                    url,
                    width,
                    height,
                    encoding: "u32le".into(),
                })?)
            }
            Call::ReadImageCellDetails {
                project,
                revision,
                field,
                cell,
                trial,
                classical_trial,
            } => {
                let project = self
                    .reads_project(&project, "read cell measurements")
                    .await?;
                let _limit = self.image_readers.acquire().await?;
                blocking(move || {
                    Ok(serde_json::to_value(images::cell_details(
                        &project,
                        revision,
                        &field,
                        cell,
                        trial,
                        classical_trial,
                    )?)?)
                })
                .await
            }
            Call::ReadImageFoundCells { project, revision } => {
                let project = self.reads_project(&project, "read the cells table").await?;
                let _limit = self.image_readers.acquire().await?;
                blocking(move || {
                    Ok(serde_json::to_value(images::found_cells(
                        &record, &project, revision,
                    )?)?)
                })
                .await
            }
            Call::EditImageCells {
                project,
                revision,
                field,
                corrections,
            } => {
                let project = self
                    .reads_project(&project, "correct cell outlines")
                    .await?;
                blocking(move || {
                    Ok(serde_json::to_value(images::edit(
                        &record,
                        &project,
                        revision,
                        &field,
                        &corrections,
                    )?)?)
                })
                .await
            }
            Call::UndoImageCellFix {
                ref project,
                revision,
            }
            | Call::UndoListedImageCellFix {
                ref project,
                revision,
                ..
            } => {
                let selected = match &call {
                    Call::UndoListedImageCellFix { field, index, .. } => {
                        Some((field.clone(), *index))
                    }
                    _ => None,
                };
                let project = self.reads_project(project, "undo a cell fix").await?;
                blocking(move || {
                    Ok(serde_json::to_value(images::undo(
                        &record, &project, revision, selected,
                    )?)?)
                })
                .await
            }
            Call::RefreshImageCheckPatches { project, revision } => {
                let project = self
                    .reads_project(&project, "choose new cell check patches")
                    .await?;
                blocking(move || {
                    Ok(serde_json::to_value(images::refresh_patches(
                        &project, revision,
                    )?)?)
                })
                .await
            }
            Call::ConfirmImageCells {
                project,
                revision,
                hand_counts,
            } => {
                let project = self.reads_project(&project, "confirm the cells").await?;
                blocking(move || {
                    Ok(serde_json::to_value(images::confirm(
                        &record,
                        &project,
                        revision,
                        &hand_counts,
                    )?)?)
                })
                .await
            }
            Call::ImageCellProgress { project } => {
                let project = self
                    .reads_project(&project, "read the cell job progress")
                    .await?;
                let resolved = project.canonicalize()?;
                let running = self.terminals.list().iter().any(|job| {
                    job.running
                        && matches!(
                            job.title.as_str(),
                            "Find cells in microscope images" | "Try finding cells on a few fields"
                        )
                        && same_image_project(job, &project, &resolved)
                });
                blocking(move || images::progress(&project, running)).await
            }
            Call::PlanImageComparison { project, revision } => {
                let project = self
                    .reads_project(&project, "review image comparisons")
                    .await?;
                blocking(move || images::comparison_plan(&project, revision)).await
            }
            Call::ReadImageSampleShares { project, revision } => {
                let project = self
                    .reads_project(&project, "read per-sample positive shares")
                    .await?;
                let _limit = self.image_readers.acquire().await?;
                blocking(move || {
                    Ok(serde_json::to_value(images::read_sample_shares(
                        &record, &project, revision,
                    )?)?)
                })
                .await
            }
            Call::ImageThresholds {
                project,
                revision,
                groups_hidden,
                thresholds,
            } => {
                let project = self
                    .reads_project(&project, "read marker thresholds")
                    .await?;
                let _limit = self.image_readers.acquire().await?;
                blocking(move || {
                    Ok(serde_json::to_value(images::thresholds(
                        &record,
                        &project,
                        revision,
                        groups_hidden.unwrap_or(true),
                        &thresholds,
                    )?)?)
                })
                .await
            }
            Call::SaveImageThresholds {
                dab_bands,
                project,
                revision,
                groups_hidden,
                thresholds,
                double_positive,
            } => {
                let project = self
                    .reads_project(&project, "save marker thresholds")
                    .await?;
                blocking(move || {
                    Ok(serde_json::to_value(images::save_thresholds(
                        &record,
                        &project,
                        revision,
                        groups_hidden,
                        &thresholds,
                        double_positive,
                        dab_bands,
                    )?)?)
                })
                .await
            }
            Call::SetImageAreaMarkers {
                project,
                revision,
                markers,
            } => {
                let project = self
                    .reads_project(&project, "choose markers for areas and vessels")
                    .await?;
                blocking(move || {
                    Ok(serde_json::to_value(images::areas::set_markers(
                        &project, revision, markers,
                    )?)?)
                })
                .await
            }
            Call::SaveImageRegions {
                project,
                revision,
                regions,
            } => {
                let project = self
                    .reads_project(&project, "save regions in microscope images")
                    .await?;
                blocking(move || {
                    Ok(serde_json::to_value(images::areas::save_regions(
                        &project, revision, regions,
                    )?)?)
                })
                .await
            }
            Call::SaveImageVesselSquares {
                project,
                revision,
                channel,
                squares,
            } => {
                let project = self
                    .reads_project(&project, "place vessel counting squares")
                    .await?;
                blocking(move || {
                    Ok(serde_json::to_value(images::areas::vessel_count::save(
                        &project, revision, channel, squares,
                    )?)?)
                })
                .await
            }
            Call::ReadImageVesselSquareCounts {
                project,
                revision,
                channel,
            } => {
                let project = PathBuf::from(projects::normalize(&project)?);
                let _limit = self.image_readers.acquire().await?;
                blocking(move || {
                    images::areas::vessel_count::read_counts(&record, &project, revision, channel)
                })
                .await
            }
            Call::ConfirmImageVesselSquares {
                project,
                revision,
                channel,
                counts,
            } => {
                let project = self
                    .reads_project(&project, "confirm vessel hand counts")
                    .await?;
                let _limit = self.image_readers.acquire().await?;
                blocking(move || {
                    Ok(serde_json::to_value(images::areas::vessel_count::confirm(
                        &record, &project, revision, channel, counts,
                    )?)?)
                })
                .await
            }
            Call::SaveImageSingleStains {
                project,
                revision,
                single_stains,
            } => {
                let project = self
                    .reads_project(&project, "save the single-stained controls")
                    .await?;
                blocking(move || {
                    Ok(serde_json::to_value(
                        images::calibration::save_single_stains(&project, revision, single_stains)?,
                    )?)
                })
                .await
            }
            Call::CalibrateImages {
                project,
                revision,
                settings,
                allow_scheduler_node,
            } => {
                self.image_work(
                    &project,
                    Work::Calibrate(revision, settings),
                    allow_scheduler_node,
                    None,
                )
                .await
            }
            Call::ReadImageBleedScatter {
                project,
                revision,
                source_channel,
                receiving_channel,
                field,
            } => {
                let project = PathBuf::from(projects::normalize(&project)?);
                blocking(move || {
                    images::calibration::scatter(
                        &project,
                        revision,
                        [source_channel, receiving_channel],
                        field.as_deref(),
                    )
                })
                .await
            }
            Call::ReadImageBleedPreviewTile {
                project,
                revision,
                field,
                source_channel,
                receiving_channel,
                level,
                x,
                y,
            } => {
                let project = PathBuf::from(projects::normalize(&project)?);
                let _limit = self.image_readers.acquire().await?;
                let request = TileRequest {
                    layer: ImageLayer::Finding,
                    channel: receiving_channel,
                    level,
                    x,
                    y,
                };
                let (file, width, height) = blocking(move || {
                    images::calibration::tile(
                        &record,
                        &project,
                        revision,
                        &field,
                        request,
                        Some(source_channel),
                    )
                })
                .await?;
                let url = self.pages.serve(&file).await?;
                Ok(serde_json::to_value(ImageTile {
                    url,
                    width,
                    height,
                    encoding: "f64le".into(),
                })?)
            }
            Call::ReadImageCalibrationTile {
                project,
                revision,
                field,
                layer,
                channel,
                level,
                x,
                y,
            } => {
                let project = PathBuf::from(projects::normalize(&project)?);
                let _limit = self.image_readers.acquire().await?;
                let request = TileRequest {
                    layer,
                    channel,
                    level,
                    x,
                    y,
                };
                let (file, width, height) = blocking(move || {
                    images::calibration::tile(&record, &project, revision, &field, request, None)
                })
                .await?;
                let url = self.pages.serve(&file).await?;
                Ok(serde_json::to_value(ImageTile {
                    url,
                    width,
                    height,
                    encoding: "f64le".into(),
                })?)
            }
            Call::PlanImageAreas {
                project,
                revision,
                groups_hidden,
                settings,
                thresholds,
            } => {
                let project = PathBuf::from(projects::normalize(&project)?);
                let _limit = self.image_readers.acquire().await?;
                let request = images::areas::AreaRequest {
                    settings,
                    thresholds,
                    groups_hidden: groups_hidden.unwrap_or(true),
                };
                blocking(move || images::areas::plan(&record, &project, revision, &request)).await
            }
            Call::MeasureImageAreas {
                project,
                revision,
                groups_hidden,
                settings,
                thresholds,
                allow_scheduler_node,
            } => {
                let request = images::areas::AreaRequest {
                    settings,
                    thresholds,
                    groups_hidden: groups_hidden.unwrap_or(true),
                };
                self.image_work(
                    &project,
                    Work::Areas(revision, request),
                    allow_scheduler_node,
                    None,
                )
                .await
            }
            Call::ReadImageAreaProgress { project } => {
                let project = PathBuf::from(projects::normalize(&project)?);
                let resolved = project.canonicalize()?;
                let running = self.terminals.list().iter().any(|job| {
                    job.running
                        && job.title == sandhill_proto::MEASURE_AREAS_JOB
                        && same_image_project(job, &project, &resolved)
                });
                blocking(move || images::areas::progress(&project, running)).await
            }
            Call::PrepareImageTissue {
                project,
                revision,
                settings,
                fields,
                allow_scheduler_node,
            } => {
                self.image_work(
                    &project,
                    Work::Tissue(revision, settings, fields),
                    allow_scheduler_node,
                    None,
                )
                .await
            }
            Call::ReadImageTissuePreviewTile {
                project,
                revision,
                field,
                level,
                x,
                y,
            } => {
                let project = PathBuf::from(projects::normalize(&project)?);
                let _limit = self.image_readers.acquire().await?;
                let request = images::areas::OverlayRequest {
                    layer: ImageAreaLayer::Tissue,
                    channel: None,
                    level,
                    x,
                    y,
                };
                let (file, width, height) = blocking(move || {
                    images::areas::preview::tissue_tile(
                        &record, &project, revision, &field, &request,
                    )
                })
                .await?;
                let url = self.pages.serve(&file).await?;
                Ok(serde_json::to_value(ImageTile {
                    url,
                    width,
                    height,
                    encoding: "u32le".into(),
                })?)
            }
            Call::ReadImageAreaLineTile {
                project,
                revision,
                field,
                settings,
                threshold,
                level,
                x,
                y,
            } => {
                let project = PathBuf::from(projects::normalize(&project)?);
                let _limit = self.image_readers.acquire().await?;
                let request = images::areas::preview::DraftRequest {
                    settings,
                    threshold,
                    level,
                    x,
                    y,
                };
                let (bytes, width, height) = blocking(move || {
                    images::areas::preview::draft_tile(
                        &record, &project, revision, &field, &request,
                    )
                })
                .await?;
                let url = self.pages.serve_image_preview(&bytes).await?;
                Ok(serde_json::to_value(ImageTile {
                    url,
                    width,
                    height,
                    encoding: "u32le".into(),
                })?)
            }
            Call::ReadImageAreaOverlay {
                project,
                revision,
                field,
                layer,
                channel,
                level,
                x,
                y,
            } => {
                let project = PathBuf::from(projects::normalize(&project)?);
                let _limit = self.image_readers.acquire().await?;
                let request = images::areas::OverlayRequest {
                    layer,
                    channel,
                    level,
                    x,
                    y,
                };
                let (file, width, height) = blocking(move || {
                    images::areas::overlay(&record, &project, revision, &field, &request)
                })
                .await?;
                let url = self.pages.serve(&file).await?;
                Ok(serde_json::to_value(ImageTile {
                    url,
                    width,
                    height,
                    encoding: "u32le".into(),
                })?)
            }
            Call::ImportImageQuPath {
                project,
                revision,
                field,
                geojson,
                measurements,
                exclude,
                class_regions,
            }
            | Call::PlanImageQuPathImport {
                project,
                revision,
                field,
                geojson,
                measurements,
                exclude,
                class_regions,
            } => {
                let project = if preview_qupath {
                    PathBuf::from(projects::normalize(&project)?)
                } else {
                    self.reads_project(&project, "import QuPath objects and measurements")
                        .await?
                };
                blocking(move || {
                    let geojson = files::resolve(&geojson)?;
                    let measurements = measurements.as_deref().map(files::resolve).transpose()?;
                    images::qupath::import(
                        &record,
                        &project,
                        revision,
                        images::qupath::Import {
                            field: &field,
                            geojson: &geojson,
                            measurements: measurements.as_deref(),
                            exclude,
                            class_regions,
                        },
                        preview_qupath,
                    )
                })
                .await
            }
            Call::ApplyImageQuPath {
                project,
                revision,
                field,
                use_detections,
                complete,
                settings,
            } => {
                let project = self
                    .reads_project(&project, "apply the QuPath object changes")
                    .await?;
                blocking(move || {
                    Ok(serde_json::to_value(images::apply_qupath(
                        &record,
                        &project,
                        revision,
                        &field,
                        use_detections,
                        complete,
                        settings,
                    )?)?)
                })
                .await
            }
            Call::UndoImageQuPathRegion {
                project,
                revision,
                fix,
            } => {
                let project = self
                    .reads_project(&project, "undo the QuPath region fix")
                    .await?;
                blocking(move || {
                    Ok(serde_json::to_value(images::qupath::undo_region(
                        &project,
                        revision,
                        fix.parse()?,
                    )?)?)
                })
                .await
            }
            Call::PlanImageQuPathExport {
                project,
                revision,
                fields,
                include,
                into,
            } => {
                let project = PathBuf::from(projects::normalize(&project)?);
                let _limit = self.image_readers.acquire().await?;
                blocking(move || {
                    let into = into
                        .as_deref()
                        .map(|path| images::qupath::destination(&project, path))
                        .transpose()?;
                    images::qupath::plan_export(
                        &record,
                        &project,
                        revision,
                        &fields,
                        &include,
                        into.as_deref(),
                    )
                })
                .await
            }
            Call::ExportImageQuPathInto {
                project,
                revision,
                fields,
                include,
                into,
            } => {
                let project = self
                    .reads_project(&project, "export fields for QuPath")
                    .await?;
                let destination = images::qupath::destination(&project, &into)?;
                self.trusted(vec![destination.clone()], "save the QuPath export")
                    .await?;
                blocking(move || {
                    images::qupath::export_fields(
                        &record,
                        &project,
                        revision,
                        &fields,
                        &include,
                        Some(&destination),
                    )
                })
                .await
            }
            Call::ExportImageQuPathFields {
                project,
                revision,
                fields,
                include,
            } => {
                let project = self
                    .reads_project(&project, "export fields for QuPath")
                    .await?;
                blocking(move || {
                    images::qupath::export_fields(
                        &record, &project, revision, &fields, &include, None,
                    )
                })
                .await
            }
            Call::ExportImageQuPath {
                project,
                revision,
                field,
                include,
            } => {
                let project = self
                    .reads_project(&project, "export QuPath objects and measurements")
                    .await?;
                blocking(move || {
                    images::qupath::export(&record, &project, revision, &field, &include)
                })
                .await
            }
            Call::PreviewImageSuperPlots {
                project,
                revision,
                comparison,
                allow_scheduler_node,
            } => {
                ensure!(
                    allow_scheduler_node || images::scheduler().is_none(),
                    "Confirm that this node allows image processing before starting."
                );
                let project = self
                    .reads_project(&project, "preview the SuperPlots")
                    .await?;
                // One image job at a time, as `image_work` keeps it: the
                // preview waits at the same gate and holds it while R draws,
                // so a comparison asked for meanwhile starts once the
                // preview has let go of the work lock, never against it;
                // and a preview while a job runs is refused as that job's
                // own start would be.
                let _gate = self.imaging_tools_gate.lock().await;
                ensure!(
                    self.running_image_jobs(&project)?.is_empty(),
                    "An image job is already running here."
                );
                let record = self.install_record();
                blocking(move || {
                    Ok(serde_json::to_value(images::preview_superplots(
                        &record,
                        &project,
                        revision,
                        &comparison,
                    )?)?)
                })
                .await
            }
            Call::ReportImageCells {
                project,
                revision,
                fields,
                allow_scheduler_node,
            } => {
                self.image_work(
                    &project,
                    Work::Report(revision, fields, None),
                    allow_scheduler_node,
                    None,
                )
                .await
            }
            Call::ReportImagePaper {
                project,
                revision,
                fields,
                vessel_channel,
                allow_scheduler_node,
            } => {
                self.image_work(
                    &project,
                    Work::Report(revision, fields, vessel_channel),
                    allow_scheduler_node,
                    None,
                )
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
                self.image_work(&project, Work::Read, allow_scheduler_node, None)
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
            Call::SaveImages {
                project,
                revision,
                assignments,
                projection,
                field_choice,
                manual_pixel_um,
                pixel_for_all,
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
                        (manual_pixel_um, pixel_for_all),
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
                        &record,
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
            Call::PlanImageDisplayPyramid { source, channel } => {
                let _limit = self.image_readers.acquire().await?;
                blocking(move || {
                    images::display_request(&record, &state, &source, channel, false, false)
                })
                .await
            }
            Call::PrepareImageDisplayPyramid {
                source,
                channel,
                approved,
            } => {
                let _limit = self.image_readers.acquire().await?;
                if let ImageSource::Analysis { project, .. } = &source {
                    self.reads_project(project, "prepare the image channel display")
                        .await?;
                }
                blocking(move || {
                    images::display_request(&record, &state, &source, channel, true, approved)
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

    /// The image jobs running in `project`.
    fn running_image_jobs(&self, project: &Path) -> Result<Vec<String>> {
        let resolved = project.canonicalize()?;
        Ok(self
            .terminals
            .list()
            .into_iter()
            .filter(|job| {
                job.running
                    && Work::is_title(&job.title)
                    && same_image_project(job, project, &resolved)
            })
            .map(|job| job.id)
            .collect())
    }

    pub(super) async fn image_work(
        self: &Arc<Self>,
        path: &str,
        task: Work,
        allow_scheduler_node: bool,
        agent: Option<(GuideAuthor, u64)>,
    ) -> Result<Value> {
        ensure!(
            allow_scheduler_node || images::scheduler().is_none(),
            "Confirm that this node allows image processing before starting."
        );
        let project = self
            .reads_project(path, "process images in this project")
            .await?;
        let named = project.to_string_lossy().into_owned();
        self.no_newer_run(&named)?;
        let step = task.run_of();
        let of_a_card = agent.as_ref().map(|(author, on)| (author, *on));
        self.approved_for(&named, step, of_a_card).await?;
        let _gate = self.imaging_tools_gate.lock().await;
        let running = self.running_image_jobs(&project)?;
        if !running.is_empty() {
            let ended = matches!(task, Work::Areas(..) | Work::Tissue(..))
                && tokio::time::timeout(images::AREA_HANDOFF, async {
                    while running
                        .iter()
                        .any(|id| self.terminals.info(id).is_ok_and(|job| job.running))
                    {
                        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                    }
                })
                .await
                .is_ok();
            ensure!(ended, "An image job is already running here.");
        }
        let record = self.install_record();
        let executable = self.options.executable.clone();
        let number = blocking({
            let project = project.clone();
            let task = task.clone();
            move || {
                images::can_run(&project, &task)?;
                images::starts(&project, &task)?;
                Ok(crate::quick::number::of(&project))
            }
        })
        .await?;
        let path = named.clone();
        let mut job = Job::default();
        if let Some(step) = step {
            job.before = self.step_runs_in(&named, step).await;
        }
        let by = By::Job(job);
        if let Some(step) = step {
            self.approved_step_begins(&named, step, of_a_card, by.clone())
                .await?;
        }
        let author = agent.map(|(author, _)| author);
        let started = self.quick_job_started(move |log| {
            let title = task.title();
            let mut launch = crate::quick::install::launch(
                &executable,
                &record,
                crate::quick::install::Job::Images(task, project, author, number),
                log,
                title,
            )?;
            launch.project = Some(path);
            Ok(launch)
        });
        match started.await {
            Ok(started) => {
                let (job, log) = (started.job.id.clone(), PathBuf::from(&started.log));
                self.approved_job_started(&named, job, log).await;
                if let Some(step) = step {
                    self.image_run_begins(&named, step, &started.job);
                }
                Ok(serde_json::to_value(started)?)
            }
            Err(err) => {
                self.approved_step_put_back(&named, &by).await;
                Err(err)
            }
        }
    }
}
