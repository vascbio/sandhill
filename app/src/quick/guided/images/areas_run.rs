//! Phase 3's calls from the workbench (`docs/protocol.md`, Areas and
//! vessels): Channels' area choices saved after the cell markers, Image
//! quality's corrections and regions, Positive areas' lines and its
//! measure, the saved tables read for the results, and QuPath's files in
//! and out. Every save carries the latest revision; every job is followed
//! like phase 1's, and the record is read again when it ends.

use sandhill_proto::{
    Call, CellMarkerUse, CellThreshold, CellThresholdMethod, FileText, GuidedAnalysis,
    GuidedImaging, GuidedStepId, ImageAreaMarker, ImageCalibration, ImageChannelUse, ImageRegion,
};

use super::Work;
use super::area_facts::{self, AreaPlan, AreaTables};
use super::areas::{
    AreaChoice, AreaPick, AreasGuide, Correction, QuPathFile, QuPathIn, QuPathOut, QuPathPreview,
    Suggested, guesses,
};
use super::cells::LineDraft;
use crate::workbench::Workbench;

impl Workbench {
    pub(super) fn areas_update(&self, f: impl FnOnce(&mut AreasGuide)) {
        self.guide.images.update(|g| f(&mut g.areas));
    }

    pub(super) fn areas_with<T>(&self, f: impl FnOnce(&AreasGuide) -> T) -> T {
        self.guide.images.with_untracked(|g| f(&g.areas))
    }

    /// The project, the latest revision and "allowed on this node".
    pub(super) fn areas_target(&self) -> Option<(String, u64, bool)> {
        let project = self.project_path()?;
        self.guide.images.with_untracked(|g| {
            Some((
                project,
                g.imaging.as_ref().map(|i| i.revision)?,
                g.allow_node,
            ))
        })
    }

    /// `areas_target` for a save or a run: none while the last one's
    /// revision is still on its way (`ImagesGuide::waiting`).
    pub(super) fn areas_send_target(&self) -> Option<(String, u64, bool)> {
        let project = self.project_path()?;
        self.guide
            .images
            .with_untracked(|g| Some((project, g.send_revision()?, g.allow_node)))
    }

    /// A record read now: Measure's area ticks (kept while Channels' save
    /// is on its way), the lines set by eye, the corrections' controls and
    /// the saved tables.
    pub(super) fn images_areas_take(&self, analysis: &GuidedAnalysis, changed: bool) {
        let Some(imaging) = analysis.imaging.as_deref() else {
            return;
        };
        let rows = imaging.channel_map.len();
        let saved = area_facts::area_markers(analysis);
        let pending = self
            .guide
            .images
            .with_untracked(|g| g.cells.measure_pending);
        let facts = area_facts::areas(analysis);
        let calibration = area_facts::calibration(analysis);
        let suggested = area_facts::suggested_area_markers(analysis).map(|list| Suggested {
            names: imaging
                .channel_map
                .iter()
                .map(|m| m.marker.trim().to_string())
                .collect(),
            choices: list
                .iter()
                .map(|m| {
                    (
                        m.channel as usize,
                        AreaChoice {
                            area: m.positive_area,
                            vessels: m.vessels,
                            coverage: m.coverage,
                        },
                    )
                })
                .collect(),
        });
        let single_stains = area_facts::single_stains(analysis);
        self.areas_update(|a| {
            a.suggested = suggested;
            if !pending && (changed || a.picks.is_none()) {
                a.picks = Some(picks_of(saved.as_deref(), rows));
            }
            if a.drafts.is_empty() && a.lines.is_none() {
                for line in &facts.thresholds {
                    if line.method == CellThresholdMethod::Manual {
                        a.drafts.insert(
                            line.channel,
                            LineDraft {
                                value: line.value,
                                method: line.method,
                            },
                        );
                    }
                }
                if let Some(s) = &facts.settings {
                    a.settings = s.clone();
                }
            }
            if a.flat_refs.is_empty()
                && let Some(c) = &calibration
            {
                for (k, r) in &c.settings.flat_references {
                    if let Ok(ch) = k.parse::<u32>() {
                        a.flat_refs.insert(
                            ch,
                            super::areas::FlatPictures {
                                bright: Some(r.bright.clone()),
                                dark: Some(r.dark.clone()),
                            },
                        );
                    }
                }
                a.own_flat = !a.flat_refs.is_empty();
            }
            if changed || a.stains.is_empty() {
                if !single_stains.is_empty() {
                    a.stains = single_stains.clone();
                } else if let Some(c) = &calibration {
                    a.stains = c.settings.single_stains.clone();
                }
            }
            if changed {
                a.card = None;
                a.undo_ask = None;
            }
        });
        // The lines read again after a change, once the page has read them.
        let read = self.areas_with(|a| a.lines.is_some());
        if changed && read {
            self.images_area_lines();
        }
        // Positive areas open: its first page's tissue, once a revision.
        if self.with_quick_untracked(|q| q.step_open) == Some(Some(GuidedStepId::PositiveAreas)) {
            self.images_tissue_maybe(false);
        }
        let revision = imaging.revision;
        let have = self.areas_with(|a| a.tables.as_ref().map(|(r, _)| *r));
        match (&facts.areas_table, &facts.vessels_table) {
            (Some(areas), Some(vessels)) if have != Some(revision) => {
                self.images_area_tables(revision, areas.clone(), vessels.clone());
            }
            (None, _) => self.areas_update(|a| a.tables = None),
            _ => {}
        }
    }

    /// Channels' Continue, part two: the cell markers, then the area
    /// choices with the revision the first save gave (questions 501 and
    /// 532: a guess counts as chosen once continued).
    pub(super) fn images_send_measures(
        &self,
        cells: Vec<CellMarkerUse>,
        areas: Vec<ImageAreaMarker>,
        then: Option<GuidedStepId>,
    ) {
        let (Some(daemon), Some((project, revision, _))) =
            (self.daemon(), self.areas_send_target())
        else {
            return;
        };
        self.images_update(|g| {
            g.sending = true;
            g.error = None;
        });
        let wb = self.clone();
        self.task(async move {
            let first = daemon
                .call::<GuidedImaging>(Call::SetImageCellMarkers {
                    project: project.clone(),
                    revision,
                    markers: cells,
                })
                .await;
            let saved = match first {
                Ok(imaging) => daemon
                    .call::<serde_json::Value>(Call::SetImageAreaMarkers {
                        project: project.clone(),
                        revision: imaging.revision,
                        markers: areas,
                    })
                    .await
                    .map(|_| ()),
                Err(err) => Err(err),
            };
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            // Read again (counted) before `sending` ends: Find the cells
            // right after waits for this save's revision.
            wb.images_reload();
            wb.images_update(|g| g.sending = false);
            match saved {
                Ok(()) => {
                    if let Some(next) = then {
                        wb.update_quick(|q| q.step_open = Some(next));
                    }
                }
                Err(err) => wb.images_update(|g| g.error = Some(format!("{err:#}"))),
            }
        });
    }

    /// A row's areas and vessels chosen in Measure (question 532).
    pub fn images_area_pick(&self, row: usize, choice: AreaChoice) {
        self.areas_update(|a| {
            // As Measure's cells: before Channels' first save the record has
            // no channel map, so grow the list to this row.
            let picks = a.picks.get_or_insert_with(Vec::new);
            if picks.len() <= row {
                picks.resize(row + 1, AreaPick::Guess);
            }
            picks[row] = AreaPick::Chosen(choice);
        });
    }

    // ---- Positive areas ---------------------------------------------------------

    /// The lines: from the control first, then Otsu on the tissue, or by
    /// eye (question 537).
    pub fn images_area_lines(&self) {
        let (Some(daemon), Some((project, revision, _))) = (self.daemon(), self.areas_target())
        else {
            return;
        };
        let (hidden, settings, thresholds) =
            self.areas_with(|a| (a.groups_hidden, a.settings.clone(), drafts_of(a)));
        self.areas_update(|a| a.loading = true);
        let plan = daemon.call::<AreaPlan>(Call::PlanImageAreas {
            project: project.clone(),
            revision,
            groups_hidden: Some(hidden),
            settings,
            thresholds,
        });
        let wb = self.clone();
        self.task(async move {
            let plan = plan.await.map_err(|err| format!("{err:#}"));
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            wb.areas_update(|a| {
                a.loading = false;
                a.lines = Some(plan.map(|p| p.suggestions));
                if let Some(Ok(lines)) = &a.lines {
                    a.shown = a.shown.min(lines.len().saturating_sub(1));
                }
            });
        });
    }

    /// A line set by eye (dragged or typed), or given back to its source.
    pub fn images_area_set(&self, channel: u32, value: Option<f64>) {
        self.areas_update(|a| match value {
            Some(value) => {
                a.drafts.insert(
                    channel,
                    LineDraft {
                        value,
                        method: CellThresholdMethod::Manual,
                    },
                );
            }
            None => {
                a.drafts.remove(&channel);
            }
        });
        self.images_area_lines();
    }

    /// Next Marker and the marker pills.
    pub fn images_area_show(&self, ix: usize) {
        self.areas_update(|a| a.shown = ix);
    }

    /// Change…: the lines' page again (its lines read when missing), or
    /// back to the results.
    pub fn images_area_edit(&self, on: bool) {
        self.areas_update(|a| a.editing = on);
        if on && self.areas_with(|a| a.lines.is_none()) {
            self.images_area_lines();
        }
    }

    /// The edge to draw for `spec` on `field`: the marker's saved positive
    /// area once measured with that line (question 538), else the
    /// daemon's outline at the line not yet saved
    /// (`read_image_area_line_tile`).
    pub fn images_area_draw(
        &self,
        field: &str,
        spec: &crate::images::areas::AreaSpec,
    ) -> Option<crate::images::areas::AreaDraw> {
        use crate::images::areas::{AreaDraw, AreaLayer, AreaSource, rgb};
        let project = self.project_path()?;
        let analysis = self.guided_analysis()?;
        let imaging = analysis.imaging.as_deref()?;
        let saved = area_facts::areas(&analysis);
        let measured = matches!(
            crate::quick::guided::step(&analysis, GuidedStepId::PositiveAreas).map(|s| s.status),
            Some(sandhill_proto::GuidedStatus::Done | sandhill_proto::GuidedStatus::Warning)
        ) && saved.measured();
        let line = saved.thresholds.iter().find(|t| t.channel == spec.channel);
        let source = match (line, spec.line) {
            (Some(l), want) if measured && want.is_none_or(|v| (v - l.value).abs() <= 1e-9) => {
                AreaSource::Saved
            }
            (_, Some(value)) => AreaSource::Line {
                value,
                settings: self.areas_with(|a| a.settings.clone()),
            },
            _ => return None,
        };
        let colour = imaging.channel_colour(spec.channel as usize);
        Some(AreaDraw {
            project,
            field: field.to_string(),
            revision: imaging.revision,
            layers: vec![AreaLayer {
                layer: sandhill_proto::ImageAreaLayer::Positive,
                source,
                channel: Some(spec.channel),
                colour: rgb(&colour),
                fill: false,
                dashed: false,
                covered: None,
            }],
            picked: None,
        })
    }

    /// A vessel marker's saved vessel outlines on `field`, for the
    /// Report's pictures.
    pub fn images_vessel_draw(
        &self,
        field: &str,
        channel: u32,
    ) -> Option<crate::images::areas::AreaDraw> {
        use crate::images::areas::{AreaDraw, AreaLayer, AreaSource, rgb};
        let project = self.project_path()?;
        let analysis = self.guided_analysis()?;
        let imaging = analysis.imaging.as_deref()?;
        area_facts::measured_vessels(&analysis)
            .iter()
            .any(|m| m.0 == channel)
            .then(|| AreaDraw {
                project,
                field: field.to_string(),
                revision: imaging.revision,
                layers: vec![AreaLayer {
                    layer: sandhill_proto::ImageAreaLayer::Vessels,
                    source: AreaSource::Saved,
                    channel: Some(channel),
                    colour: rgb(&imaging.channel_colour(channel as usize)),
                    fill: false,
                    dashed: false,
                    covered: None,
                }],
                picked: None,
            })
    }

    /// The tissue pass's edge on `field`, dashed, while it is current.
    pub fn images_tissue_draw(&self, field: &str) -> Option<crate::images::areas::AreaDraw> {
        use crate::images::areas::{AreaDraw, AreaLayer, AreaSource};
        let project = self.project_path()?;
        let analysis = self.guided_analysis()?;
        let preview = area_facts::tissue_preview(&analysis)?;
        preview.fields.contains_key(field).then(|| AreaDraw {
            project,
            field: field.to_string(),
            revision: preview.revision,
            layers: vec![AreaLayer {
                layer: sandhill_proto::ImageAreaLayer::Tissue,
                source: AreaSource::TissuePreview,
                channel: None,
                colour: [200, 200, 200],
                fill: false,
                dashed: true,
                covered: None,
            }],
            picked: None,
        })
    }

    /// Group names shown or hidden on the lines' page.
    pub fn images_area_hidden(&self, hidden: bool) {
        self.areas_update(|a| a.groups_hidden = hidden);
        self.images_area_lines();
    }

    /// Save the Lines: every field measured with them, as a job.
    pub fn images_area_measure(&self) {
        let Some((project, revision, allow)) = self.areas_send_target() else {
            return;
        };
        let Some((hidden, settings, thresholds)) = self.areas_with(|a| {
            let lines = a.lines.as_ref()?.as_ref().ok()?;
            let thresholds = lines
                .iter()
                .filter_map(|line| {
                    let (value, method) = a.method_of(line)?;
                    Some(CellThreshold {
                        channel: line.channel,
                        value,
                        method,
                    })
                })
                .collect::<Vec<_>>();
            (thresholds.len() == lines.len())
                .then(|| (a.groups_hidden, a.settings.clone(), thresholds))
        }) else {
            self.images_update(|g| {
                g.error = Some("Set a line for every marker first.".into());
            });
            return;
        };
        self.areas_update(|a| a.editing = false);
        self.images_start(
            Work::Areas,
            Call::MeasureImageAreas {
                project,
                revision,
                groups_hidden: Some(hidden),
                settings,
                thresholds,
                allow_scheduler_node: allow,
            },
        );
    }

    /// The measure's blocks so far, read with each look at the job.
    pub(super) fn images_area_progress(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let read = daemon.call::<Option<serde_json::Value>>(Call::ReadImageAreaProgress {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            if let Ok(progress) = read.await
                && wb.project_path().as_deref() == Some(&project)
            {
                wb.areas_update(|a| a.progress = progress);
            }
        });
    }

    /// The saved tables, read for the results.
    fn images_area_tables(&self, revision: u64, areas: String, vessels: String) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let path = |rel: &str| format!("{}/{}", project.trim_end_matches('/'), rel);
        let read_areas = daemon.call::<FileText>(Call::ReadFile { path: path(&areas) });
        let read_vessels = daemon.call::<FileText>(Call::ReadFile {
            path: path(&vessels),
        });
        self.areas_update(|a| a.tables = Some((revision, Err(String::new()))));
        let wb = self.clone();
        self.task(async move {
            let tables = match (read_areas.await, read_vessels.await) {
                (Ok(a), Ok(v)) => Ok(AreaTables::read(&a.text, &v.text)),
                (Err(err), _) | (_, Err(err)) => Err(format!("{err:#}")),
            };
            wb.areas_update(|a| a.tables = Some((revision, tables)));
        });
    }

    // ---- Image quality: corrections and regions -----------------------------------

    /// Correct All Fields the Same Way and Correct Bleed-Through
    /// (questions 534 to 536), and Undo the Correction: the calibration
    /// asked again with the switch off.
    pub fn images_calibrate(&self, settings: ImageCalibration) {
        let Some((project, revision, allow)) = self.areas_send_target() else {
            return;
        };
        self.areas_update(|a| {
            a.card = None;
            a.undo_ask = None;
        });
        self.images_start(
            Work::Calibrate,
            Call::CalibrateImages {
                project,
                revision,
                settings,
                allow_scheduler_node: allow,
            },
        );
    }

    /// The regions named so far, saved (question 540).
    pub fn images_save_regions(&self, regions: Vec<ImageRegion>) {
        self.images_save(
            move |project, revision| Call::SaveImageRegions {
                project,
                revision,
                regions,
            },
            None,
        );
    }

    /// A correction's card, opened (Correct All Fields the Same Way…,
    /// Correct Bleed-Through…) or put away.
    pub fn images_area_card(&self, card: Option<Correction>) {
        self.areas_update(|a| {
            a.card = card;
            a.undo_ask = None;
        });
        if card == Some(Correction::Bleed) {
            self.images_bleed_scatter();
        }
    }

    /// The bleed-through card's scatter: the measured pair to look at (the
    /// first above the 5% mark, else the largest share), its controls'
    /// pixels read with `read_image_bleed_scatter`.
    pub fn images_bleed_scatter(&self) {
        let (Some(daemon), Some((project, revision, _)), Some(analysis)) =
            (self.daemon(), self.areas_target(), self.guided_analysis())
        else {
            return;
        };
        let Some(pairs) = area_facts::calibration(&analysis).map(|c| c.model.pairs) else {
            return;
        };
        let pair = pairs
            .iter()
            .find(|p| p.suggested())
            .or_else(|| {
                pairs.iter().max_by(|a, b| {
                    a.fraction
                        .unwrap_or_default()
                        .total_cmp(&b.fraction.unwrap_or_default())
                })
            })
            .cloned();
        let Some(pair) = pair.filter(|p| p.channels.len() == 2) else {
            return;
        };
        let wb = self.clone();
        self.task(async move {
            let got = daemon
                .call::<serde_json::Value>(Call::ReadImageBleedScatter {
                    project: project.clone(),
                    revision,
                    source_channel: pair.channels[0],
                    receiving_channel: pair.channels[1],
                    field: None,
                })
                .await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            let scatter = got.ok().map(|v| area_facts::BleedScatter::read(&v));
            wb.areas_update(|a| a.bleed_scatter = scatter);
        });
    }

    /// Undo the Correction, asked in its row; none puts the question away.
    pub fn images_area_undo_ask(&self, ask: Option<Correction>) {
        self.areas_update(|a| {
            a.undo_ask = ask;
            a.card = None;
        });
    }

    /// The flat-field's Change…: estimated from the fields, or the lab's
    /// own pictures (question 535).
    pub fn images_area_own_flat(&self, own: bool) {
        self.areas_update(|a| a.own_flat = own);
    }

    /// A single-stained control's stained marker, as chosen in the card.
    pub fn images_area_stain(&self, field: String, channel: u32) {
        self.areas_update(|a| {
            a.stains.insert(field, channel);
        });
        // Saved at once, in Your samples (`save_image_single_stains`).
        let single_stains = self.areas_with(|a| a.stains.clone());
        self.images_save(
            move |project, revision| Call::SaveImageSingleStains {
                project,
                revision,
                single_stains,
            },
            None,
        );
    }

    /// A channel's own bright or dark flat-field picture, chosen on the
    /// analysis's device.
    pub fn images_area_flat_pick(&self, channel: u32, bright: bool) {
        self.images_pick_files(
            if bright {
                "Bright Picture"
            } else {
                "Dark Picture"
            },
            false,
            |n| n.ends_with(".tif") || n.ends_with(".tiff") || n.ends_with(".png"),
            move |wb, paths| {
                let Some(path) = paths.into_iter().next() else {
                    return;
                };
                wb.areas_update(|a| {
                    let e = a.flat_refs.entry(channel).or_default();
                    if bright {
                        e.bright = Some(path);
                    } else {
                        e.dark = Some(path);
                    }
                });
            },
        );
    }

    /// Name a Region…: the field in the image view, with Name a Region
    /// picked.
    pub fn images_name_region(&self, field: String) {
        self.images.region_next.set(true);
        self.images_open_field(field);
    }

    // ---- QuPath --------------------------------------------------------------------

    /// Files picked on the analysis's device: the Mac's open panel here,
    /// the folder dialog on a server (one file there).
    pub(super) fn images_pick_files(
        &self,
        title: &str,
        multiple: bool,
        accept: fn(&str) -> bool,
        then: impl Fn(&Workbench, Vec<String>) + 'static,
    ) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let wb = self.clone();
        if self.host == sandhill_link::LOCAL {
            let picked = crate::checks::pick_paths(
                crate::checks::OpenDialog::files()
                    .multiple(multiple)
                    .button_label("Choose"),
            );
            self.task(async move {
                if let Ok(Some(paths)) = picked.await {
                    let paths = paths
                        .into_iter()
                        .map(|p| p.to_string_lossy().into_owned())
                        .collect();
                    then(&wb, paths);
                }
            });
            return;
        }
        let start = self.project_path();
        let dialog = crate::welcome::folder_dialog::FolderDialog::new(
            daemon,
            title.to_string(),
            "Choose".into(),
            start,
            Vec::new(),
            std::rc::Rc::new(move |picked: Option<String>| {
                wb.guide.chooser.set(None);
                if let Some(path) = picked {
                    then(&wb, vec![path]);
                }
            }),
        )
        .files(move |name| accept(&name.to_ascii_lowercase()), false);
        self.guide.chooser.set(Some(dialog));
    }

    /// Bring from QuPath…: GeoJSON files picked (and a measurement table),
    /// each matched to a field by its name, then previewed.
    pub fn images_qupath_pick(&self) {
        self.images_pick_files(
            "Bring from QuPath",
            true,
            |n| {
                n.ends_with(".geojson")
                    || n.ends_with(".json")
                    || n.ends_with(".tsv")
                    || n.ends_with(".csv")
            },
            |wb, paths| wb.images_qupath_take(paths),
        );
    }

    /// The GeoJSON files (and a measurement table) brought from QuPath,
    /// each matched to a field by its name, then previewed.
    pub fn images_qupath_take(&self, paths: Vec<String>) {
        let wb = self;
        let fields: Vec<(String, String)> = wb.guide.images.with_untracked(|g| {
            g.imaging
                .as_ref()
                .map(|i| {
                    i.fields
                        .iter()
                        .map(|f| (f.id.clone(), f.name.clone()))
                        .collect()
                })
                .unwrap_or_default()
        });
        let (geo, tables): (Vec<_>, Vec<_>) = paths
            .into_iter()
            .partition(|p| !(p.ends_with(".tsv") || p.ends_with(".csv")));
        let files = geo
            .into_iter()
            .map(|path| QuPathFile {
                field: match_field(&path, &fields),
                path,
                preview: None,
            })
            .collect();
        wb.areas_update(|a| {
            a.qupath_in = Some(QuPathIn {
                files,
                table: tables.into_iter().next(),
                ..QuPathIn::default()
            });
        });
        wb.images_qupath_preview();
    }

    /// Each picked file read without saving (`plan_image_qupath_import`):
    /// the field it matches, its regions, cells and classes.
    pub fn images_qupath_preview(&self) {
        let (Some(daemon), Some((project, revision, _))) = (self.daemon(), self.areas_target())
        else {
            return;
        };
        let Some((files, table, exclude, classes)) = self.areas_with(|a| {
            let q = a.qupath_in.as_ref()?;
            Some((
                q.files.clone(),
                q.table.clone(),
                q.exclude,
                q.classes.clone(),
            ))
        }) else {
            return;
        };
        self.areas_update(|a| {
            if let Some(q) = a.qupath_in.as_mut() {
                q.previewing = true;
            }
        });
        let wb = self.clone();
        self.task(async move {
            for (i, file) in files.into_iter().enumerate() {
                let read = daemon
                    .call::<serde_json::Value>(Call::PlanImageQuPathImport {
                        project: project.clone(),
                        revision,
                        field: file.field.clone().unwrap_or_default(),
                        geojson: file.path.clone(),
                        measurements: table.clone(),
                        exclude,
                        class_regions: classes.clone(),
                    })
                    .await;
                let preview = read
                    .map(|v| QuPathPreview::read(&v))
                    .map_err(|e| format!("{e:#}"));
                wb.areas_update(|a| {
                    if let Some(f) = a.qupath_in.as_mut().and_then(|q| q.files.get_mut(i)) {
                        if let Ok(p) = &preview {
                            f.field = Some(p.field.clone());
                        }
                        f.preview = Some(preview);
                    }
                });
            }
            wb.areas_update(|a| {
                if let Some(q) = a.qupath_in.as_mut() {
                    q.previewing = false;
                }
            });
        });
    }

    /// Bring from QuPath's card put away.
    pub fn images_original_checked(&self, on: bool) {
        self.areas_update(|a| {
            if let Some(q) = a.qupath_in.as_mut() {
                q.original_checked = on;
            }
        });
    }

    pub fn images_qupath_close(&self) {
        self.areas_update(|a| a.qupath_in = None);
    }

    /// Every annotation brought in as an excluded region, or as its class
    /// says.
    pub fn images_qupath_exclude(&self, exclude: bool) {
        self.areas_update(|a| {
            if let Some(q) = a.qupath_in.as_mut() {
                q.exclude = exclude;
            }
        });
    }

    /// What a QuPath class becomes: a region's name, "Excluded", or ""
    /// (left out of the regions).
    pub fn images_qupath_class(&self, class: String, becomes: String) {
        self.areas_update(|a| {
            if let Some(q) = a.qupath_in.as_mut() {
                if becomes == super::areas::class_default(&class) {
                    q.classes.remove(&class);
                } else {
                    q.classes.insert(class, becomes);
                }
            }
        });
    }

    /// Bring In: each matched file read into its field, one after another
    /// (`import_image_qupath`, with the classes mapped).
    pub fn images_qupath_import(&self) {
        if self
            .guided_analysis()
            .is_some_and(|g| g.kind == sandhill_proto::GuidedKind::Brightfield)
            && !self.areas_with(|a| {
                a.qupath_in.as_ref().is_some_and(|q| {
                    q.original_checked
                        && !q.previewing
                        && q.files.len() == 1
                        && q.files[0].preview.as_ref().is_some_and(Result::is_ok)
                })
            })
        {
            return;
        }
        let (Some(daemon), Some((project, _, _))) = (self.daemon(), self.areas_send_target())
        else {
            return;
        };
        let Some((files, table, exclude, classes)) = self.areas_with(|a| {
            let q = a.qupath_in.as_ref()?;
            Some((
                q.files.clone(),
                q.table.clone(),
                q.exclude,
                q.classes.clone(),
            ))
        }) else {
            return;
        };
        self.areas_update(|a| {
            if let Some(q) = a.qupath_in.as_mut() {
                q.busy = true;
                q.error = None;
            }
        });
        let wb = self.clone();
        self.task(async move {
            for file in files {
                let Some(field) = file.field.filter(|_| matches!(file.preview, Some(Ok(_)))) else {
                    continue;
                };
                let Some(revision) = wb.images_revision() else {
                    break;
                };
                let done = daemon
                    .call::<serde_json::Value>(Call::ImportImageQuPath {
                        project: project.clone(),
                        revision,
                        field: field.clone(),
                        geojson: file.path,
                        measurements: table.clone(),
                        exclude,
                        class_regions: classes.clone(),
                    })
                    .await;
                match done {
                    Ok(answer) => {
                        // The record's new revision, for the next file.
                        if let Some(r) = answer.get("revision").and_then(|r| r.as_u64()) {
                            wb.images_update(|g| {
                                if let Some(i) = g.imaging.as_mut() {
                                    i.revision = r;
                                }
                            });
                        }
                        wb.areas_update(|a| {
                            if let Some(q) = a.qupath_in.as_mut() {
                                q.done.push(field);
                            }
                        });
                    }
                    Err(err) => {
                        wb.areas_update(|a| {
                            if let Some(q) = a.qupath_in.as_mut() {
                                q.error = Some(format!("{err:#}"));
                            }
                        });
                        break;
                    }
                }
            }
            wb.areas_update(|a| {
                if let Some(q) = a.qupath_in.as_mut() {
                    q.busy = false;
                }
            });
            wb.images_reload();
        });
    }

    /// The fields brought in, applied to the cells (`apply_image_qupath`):
    /// QuPath's detections as the first cells, or the changes made in
    /// QuPath as fixes "in QuPath" on cells already found (question 543).
    pub fn images_qupath_apply(&self, use_detections: bool) {
        let (Some(daemon), Some((project, _, _))) = (self.daemon(), self.areas_send_target())
        else {
            return;
        };
        let Some(fields) = self.areas_with(|a| a.qupath_in.as_ref().map(|q| q.done.clone())) else {
            return;
        };
        let settings = self
            .guided_analysis()
            .and_then(|a| super::facts::find(&a).full.or(super::facts::find(&a).trial))
            .map(|r| r.settings)
            .unwrap_or_default();
        self.areas_update(|a| {
            if let Some(q) = a.qupath_in.as_mut() {
                q.busy = true;
                q.error = None;
            }
        });
        let wb = self.clone();
        self.task(async move {
            for field in fields {
                let Some(revision) = wb.images_revision() else {
                    break;
                };
                let done = daemon
                    .call::<sandhill_proto::GuidedImaging>(Call::ApplyImageQuPath {
                        project: project.clone(),
                        revision,
                        field: field.clone(),
                        use_detections,
                        complete: false,
                        settings: settings.clone(),
                    })
                    .await;
                match done {
                    Ok(imaging) => {
                        wb.images_update(|g| {
                            if let Some(i) = g.imaging.as_mut() {
                                i.revision = imaging.revision;
                            }
                        });
                        wb.areas_update(|a| {
                            if let Some(q) = a.qupath_in.as_mut() {
                                q.applied.push(field);
                            }
                        });
                    }
                    Err(err) => {
                        wb.areas_update(|a| {
                            if let Some(q) = a.qupath_in.as_mut() {
                                q.error = Some(format!("{err:#}"));
                            }
                        });
                        break;
                    }
                }
            }
            wb.areas_update(|a| {
                if let Some(q) = a.qupath_in.as_mut() {
                    q.busy = false;
                }
            });
            wb.images_reload();
        });
    }

    /// A region fix brought back from QuPath taken back
    /// (`undo_image_qupath_region`).
    pub fn images_qupath_undo_region(&self, fix: String) {
        self.images_save(
            move |project, revision| Call::UndoImageQuPathRegion {
                project,
                revision,
                fix,
            },
            None,
        );
    }

    /// Show the Tissue on Every Field: the first sample field in the image
    /// view, its tissue's edge shown (the strip goes through the rest).
    pub fn images_show_tissue(&self) {
        let Some(field) = self.guided_analysis().and_then(|a| {
            a.imaging.as_ref().and_then(|i| {
                i.fields
                    .iter()
                    .find(|f| f.role == sandhill_proto::ImageRole::Sample && f.exclusion.is_none())
                    .map(|f| f.id.clone())
            })
        }) else {
            return;
        };
        self.images_open_field(field);
    }

    /// Positive areas' first page: the tissue in every kept sample field,
    /// found before any line (`prepare_image_tissue`), when the record
    /// has no pass for this revision and these settings. Asked once a
    /// revision; a stopped or failed pass waits for Try Again (`again`).
    pub fn images_tissue_maybe(&self, again: bool) {
        let Some(analysis) = self.guided_analysis() else {
            return;
        };
        let Some(imaging) = analysis
            .imaging
            .as_deref()
            .filter(|_| super::is_images(&analysis))
        else {
            return;
        };
        let status = |id| crate::quick::guided::step(&analysis, id).map(|s| s.status);
        let ready = status(GuidedStepId::ImageQuality).is_some_and(crate::quick::guided::finished)
            && imaging.quality.is_some();
        let facts = area_facts::areas(&analysis);
        let markers = area_facts::area_markers(&analysis).unwrap_or_default();
        let measured = status(GuidedStepId::PositiveAreas)
            .is_some_and(crate::quick::guided::finished)
            && facts.measured();
        let revision = imaging.revision;
        let settings = self.areas_with(|a| a.settings.clone());
        let current = facts
            .tissue_preview
            .as_ref()
            .is_some_and(|p| p.current(revision, &settings));
        // A failed job's message stays until Try Again: starting a pass
        // would clear it.
        let (busy, failed) = self
            .guide
            .images
            .with_untracked(|g| (g.running.is_some() || g.waiting(), g.failed.is_some()));
        let asked = self.areas_with(|a| a.tissue_asked == Some(revision));
        if !ready || markers.is_empty() || measured || current || busy {
            return;
        }
        if !again && (asked || failed) {
            return;
        }
        let Some((project, revision, allow)) = self.areas_send_target() else {
            return;
        };
        self.areas_update(|a| a.tissue_asked = Some(revision));
        self.images_start(
            Work::Tissue,
            Call::PrepareImageTissue {
                project,
                revision,
                settings,
                fields: Vec::new(),
                allow_scheduler_node: allow,
            },
        );
    }

    /// Save for QuPath…'s card, opened or put away.
    pub fn images_qupath_out(&self, open: bool) {
        let include = open
            .then(|| self.guided_analysis())
            .flatten()
            .map(|analysis| area_facts::qupath_export_defaults(&analysis))
            .unwrap_or_default();
        // This field: the analysis field the image view showed last.
        let project = self.project_path();
        let this_field = self
            .images
            .last_field
            .borrow()
            .clone()
            .filter(|(p, _)| Some(p) == project.as_ref())
            .map(|(_, field)| field);
        let into = open.then(|| {
            self.in_window(|| nsh_core::prelude::signal(super::areas::QUPATH_INTO.to_string()))
        });
        self.areas_update(|a| {
            a.qupath_out = open.then(|| QuPathOut {
                include,
                this_field,
                into,
                ..QuPathOut::default()
            })
        });
        if open {
            self.images_qupath_plan();
        }
    }

    /// Save for QuPath's counts, asked again as its fields or ticks change
    /// (`plan_image_qupath_export`: nothing is written).
    pub fn images_qupath_plan(&self) {
        let (Some(daemon), Some((project, revision, _)), Some(analysis)) =
            (self.daemon(), self.areas_target(), self.guided_analysis())
        else {
            return;
        };
        let Some(imaging) = analysis.imaging.as_deref() else {
            return;
        };
        let Some((fields, include)) = self.areas_with(|a| {
            a.qupath_out.as_ref().map(|o| {
                (
                    super::areas::qupath_fields(imaging, o.scope, o.this_field.as_deref()),
                    o.include.clone(),
                )
            })
        }) else {
            return;
        };
        let mut asked = 0;
        self.areas_update(|a| {
            if let Some(o) = a.qupath_out.as_mut() {
                o.plan_asked += 1;
                asked = o.plan_asked;
                o.plan = None;
            }
        });
        if fields.is_empty() {
            return;
        }
        let wb = self.clone();
        self.task(async move {
            let got = daemon
                .call::<serde_json::Value>(Call::PlanImageQuPathExport {
                    project,
                    revision,
                    fields,
                    include,
                    into: None,
                })
                .await;
            wb.areas_update(|a| {
                if let Some(o) = a.qupath_out.as_mut().filter(|o| o.plan_asked == asked) {
                    o.plan = got.ok().map(|v| super::areas::QuPathPlan::read(&v));
                }
            });
        });
    }

    /// Save for QuPath's fields: all, or those a check flagged.
    pub fn images_qupath_scope(&self, scope: super::areas::QuPathScope) {
        self.areas_update(|a| {
            if let Some(out) = a.qupath_out.as_mut() {
                out.scope = scope;
            }
        });
        self.images_qupath_plan();
    }

    /// Save for QuPath's Include and Cells as.
    pub fn images_qupath_include(&self, f: impl FnOnce(&mut sandhill_proto::ImageQuPathExport)) {
        self.areas_update(|a| {
            if let Some(out) = a.qupath_out.as_mut() {
                f(&mut out.include);
            }
        });
        self.images_qupath_plan();
    }

    /// Save for QuPath: one GeoJSON per field with a measurement table, and
    /// one cells.csv for them all (`export_image_qupath_fields`).
    pub fn images_qupath_export(&self, fields: Vec<String>) {
        let (Some(daemon), Some((project, revision, _))) =
            (self.daemon(), self.areas_send_target())
        else {
            return;
        };
        let (include, into) = self.areas_with(|a| {
            a.qupath_out
                .as_ref()
                .map(|o| {
                    (
                        o.include.clone(),
                        super::areas::qupath_into(
                            &o.into.map(|s| s.get_untracked()).unwrap_or_default(),
                        ),
                    )
                })
                .unwrap_or_default()
        });
        let usual = super::areas::qupath_into("");
        self.areas_update(|a| {
            let out = a.qupath_out.get_or_insert_with(QuPathOut::default);
            out.busy = true;
            out.error = None;
            out.written.clear();
        });
        let wb = self.clone();
        self.task(async move {
            // Into: the usual folder, or one the lab chose (it must exist).
            let done = if into == usual {
                daemon
                    .call::<serde_json::Value>(Call::ExportImageQuPathFields {
                        project,
                        revision,
                        fields,
                        include,
                    })
                    .await
            } else {
                daemon
                    .call::<serde_json::Value>(Call::ExportImageQuPathInto {
                        project,
                        revision,
                        fields,
                        into,
                        include,
                    })
                    .await
            };
            wb.areas_update(|a| {
                let Some(out) = a.qupath_out.as_mut() else {
                    return;
                };
                out.busy = false;
                match done {
                    Ok(answer) => {
                        out.written = answer["fields"]
                            .as_object()
                            .map(|m| m.keys().cloned().collect())
                            .unwrap_or_default();
                        out.cells_table = answer["cells_table"].as_str().map(str::to_string);
                        out.cells = answer["cells"].as_u64();
                        out.written_into = answer["into"].as_str().map(str::to_string);
                    }
                    Err(err) => out.error = Some(format!("{err:#}")),
                }
            });
        });
    }
}

/// Each Channels row's pick: Guess before any saved choice, then what
/// was saved (a row not listed measures nothing as an area).
pub fn picks_of(saved: Option<&[ImageAreaMarker]>, rows: usize) -> Vec<AreaPick> {
    (0..rows)
        .map(|i| match saved {
            None => AreaPick::Guess,
            Some(list) => AreaPick::Chosen(list.iter().find(|m| m.channel as usize == i).map_or(
                AreaChoice::default(),
                |m| AreaChoice {
                    area: m.positive_area,
                    vessels: m.vessels,
                    coverage: m.coverage,
                },
            )),
        })
        .collect()
}

/// Every row's areas and vessels, its guess resolved from the names
/// (question 533).
pub fn resolved(
    rows: &[super::ChannelRow],
    picks: &[AreaPick],
    suggested: Option<&Suggested>,
) -> Vec<AreaChoice> {
    let markers: Vec<(usize, String)> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.use_as == ImageChannelUse::Marker)
        .map(|(i, r)| (i, r.marker.get_untracked()))
        .collect();
    // The daemon's guesses while the names are the saved ones; else the
    // same guesses made here from the names as typed.
    let names: Vec<String> = rows
        .iter()
        .map(|r| r.marker.get_untracked().trim().to_string())
        .collect();
    let guessed = match suggested {
        Some(s) if s.names == names => s.choices.clone(),
        _ => guesses(&markers),
    };
    rows.iter()
        .enumerate()
        .map(|(i, r)| {
            if r.use_as != ImageChannelUse::Marker {
                return AreaChoice::default();
            }
            match picks.get(i).copied().unwrap_or(AreaPick::Guess) {
                AreaPick::Guess => guessed.get(&i).copied().unwrap_or_default(),
                AreaPick::Chosen(c) => c,
            }
        })
        .collect()
}

/// The area markers to save: every row measured as an area, its vessels
/// and their coverage marker (the daemon adds the coverage marker's own
/// area).
pub fn area_markers_chosen(
    rows: &[super::ChannelRow],
    picks: &[AreaPick],
    suggested: Option<&Suggested>,
) -> Vec<ImageAreaMarker> {
    resolved(rows, picks, suggested)
        .into_iter()
        .enumerate()
        .filter(|(_, c)| c.any())
        .map(|(i, c)| ImageAreaMarker {
            channel: i as u32,
            vessels: c.vessels,
            positive_area: c.area,
            coverage: c.coverage.filter(|_| c.vessels),
        })
        .collect()
}

/// The lines set by hand so far, for `plan_image_areas`.
fn drafts_of(a: &AreasGuide) -> Vec<CellThreshold> {
    a.drafts
        .iter()
        .map(|(channel, d)| CellThreshold {
            channel: *channel,
            value: d.value,
            method: d.method,
        })
        .collect()
}

/// The field a QuPath file's name matches. Sandhill's own file is named
/// after the field ("P01_T_field01 · Image0.geojson"); QuPath names a
/// picture after its file ("P01_T_field01.geojson" for a file's only
/// picture) and, for a file of several pictures, its series too
/// ("Slide.czi - Scene 2"). Names are compared whole, letter case aside,
/// with only a picture file's extension left off, so dots and hyphens in
/// file and series names count (2024.01.15_P01). Else a name that starts
/// with the name of a file of one picture ("A_10 - cells").
pub fn match_field(path: &str, fields: &[(String, String)]) -> Option<String> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let stem = name
        .strip_suffix(".geojson")
        .or_else(|| name.strip_suffix(".json"))
        .unwrap_or(name)
        .to_lowercase();
    let named: Vec<(&String, String)> = fields
        .iter()
        .map(|(id, n)| (id, n.to_lowercase()))
        .collect();
    let file = |n: &str| bare(n.split(" · ").next().unwrap_or(n)).to_string();
    let series = |n: &str| n.split_once(" · ").map(|(_, s)| s.to_string());
    let one = |found: Vec<&String>| match found.as_slice() {
        [id] => Some((*id).clone()),
        _ => None,
    };
    // The field's own name, or its file's name for a one-picture file.
    if let Some((id, _)) = named.iter().find(|(_, n)| *n == stem) {
        return Some((*id).clone());
    }
    let same_file = |f: &str| -> Vec<&(&String, String)> {
        named.iter().filter(|(_, n)| file(n) == f).collect()
    };
    if let [(id, _)] = same_file(bare(&stem)).as_slice() {
        return Some((*id).clone());
    }
    // QuPath's "file - series", at whichever " - " the names allow.
    let found: Vec<&String> = stem
        .match_indices(" - ")
        .flat_map(|(at, _)| {
            let (f, s) = (bare(&stem[..at]), &stem[at + 3..]);
            same_file(f)
                .into_iter()
                .filter(move |(_, n)| series(n).as_deref() == Some(s))
                .map(|(id, _)| *id)
        })
        .collect();
    if !found.is_empty() {
        return one(found);
    }
    // A name that starts with a one-picture file's name.
    named
        .iter()
        .filter(|(_, n)| {
            let f = file(n);
            !f.is_empty() && stem.starts_with(&f) && same_file(&f).len() == 1
        })
        .max_by_key(|(_, n)| file(n).len())
        .map(|(id, _)| (*id).clone())
}

/// `name` without a picture file's extension, as QuPath and older records
/// keep it ("p01.ome.tif").
fn bare(name: &str) -> &str {
    const EXTENSIONS: [&str; 18] = [
        ".ome.tiff",
        ".ome.tif",
        ".ome-tiff",
        ".tiff",
        ".tif",
        ".czi",
        ".lif",
        ".nd2",
        ".oir",
        ".oib",
        ".oif",
        ".ims",
        ".vsi",
        ".svs",
        ".ndpi",
        ".png",
        ".jpg",
        ".jpeg",
    ];
    EXTENSIONS
        .iter()
        .find_map(|ext| name.strip_suffix(ext))
        .unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qupath_files_match_their_fields_by_name() {
        let fields = vec![
            ("f1".to_string(), "A_1.ome.tiff".to_string()),
            ("f2".to_string(), "A_10.ome.tiff".to_string()),
        ];
        assert_eq!(
            match_field("/x/A_1.geojson", &fields).as_deref(),
            Some("f1")
        );
        assert_eq!(
            match_field("/x/A_10 - cells.geojson", &fields).as_deref(),
            Some("f2")
        );
        assert_eq!(match_field("/x/B.geojson", &fields), None);
        // A file's pictures are named "file · series".
        let fields = vec![
            ("f1".to_string(), "P01_T_field01 · Image0".to_string()),
            ("f2".to_string(), "P01_T_field02 · Image0".to_string()),
            ("f3".to_string(), "Slide · Scene 1".to_string()),
            ("f4".to_string(), "Slide · Scene 2".to_string()),
        ];
        assert_eq!(
            match_field("/x/P01_T_field01.geojson", &fields).as_deref(),
            Some("f1")
        );
        assert_eq!(
            match_field("/x/P01_T_field02.ome.tif - Image0.geojson", &fields).as_deref(),
            Some("f2")
        );
        assert_eq!(
            match_field("/x/Slide.czi - Scene 2.geojson", &fields).as_deref(),
            Some("f4")
        );
        assert_eq!(match_field("/x/Slide.geojson", &fields), None);
    }

    /// The shrunk input the property test found: a series name with a dot
    /// matched the file's other field. And file names with dots, as dates
    /// often are.
    #[test]
    fn qupath_names_with_dots_match_their_own_field() {
        let fields = vec![
            ("f0".to_string(), "a · A.0".to_string()),
            ("f1".to_string(), "a · aa".to_string()),
            ("f2".to_string(), "2024.01.15_P01".to_string()),
            ("f3".to_string(), "2024.01.15_P02".to_string()),
        ];
        let matched = |path: &str| match_field(path, &fields);
        assert_eq!(matched("/x/a · A.0.geojson").as_deref(), Some("f0"));
        assert_eq!(matched("/x/a.czi - A.0.geojson").as_deref(), Some("f0"));
        assert_eq!(matched("/x/2024.01.15_P02.geojson").as_deref(), Some("f3"));
        assert_eq!(
            matched("/x/2024.01.15_P01.ome.tif.geojson").as_deref(),
            Some("f2")
        );
        assert_eq!(matched("/x/a.geojson"), None);
    }

    #[test]
    fn saved_area_markers_read_back_as_choices() {
        let saved = vec![ImageAreaMarker {
            channel: 1,
            vessels: true,
            positive_area: true,
            coverage: Some(2),
        }];
        let picks = picks_of(Some(&saved), 3);
        assert_eq!(picks[0], AreaPick::Chosen(AreaChoice::default()));
        assert_eq!(
            picks[1],
            AreaPick::Chosen(AreaChoice {
                area: true,
                vessels: true,
                coverage: Some(2)
            })
        );
        assert_eq!(picks_of(None, 2), vec![AreaPick::Guess, AreaPick::Guess]);
    }

    mod qupath_names {
        use super::*;
        use proptest::prelude::*;
        use std::collections::BTreeSet;

        /// A microscope file's name before its extension, as people name
        /// them: dates and versions with dots, spaces, hyphens, any case.
        const STEM: &str = "[A-Za-z0-9][A-Za-z0-9_.-]{0,6}( [A-Za-z0-9_.-]{1,6})?";
        /// A series' name inside a file: "Image0", "Scene 2", "Region #3".
        const SERIES: &str = "[A-Za-z0-9][A-Za-z0-9 #_.-]{0,7}[A-Za-z0-9]";

        /// Files, each with its series (one series: the file's name alone).
        fn files() -> impl Strategy<Value = Vec<(String, &'static str, Vec<String>)>> {
            let file = (
                STEM,
                prop::sample::select(vec!["czi", "ome.tif", "tif", "nd2", "lif"]),
                prop::collection::vec(SERIES, 1..4),
            );
            prop::collection::vec(file, 1..5).prop_map(|files| {
                let mut stems = BTreeSet::new();
                files
                    .into_iter()
                    .filter(|(stem, _, _)| stems.insert(stem.to_lowercase()))
                    .map(|(stem, ext, series)| {
                        let mut seen = BTreeSet::new();
                        let series = series
                            .into_iter()
                            .filter(|s| seen.insert(s.to_lowercase()))
                            .collect();
                        (stem, ext, series)
                    })
                    .collect()
            })
        }

        proptest! {
            /// Every field is matched to its own QuPath file, whatever
            /// characters its file and series names hold (71553f96): the
            /// file Sandhill wrote for it ("name.geojson"), and QuPath's own
            /// ("file.ome.tif - series.geojson").
            #[test]
            fn every_field_matches_its_own_qupath_file(files in files()) {
                let mut fields = Vec::new();
                let mut named = Vec::new();
                for (stem, ext, series) in &files {
                    for title in series {
                        let id = format!("f{}", fields.len());
                        let (name, qupath) = if series.len() == 1 {
                            (stem.clone(), format!("{stem}.{ext}"))
                        } else {
                            (format!("{stem} · {title}"), format!("{stem}.{ext} - {title}"))
                        };
                        fields.push((id.clone(), name.clone()));
                        named.push((id, name, qupath));
                    }
                }
                for (id, name, qupath) in &named {
                    for file in [format!("/x/{name}.geojson"), format!("/x/{qupath}.geojson")] {
                        let matched = match_field(&file, &fields);
                        prop_assert_eq!(
                            matched.as_deref(),
                            Some(id.as_str()),
                            "{} among {:?}",
                            file,
                            fields
                        );
                    }
                }
            }
        }
    }
}
