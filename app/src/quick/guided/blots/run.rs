//! The workbench's side of the Western blot Guide: the record read when
//! the analysis opens and again after every change, each change sent to
//! the device with the latest revision (a stale one is refused there and
//! the record read again), and the pictures shown read through the device.

use nsh_core::prelude::*;
use sandhill_proto::bench_samples::comparison_now;
use sandhill_proto::{
    BlotAntibody, BlotAsk, BlotBackground, BlotFix, BlotLane, BlotLaneHolds, BlotPictureEdit,
    BlotProfile, BlotRole, Call, GuidedAnalysis, GuidedBlots, GuidedStepId, ImageSampleUnit,
};

use super::{AntibodyRow, Asking, BlotsGuide, Drag, LaneRow, SampleRow};
use crate::quick::guided::{finished, step};
use crate::workbench::Workbench;

impl Workbench {
    pub(crate) fn blots_update(&self, f: impl FnOnce(&mut BlotsGuide)) {
        self.guide.blots.update(f);
    }

    /// The record was read: its Western blot part and fresh drafts; the
    /// pictures read the first time (Create only links them).
    pub fn blots_open(&self, analysis: &GuidedAnalysis) {
        let Some(project) = self.project_path() else {
            return;
        };
        let fresh = self
            .guide
            .blots
            .with_untracked(|g| g.project.as_deref() != Some(project.as_str()));
        if fresh {
            self.guide.blots.set(BlotsGuide {
                project: Some(project),
                membrane: 1,
                width: 720.0,
                ..BlotsGuide::default()
            });
        }
        self.blots_take(analysis);
        if self.with_quick_untracked(|q| q.step_open.is_none()) == Some(true) {
            self.update_quick(|q| q.step_open = super::super::open_step(analysis, None));
        }
        let unread = analysis
            .blots
            .as_deref()
            .is_some_and(|b| b.pictures.is_empty() && !b.sources.is_empty());
        if fresh && unread {
            self.blots_read();
        }
    }

    pub(crate) fn blots_take(&self, analysis: &GuidedAnalysis) {
        let Some(blots) = analysis.blots.as_deref().cloned() else {
            return;
        };
        let same = self
            .guide
            .blots
            .with_untracked(|g| g.revision() == Some(blots.revision));
        if same {
            return;
        }
        let membrane = self.guide.blots.with_untracked(|g| {
            if blots.membranes.iter().any(|m| m.membrane == g.membrane) {
                g.membrane
            } else {
                blots.membranes.first().map_or(1, |m| m.membrane)
            }
        });
        let (proteins, lanes, samples) = self.in_window(|| {
            (
                protein_fields(&blots),
                lane_rows(&blots, membrane),
                sample_rows(&blots.samples),
            )
        });
        self.blots_update(|g| {
            g.edits = blots.edits.clone();
            g.proteins = proteins;
            g.membrane = membrane;
            g.lanes = lanes;
            g.unit = blots.samples.unit;
            g.samples = samples;
            g.asks = blots.asks.clone();
            g.fixes = blots.fixes.clone();
            g.background = blots.background;
            g.removing = None;
            let ids: Vec<&str> = blots
                .pictures
                .iter()
                .filter(|p| p.membrane == membrane)
                .map(|p| p.id.as_str())
                .collect();
            if !g.picture.as_deref().is_some_and(|p| ids.contains(&p)) {
                g.picture = first_picture(&blots, membrane);
            }
            // A comparison being chosen goes on with its groups' names now.
            if let (Some(before), Some(chosen)) = (&g.blots, g.changing.take()) {
                let (then, now) = (before.bench_samples(), blots.bench_samples());
                g.changing = Some(comparison_now(&then, &now, chosen));
            }
            g.blots = Some(blots);
        });
        // The edge let go is saved: the drawing follows the record again.
        super::live().set(None);
        self.blots_load_pictures();
    }

    /// Reads the record again, then opens `then`.
    pub(crate) fn blots_reload(&self, then: Option<GuidedStepId>) {
        self.blots_reload_after(then, None::<fn(&Workbench)>);
    }

    /// Reads the record again, opens `then`, and runs `after` once the
    /// record read is the window's, so a next change sends its revision.
    pub(crate) fn blots_reload_after(
        &self,
        then: Option<GuidedStepId>,
        after: Option<impl FnOnce(&Workbench) + 'static>,
    ) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let read = daemon.call::<GuidedAnalysis>(Call::GuidedRead {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let read = read.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            match read {
                Ok(mut analysis) => {
                    analysis.add_missing_steps();
                    wb.update_quick(|q| q.analysis = Some(analysis.clone()));
                    wb.blots_take(&analysis);
                    if let Some(next) = then {
                        wb.update_quick(|q| q.step_open = Some(next));
                    }
                    if let Some(after) = after {
                        after(&wb);
                    }
                }
                Err(err) => wb.blots_update(|g| g.error = Some(format!("{err:#}"))),
            }
        });
    }

    /// Sends a change with the latest revision; the record is read again
    /// either way (a refused revision gets the latest).
    pub(super) fn blots_send(
        &self,
        call: impl FnOnce(String, u64) -> Call,
        then: Option<GuidedStepId>,
    ) {
        self.blots_send_after(call, then, None::<fn(&Workbench)>);
    }

    pub(super) fn blots_send_after(
        &self,
        call: impl FnOnce(String, u64) -> Call,
        then: Option<GuidedStepId>,
        after: Option<impl FnOnce(&Workbench) + 'static>,
    ) {
        self.blots_send_ended(call, then, move |wb, sent| {
            if let (true, Some(after)) = (sent, after) {
                after(wb);
            }
        });
    }

    /// `ended` once the record is read again, with whether the change was
    /// taken.
    pub(super) fn blots_send_ended(
        &self,
        call: impl FnOnce(String, u64) -> Call,
        then: Option<GuidedStepId>,
        ended: impl FnOnce(&Workbench, bool) + 'static,
    ) {
        let (Some(daemon), Some(project), Some(revision)) = (
            self.daemon(),
            self.project_path(),
            self.guide.blots.with_untracked(BlotsGuide::revision),
        ) else {
            return;
        };
        if self.guide.blots.with_untracked(|g| g.sending) {
            return;
        }
        self.blots_update(|g| {
            g.sending = true;
            g.error = None;
        });
        let sent = daemon.call::<GuidedBlots>(call(project.clone(), revision));
        let wb = self.clone();
        self.task(async move {
            let sent = sent.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            wb.blots_update(|g| g.sending = false);
            match sent {
                Ok(_) => wb.blots_reload_after(then, Some(|wb: &Workbench| ended(wb, true))),
                Err(err) => {
                    super::live().set(None);
                    wb.blots_update(|g| g.error = Some(format!("{err:#}")));
                    wb.blots_reload_after(None, Some(|wb: &Workbench| ended(wb, false)));
                }
            }
        });
    }

    /// Read Again (and the first read): every picture read on the device,
    /// its pictures to look at written. Without sandhill-imaging there,
    /// its review is offered.
    pub fn blots_read(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        if self.guide.blots.with_untracked(|g| g.reading) {
            return;
        }
        self.blots_update(|g| {
            g.reading = true;
            g.error = None;
        });
        let read = daemon.call::<GuidedBlots>(Call::ReadBlots {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let read = read.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            wb.blots_update(|g| g.reading = false);
            match read {
                Ok(_) => {
                    wb.blots_update(|g| g.needs_tools = false);
                    wb.blots_reload(None);
                }
                Err(err) => {
                    let said = format!("{err:#}");
                    wb.blots_update(|g| {
                        g.needs_tools = said.contains("sandhill-imaging");
                        g.error = Some(said);
                    });
                }
            }
        });
    }

    /// The pictures shown, each read once through the device.
    fn blots_load_pictures(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let wanted: Vec<String> = self.guide.blots.with_untracked(|g| {
            g.blots
                .iter()
                .flat_map(|b| &b.pictures)
                .flat_map(|p| [p.display.clone(), p.display_saved.clone()])
                .flatten()
                // The blot for a figure, read again each time it is cut.
                .chain(
                    g.blots
                        .iter()
                        .filter_map(|b| b.figure.as_ref())
                        .map(super::figure_key),
                )
                .filter(|file| !g.shown.contains_key(file))
                .collect()
        });
        if wanted.is_empty() {
            return;
        }
        self.blots_update(|g| {
            for file in &wanted {
                g.shown.insert(file.clone(), None);
            }
        });
        for file in wanted {
            let on_disk = file.split_once('?').map_or(file.as_str(), |(f, _)| f);
            let path = format!("{}/{on_disk}", project.trim_end_matches('/'));
            let wb = self.clone();
            let daemon = daemon.clone();
            let project = project.clone();
            self.task(async move {
                let read = crate::guide::figures::read_picture(&daemon, path).await;
                if wb.project_path().as_deref() != Some(&project) {
                    return;
                }
                if let Ok(url) = read {
                    wb.blots_update(|g| {
                        g.shown.insert(file, Some(url));
                    });
                }
            });
        }
    }

    /// The blot view's width as laid out: drawn again when it changes.
    pub fn blots_width(&self, width: f32) {
        let changed = self
            .guide
            .blots
            .with_untracked(|g| (g.width - width).abs() > 2.0);
        if changed && width > 100.0 {
            self.blots_update(|g| g.width = width);
        }
    }

    // ---- Your blots ---------------------------------------------------------

    /// Your blots' answers as they stand, each typed protein in.
    fn blots_edits(&self) -> sandhill_proto::BlotEdits {
        self.guide.blots.with_untracked(|g| {
            let mut edits = g.edits.clone();
            let pictures = g
                .blots
                .as_ref()
                .map(|b| b.pictures.clone())
                .unwrap_or_default();
            for (picture, field) in &g.proteins {
                let typed = field.get_untracked().trim().to_string();
                let read = pictures
                    .iter()
                    .find(|p| p.id == *picture)
                    .and_then(|p| p.protein.clone())
                    .unwrap_or_default();
                if typed == read {
                    continue;
                }
                let edit = picture_edit(&mut edits, picture);
                edit.protein = Some(typed);
            }
            edits
        })
    }

    fn blots_save_edits(&self, edit: impl FnOnce(&mut sandhill_proto::BlotEdits)) {
        let mut edits = self.blots_edits();
        edit(&mut edits);
        self.blots_update(|g| g.edits = edits.clone());
        self.blots_send(
            move |project, revision| Call::SaveBlots {
                project,
                revision,
                edits,
                confirm: false,
            },
            None,
        );
    }

    pub fn blots_role(&self, picture: String, role: BlotRole) {
        self.blots_save_edits(move |e| picture_edit(e, &picture).role = Some(role));
    }

    pub fn blots_picture_membrane(&self, picture: String, membrane: u32) {
        self.blots_save_edits(move |e| picture_edit(e, &picture).membrane = Some(membrane));
    }

    /// "This is the only picture I have".
    pub fn blots_only_picture(&self, on: bool) {
        self.blots_save_edits(move |e| e.only_picture = on);
    }

    /// Show the bands: dark on light, or as the imager saved them.
    pub fn blots_as_saved(&self, on: bool) {
        self.blots_update(|g| g.as_saved = on);
    }

    /// Continue: the answers saved and the lanes of each membrane found.
    pub fn blots_continue(&self) {
        let edits = self.blots_edits();
        self.blots_send(
            move |project, revision| Call::SaveBlots {
                project,
                revision,
                edits,
                confirm: true,
            },
            Some(GuidedStepId::Lanes),
        );
    }

    /// Add Pictures…: another folder on the analysis's device (the Mac's
    /// own window on this Mac, Sandhill's chooser on a server), its
    /// pictures linked beside these.
    pub fn blots_add_pictures(&self) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let wb = self.clone();
        if self.host == sandhill_link::LOCAL {
            let picked =
                crate::checks::pick_paths(crate::checks::OpenDialog::folders().button_label("Add"));
            self.task(async move {
                if let Ok(Some(paths)) = picked.await
                    && let Some(path) = paths.into_iter().next()
                {
                    wb.blots_take_folder(path.to_string_lossy().into_owned());
                }
            });
            return;
        }
        let dialog = crate::welcome::folder_dialog::FolderDialog::new(
            daemon,
            format!(
                "Add the Pictures in a Folder on {}",
                crate::welcome::host_label(&self.host)
            ),
            "Add".into(),
            None,
            Vec::new(),
            std::rc::Rc::new(move |picked: Option<String>| {
                wb.guide.chooser.set(None);
                if let Some(path) = picked {
                    wb.blots_take_folder(path);
                }
            }),
        );
        self.guide.chooser.set(Some(dialog));
    }

    fn blots_take_folder(&self, folder: String) {
        self.blots_send(
            move |project, revision| Call::AddBlotPictures {
                project,
                revision,
                folder,
            },
            Some(GuidedStepId::Blots),
        );
    }

    /// Add the Antibodies…: open with a row for each protein shown.
    pub fn blots_antibodies(&self, open: bool) {
        if !open {
            self.blots_update(|g| g.antibodies = None);
            return;
        }
        let rows = self.guide.blots.with_untracked(|g| {
            let mut proteins: Vec<String> = Vec::new();
            for p in g.blots.iter().flat_map(|b| &b.pictures) {
                if matches!(p.role, BlotRole::Interest | BlotRole::LoadingProtein)
                    && let Some(name) = &p.protein
                    && !proteins.contains(name)
                {
                    proteins.push(name.clone());
                }
            }
            let saved = g.edits.antibodies.clone();
            (proteins, saved)
        });
        let rows = self.in_window(|| {
            rows.0
                .into_iter()
                .map(|protein| {
                    let a = rows
                        .1
                        .iter()
                        .find(|a| a.protein == protein)
                        .cloned()
                        .unwrap_or_default();
                    AntibodyRow {
                        protein,
                        maker: signal(a.maker),
                        catalogue: signal(a.catalogue),
                        lot: signal(a.lot),
                        rrid: signal(a.rrid),
                        dilution: signal(a.dilution),
                    }
                })
                .collect()
        });
        self.blots_update(|g| g.antibodies = Some(rows));
    }

    pub fn blots_save_antibodies(&self) {
        let rows = self
            .guide
            .blots
            .with_untracked(|g| g.antibodies.clone().unwrap_or_default());
        let antibodies: Vec<BlotAntibody> = rows
            .iter()
            .map(|r| BlotAntibody {
                on: Vec::new(),
                protein: r.protein.clone(),
                maker: r.maker.get_untracked().trim().to_string(),
                catalogue: r.catalogue.get_untracked().trim().to_string(),
                lot: r.lot.get_untracked().trim().to_string(),
                rrid: r.rrid.get_untracked().trim().to_string(),
                dilution: r.dilution.get_untracked().trim().to_string(),
            })
            .filter(|a| {
                !(a.maker.is_empty()
                    && a.catalogue.is_empty()
                    && a.lot.is_empty()
                    && a.rrid.is_empty()
                    && a.dilution.is_empty())
            })
            .collect();
        self.blots_update(|g| g.antibodies = None);
        self.blots_save_edits(move |e| e.antibodies = antibodies);
    }

    // ---- Lanes ----------------------------------------------------------------

    /// Another membrane, once the names typed for this one's lanes are
    /// saved.
    pub fn blots_show_membrane(&self, membrane: u32) {
        self.blots_keep_names(move |wb| wb.blots_membrane_shown(membrane));
    }

    /// `then`, once the names typed for the lanes shown are saved: they wait
    /// for Confirm, also on a membrane that was confirmed before.
    fn blots_keep_names(&self, then: impl FnOnce(&Self) + 'static) {
        if !self.guide.blots.with_untracked(BlotsGuide::names_typed) {
            return then(self);
        }
        let (lanes, sizes) = (self.blots_lanes(), self.blots_marker_sizes());
        self.blots_send_after(self.blots_lanes_call(lanes, sizes, false), None, Some(then));
    }

    /// Lanes is left for another step: the names typed stay with it.
    pub(crate) fn blots_leave_lanes(&self) {
        self.blots_keep_names(|_| {});
    }

    /// The project closes on Lanes: the names typed are on their way to the
    /// background program before it is told so.
    pub(crate) fn blots_closing(&self) {
        let lanes = self.with_quick_untracked(|q| q.step_open == Some(GuidedStepId::Lanes));
        let (Some(true), Some(daemon), Some(project), Some(revision)) = (
            lanes,
            self.daemon(),
            self.project_path(),
            self.guide.blots.with_untracked(BlotsGuide::revision),
        ) else {
            return;
        };
        if self.guide.blots.with_untracked(BlotsGuide::names_typed) {
            let (lanes, sizes) = (self.blots_lanes(), self.blots_marker_sizes());
            let call = self.blots_lanes_call(lanes, sizes, false)(project, revision);
            drop(daemon.call_in_order::<GuidedBlots>(call));
        }
    }

    /// Continue with every membrane confirmed: names typed since, or lanes
    /// that are out of date, are confirmed as they stand first.
    pub fn blots_continue_lanes(&self) {
        let typed = self.guide.blots.with_untracked(BlotsGuide::names_typed);
        let lanes = self.guided_analysis();
        let lanes = lanes.as_ref().and_then(|a| step(a, GuidedStepId::Lanes));
        if !typed && lanes.is_some_and(|s| finished(s.status)) {
            self.update_quick(|q| q.step_open = Some(GuidedStepId::Samples));
            return;
        }
        let (lanes, sizes) = (self.blots_lanes(), self.blots_marker_sizes());
        let call = self.blots_lanes_call(lanes, sizes, true);
        self.blots_send(call, Some(GuidedStepId::Samples));
    }

    fn blots_membrane_shown(&self, membrane: u32) {
        // The name fields are the window's, not the pressed pill's, which
        // goes as the page is drawn with them.
        let rows = self.in_window(|| {
            self.guide.blots.with_untracked(|g| {
                let blots = g.blots.as_ref()?;
                Some((lane_rows(blots, membrane), first_picture(blots, membrane)))
            })
        });
        let Some((lanes, picture)) = rows else {
            return;
        };
        self.blots_update(|g| {
            g.membrane = membrane;
            g.lanes = lanes;
            g.picture = picture;
            g.lane = None;
            // "Remove lane 3?" was about the other membrane's.
            g.removing = None;
            g.profile = None;
        });
    }

    pub fn blots_show_picture(&self, picture: String) {
        self.blots_update(|g| {
            g.picture = Some(picture);
            g.profile = None;
        });
        let lane = self.guide.blots.with_untracked(|g| g.lane);
        if let Some(lane) = lane {
            self.blots_select_lane(lane);
        }
    }

    /// The lanes as they stand on the membrane shown, the names typed in.
    fn blots_lanes(&self) -> Vec<BlotLane> {
        self.guide.blots.with_untracked(|g| {
            g.lanes
                .iter()
                .map(|l| BlotLane {
                    left: l.left,
                    right: l.right,
                    holds: l.holds,
                    sample: if l.holds == BlotLaneHolds::Sample {
                        l.sample.get_untracked().trim().to_string()
                    } else {
                        String::new()
                    },
                    load_ug: l.load_ug,
                })
                .collect()
        })
    }

    fn blots_marker_sizes(&self) -> Vec<f64> {
        self.guide.blots.with_untracked(|g| {
            g.blots
                .as_ref()
                .and_then(|b| b.membranes.iter().find(|m| m.membrane == g.membrane))
                .map(|m| m.marker_sizes.clone())
                .unwrap_or_default()
        })
    }

    /// The lanes saved; Confirm the Lanes and Samples with `confirm`.
    /// Use the Loading Order Again: the shown membrane's lanes named from
    /// its gel's loading order, when as many lanes are there as planned.
    pub fn blots_plan_again(&self) {
        let (planned, membrane) = self.guide.blots.with_untracked(|g| {
            (
                g.blots
                    .as_ref()
                    .map(|b| super::plan_lanes(b, g.membrane))
                    .unwrap_or_default(),
                g.membrane,
            )
        });
        let mut lanes = self.blots_lanes();
        if planned.is_empty() {
            return;
        }
        let planned = planned_for(planned, &lanes);
        if planned.len() != lanes.len() {
            let said = format!(
                "The loading order has {} lanes on gel {membrane}, and {} are placed here: add or remove lanes until they match.",
                planned.len(),
                lanes.len()
            );
            self.blots_update(|g| g.error = Some(said));
            return;
        }
        for (lane, p) in lanes.iter_mut().zip(&planned) {
            lane.holds = match p.holds {
                sandhill_proto::PlannedHolds::Marker => BlotLaneHolds::Marker,
                sandhill_proto::PlannedHolds::Series => BlotLaneHolds::Series,
                sandhill_proto::PlannedHolds::Empty => BlotLaneHolds::Empty,
                sandhill_proto::PlannedHolds::Sample => BlotLaneHolds::Sample,
            };
            lane.sample = if p.holds == sandhill_proto::PlannedHolds::Sample {
                p.sample.clone()
            } else {
                String::new()
            };
            lane.load_ug = p.load_ug;
        }
        self.blots_save_lanes(lanes, self.blots_marker_sizes(), false);
    }

    pub fn blots_save_lanes(&self, lanes: Vec<BlotLane>, sizes: Vec<f64>, confirm: bool) {
        self.blots_send(self.blots_lanes_call(lanes, sizes, confirm), None);
    }

    /// The shown membrane's lanes saved.
    fn blots_lanes_call(
        &self,
        lanes: Vec<BlotLane>,
        sizes: Vec<f64>,
        confirm: bool,
    ) -> impl FnOnce(String, u64) -> Call + use<> {
        let membrane = self.guide.blots.with_untracked(|g| g.membrane);
        move |project, revision| Call::SaveBlotLanes {
            project,
            revision,
            membrane,
            lanes,
            marker_sizes: sizes,
            confirm,
        }
    }

    pub fn blots_confirm_lanes(&self) {
        self.blots_save_lanes(self.blots_lanes(), self.blots_marker_sizes(), true);
    }

    /// A lane's edge dragged on the picture: followed as it moves, saved
    /// when let go.
    pub fn blots_drag(&self, lane: usize, right: bool, by: f64, done: bool) {
        if !done {
            super::live().set(Some(Drag::Lane { lane, right, by }));
            return;
        }
        let mut lanes = self.blots_lanes();
        let Some(l) = lanes.get_mut(lane) else {
            return;
        };
        if right {
            l.right = (l.right + by).max(l.left + 2.0);
        } else {
            l.left = (l.left + by).min(l.right - 2.0);
        }
        lanes.sort_by(|a, b| a.left.total_cmp(&b.left));
        if by.abs() < 0.5 {
            super::live().set(None);
            return;
        }
        self.blots_save_lanes(lanes, self.blots_marker_sizes(), false);
    }

    pub fn blots_holds(&self, lane: usize, holds: BlotLaneHolds) {
        let mut lanes = self.blots_lanes();
        if let Some(l) = lanes.get_mut(lane) {
            l.holds = holds;
        }
        self.blots_save_lanes(lanes, self.blots_marker_sizes(), false);
    }

    /// Add a Lane: one more, as wide as the last, beside it (or in the
    /// widest gap when there is no room on the right).
    pub fn blots_add_lane(&self) {
        let width = self.guide.blots.with_untracked(|g| {
            g.blots
                .as_ref()
                .and_then(|b| {
                    b.pictures
                        .iter()
                        .find(|p| Some(&p.id) == g.picture.as_ref())
                })
                .map_or(0.0, |p| f64::from(p.width))
        });
        let mut lanes = self.blots_lanes();
        let Some(last) = lanes.last().cloned() else {
            return;
        };
        let wide = last.right - last.left;
        let gap = lanes
            .windows(2)
            .map(|w| w[1].left - w[0].right)
            .fold(0.0_f64, f64::max);
        let left = last.right + gap.max(2.0);
        if left + wide <= width || width == 0.0 {
            lanes.push(BlotLane {
                left,
                right: left + wide,
                holds: BlotLaneHolds::Sample,
                sample: String::new(),
                load_ug: None,
            });
        } else {
            let at = (last.left - wide - gap).max(0.0);
            lanes.insert(
                0,
                BlotLane {
                    left: at.min(lanes[0].left - wide - 2.0).max(0.0),
                    right: lanes[0].left - 2.0,
                    holds: BlotLaneHolds::Sample,
                    sample: String::new(),
                    load_ug: None,
                },
            );
        }
        self.blots_save_lanes(lanes, self.blots_marker_sizes(), false);
    }

    /// "Remove Lane 3?" asked in the lane's column; Escape is Cancel.
    pub fn blots_remove_ask(&self, lane: Option<usize>) {
        self.blots_update(|g| g.removing = lane);
    }

    pub fn blots_remove_lane(&self, lane: usize) {
        let mut lanes = self.blots_lanes();
        if lane < lanes.len() && lanes.len() > 1 {
            lanes.remove(lane);
        }
        self.blots_update(|g| g.removing = None);
        self.blots_save_lanes(lanes, self.blots_marker_sizes(), false);
    }

    /// Find the Lanes Again, keeping the names typed for lanes still there.
    pub fn blots_find_lanes(&self, count: Option<u32>, turn: Option<f64>) {
        let membrane = self.guide.blots.with_untracked(|g| g.membrane);
        let lanes = self.blots_lanes();
        let ends = count.and_then(|_| Some((lanes.first()?.left, lanes.last()?.right)));
        self.blots_update(|g| g.asking = None);
        self.blots_keep_names(move |wb| {
            wb.blots_send(
                move |project, revision| Call::FindBlotLanes {
                    project,
                    revision,
                    membrane,
                    count,
                    ends,
                    turn,
                },
                None,
            );
        });
    }

    /// A question under the blot view, opened with its field, or closed.
    pub fn blots_ask(&self, asking: Option<Asking>) {
        let Some(asking) = asking else {
            self.blots_update(|g| g.asking = None);
            return;
        };
        let start = self.guide.blots.with_untracked(|g| {
            let membrane = g
                .blots
                .as_ref()
                .and_then(|b| b.membranes.iter().find(|m| m.membrane == g.membrane));
            match asking {
                Asking::HowMany => g.lanes.len().to_string(),
                Asking::Straighten => membrane.map_or("0".into(), |m| format!("{}", m.turn)),
                Asking::Paste => String::new(),
                Asking::Sizes => membrane
                    .map(|m| {
                        m.marker_sizes
                            .iter()
                            .map(|s| format!("{s}"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default(),
            }
        });
        let field = self.in_window(|| signal(start));
        self.blots_update(|g| g.asking = Some((asking, field)));
    }

    /// The question's answer: How Many Lanes?, Straighten…, the loading
    /// order or the marker's sizes.
    pub fn blots_answer(&self) {
        let Some((asking, field)) = self.guide.blots.with_untracked(|g| g.asking) else {
            return;
        };
        let typed = field.get_untracked();
        match asking {
            Asking::HowMany => match typed.trim().parse::<u32>() {
                Ok(n) if (1..=60).contains(&n) => self.blots_find_lanes(Some(n), None),
                _ => self.blots_update(|g| {
                    g.error = Some("Type a number of lanes from 1 to 60.".into())
                }),
            },
            Asking::Straighten => match typed.trim().trim_end_matches('°').parse::<f64>() {
                Ok(d) if d.abs() <= 20.0 => self.blots_find_lanes(None, Some(d)),
                _ => self.blots_update(|g| {
                    g.error = Some("Type the degrees to turn, from −20 to 20.".into())
                }),
            },
            Asking::Paste => {
                let names = super::loading_order(&typed);
                let mut lanes = self.blots_lanes();
                let mut i = 0;
                for lane in lanes.iter_mut() {
                    if lane.holds != BlotLaneHolds::Sample {
                        continue;
                    }
                    if let Some(name) = names.get(i) {
                        lane.sample = name.clone();
                    }
                    i += 1;
                }
                self.blots_update(|g| g.asking = None);
                self.blots_save_lanes(lanes, self.blots_marker_sizes(), false);
            }
            Asking::Sizes => match super::sizes(&typed) {
                Ok(sizes) => {
                    self.blots_update(|g| g.asking = None);
                    self.blots_save_lanes(self.blots_lanes(), sizes, false);
                }
                Err(e) => self.blots_update(|g| g.error = Some(e)),
            },
        }
    }

    /// One of the common ladders picked in Change the Sizes….
    pub fn blots_ladder(&self, sizes: &[f64]) {
        let text = sizes
            .iter()
            .map(|s| format!("{s}"))
            .collect::<Vec<_>>()
            .join(", ");
        if let Some((_, field)) = self.guide.blots.with_untracked(|g| g.asking) {
            field.set(text);
        }
    }

    pub fn blots_large(&self) {
        self.blots_update(|g| g.large = !g.large);
    }

    // ---- Your samples ---------------------------------------------------------

    pub fn blots_unit(&self, unit: ImageSampleUnit) {
        self.blots_update(|g| g.unit = Some(unit));
    }

    pub fn blots_keep(&self, row: usize, keep: bool) {
        self.blots_update(|g| {
            if let Some(r) = g.samples.get_mut(row) {
                r.keep = keep;
            }
        });
    }

    pub fn blots_save_samples(&self) {
        let samples = self.guide.blots.with_untracked(|g| {
            let saved = g
                .blots
                .as_ref()
                .map(|b| b.samples.clone())
                .unwrap_or_default();
            crate::quick::guided::qpcr::run::samples_of(&saved, g.unit, &g.samples)
        });
        self.blots_send(
            move |project, revision| Call::SaveBlotSamples {
                project,
                revision,
                samples,
            },
            Some(GuidedStepId::Bands),
        );
    }

    // ---- Bands ----------------------------------------------------------------

    fn blots_measure(&self, asks: Vec<BlotAsk>, fixes: Vec<BlotFix>, confirm: bool) {
        let background = self.guide.blots.with_untracked(|g| g.background);
        self.blots_measure_with(asks, fixes, background, confirm);
    }

    fn blots_measure_with(
        &self,
        asks: Vec<BlotAsk>,
        fixes: Vec<BlotFix>,
        background: BlotBackground,
        confirm: bool,
    ) {
        let wb = self.clone();
        self.blots_send_after(
            move |project, revision| Call::MeasureBlotBands {
                project,
                revision,
                asks,
                fixes,
                background,
                confirm,
            },
            None,
            Some(move |_: &Workbench| wb.blots_reload_profile()),
        );
    }

    /// A click on the picture: in a box, its lane's profile; elsewhere (or
    /// after Add a Band) a band asked for there, found in every lane.
    pub fn blots_click(&self, lane: u32, row: f64) {
        let (picture, inside, adding, asks, fixes) = self.guide.blots.with_untracked(|g| {
            let picture = g.picture.clone().unwrap_or_default();
            let inside = g.blots.as_ref().is_some_and(|b| {
                b.bands.iter().any(|band| {
                    band.picture == picture
                        && band.lane == lane
                        && band.top <= row
                        && row <= band.bottom
                })
            });
            let has = g.asks.iter().any(|a| a.picture == picture);
            (
                picture,
                inside,
                g.adding || !has,
                g.asks.clone(),
                g.fixes.clone(),
            )
        });
        if picture.is_empty() {
            return;
        }
        if inside || !adding {
            self.blots_select_lane(lane);
            return;
        }
        let band = asks
            .iter()
            .filter(|a| a.picture == picture)
            .map(|a| a.band + 1)
            .max()
            .unwrap_or(0);
        let mut asks = asks;
        asks.push(BlotAsk {
            picture,
            band,
            lane,
            row,
            whole: false,
        });
        self.blots_update(|g| {
            g.adding = false;
            g.lane = Some(lane);
        });
        self.blots_measure(asks, fixes, false);
    }

    /// Add a Band: the next click asks for another band.
    pub fn blots_add_band(&self) {
        self.blots_update(|g| g.adding = !g.adding);
    }

    /// Find the Bands Again: the boxes on the picture shown found afresh,
    /// its hand fixes dropped.
    pub fn blots_find_bands(&self) {
        let (picture, asks, mut fixes) = self.guide.blots.with_untracked(|g| {
            (
                g.picture.clone().unwrap_or_default(),
                g.asks.clone(),
                g.fixes.clone(),
            )
        });
        fixes.retain(|f| f.picture != picture);
        self.blots_measure(asks, fixes, false);
    }

    pub fn blots_background(&self, background: BlotBackground) {
        let (asks, fixes) = self
            .guide
            .blots
            .with_untracked(|g| (g.asks.clone(), g.fixes.clone()));
        self.blots_update(|g| g.background = background);
        if asks.is_empty() {
            return;
        }
        self.blots_measure_with(asks, fixes, background, false);
    }

    /// A band's box in every lane: from dip to dip, or the whole band
    /// (Q1141). Kept on the band's click, listed under Fixed by hand and in
    /// the report; a lane's box dragged by hand stays as it was.
    pub fn blots_whole(&self, picture: &str, band: u32, whole: bool) {
        let (mut asks, fixes) = self
            .guide
            .blots
            .with_untracked(|g| (g.asks.clone(), g.fixes.clone()));
        let mut changed = false;
        for a in asks
            .iter_mut()
            .filter(|a| a.picture == picture && a.band == band)
        {
            changed |= a.whole != whole;
            a.whole = whole;
        }
        if changed {
            self.blots_measure(asks, fixes, false);
        }
    }

    /// A band's box moved by hand on the profile: kept and listed.
    pub fn blots_fix(&self, band: u32, lane: u32, top: f64, bottom: f64) {
        let (picture, asks, mut fixes) = self.guide.blots.with_untracked(|g| {
            (
                g.picture.clone().unwrap_or_default(),
                g.asks.clone(),
                g.fixes.clone(),
            )
        });
        fixes.retain(|f| !(f.picture == picture && f.band == band && f.lane == lane));
        fixes.push(BlotFix {
            picture,
            band,
            lane,
            top: top.min(bottom - 1.0),
            bottom: bottom.max(top + 1.0),
        });
        self.blots_measure(asks, fixes, false);
    }

    /// A box edge dragged on the profile: followed as it moves.
    pub fn blots_drag_box(&self, band: u32, bottom: bool, by: f64) {
        super::live().set(Some(Drag::Box { band, bottom, by }));
    }

    /// Undo a hand fix.
    pub fn blots_undo_fix(&self, at: usize) {
        let (asks, mut fixes) = self
            .guide
            .blots
            .with_untracked(|g| (g.asks.clone(), g.fixes.clone()));
        if at < fixes.len() {
            fixes.remove(at);
        }
        self.blots_measure(asks, fixes, false);
    }

    /// Continue: the bands kept, then Normalise worked out and opened.
    pub fn blots_continue_bands(&self) {
        let (asks, fixes, background) = self
            .guide
            .blots
            .with_untracked(|g| (g.asks.clone(), g.fixes.clone(), g.background));
        self.blots_send_after(
            move |project, revision| Call::MeasureBlotBands {
                project,
                revision,
                asks,
                fixes,
                background,
                confirm: true,
            },
            None,
            Some(|wb: &Workbench| wb.blots_open_normalise()),
        );
    }

    /// The lane whose profile is shown.
    pub fn blots_select_lane(&self, lane: u32) {
        self.blots_update(|g| g.lane = Some(lane));
        self.blots_reload_profile();
    }

    fn blots_reload_profile(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some((picture, lane)) = self.guide.blots.with_untracked(|g| {
            let measured = g.blots.as_ref().is_some_and(|b| !b.bands.is_empty());
            measured.then_some((g.picture.clone()?, g.lane?))
        }) else {
            return;
        };
        let read = daemon.call::<BlotProfile>(Call::ReadBlotProfile {
            project: project.clone(),
            picture: picture.clone(),
            lane,
        });
        let wb = self.clone();
        self.task(async move {
            let read = read.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            if let Ok(profile) = read {
                wb.blots_update(|g| g.profile = Some((picture, lane, profile)));
            }
        });
    }
}

fn picture_edit<'a>(
    edits: &'a mut sandhill_proto::BlotEdits,
    picture: &str,
) -> &'a mut BlotPictureEdit {
    match edits.pictures.iter().position(|e| e.id == picture) {
        Some(at) => &mut edits.pictures[at],
        None => {
            edits.pictures.push(BlotPictureEdit {
                id: picture.to_string(),
                protein: None,
                role: None,
                membrane: None,
            });
            edits.pictures.last_mut().expect("just pushed")
        }
    }
}

/// The first picture a membrane's lanes and bands are shown on: its
/// total-protein picture, else its first measured picture.
/// The plan's lanes the placed `lanes` stand for: all of them, or all but
/// the marker when one lane fewer is placed and none holds the marker
/// (a chemiluminescence picture rarely shows it). A marker the lanes do
/// hold is never taken for the first sample.
pub fn planned_for(
    planned: Vec<sandhill_proto::PlannedLane>,
    lanes: &[BlotLane],
) -> Vec<sandhill_proto::PlannedLane> {
    if planned.len() == lanes.len() + 1
        && planned[0].holds == sandhill_proto::PlannedHolds::Marker
        && !lanes.iter().any(|l| l.holds == BlotLaneHolds::Marker)
    {
        planned[1..].to_vec()
    } else {
        planned
    }
}

pub fn first_picture(blots: &GuidedBlots, membrane: u32) -> Option<String> {
    let on = |p: &&sandhill_proto::BlotPicture| {
        p.membrane == membrane && !matches!(p.role, BlotRole::NotUsed | BlotRole::Marker)
    };
    blots
        .pictures
        .iter()
        .filter(on)
        .find(|p| p.role == BlotRole::LoadingTotal)
        .or_else(|| blots.pictures.iter().find(on))
        .map(|p| p.id.clone())
}

fn protein_fields(blots: &GuidedBlots) -> Vec<(String, Signal<String>)> {
    blots
        .pictures
        .iter()
        .map(|p| (p.id.clone(), signal(p.protein.clone().unwrap_or_default())))
        .collect()
}

fn lane_rows(blots: &GuidedBlots, membrane: u32) -> Vec<LaneRow> {
    blots
        .membranes
        .iter()
        .find(|m| m.membrane == membrane)
        .map(|m| {
            m.lanes
                .iter()
                .map(|l| LaneRow {
                    left: l.left,
                    right: l.right,
                    holds: l.holds,
                    sample: signal(l.sample.clone()),
                    load_ug: l.load_ug,
                })
                .collect()
        })
        .unwrap_or_default()
}

fn sample_rows(samples: &sandhill_proto::ImageSamples) -> Vec<SampleRow> {
    let group = samples
        .group_factor
        .clone()
        .unwrap_or_else(|| "group".into());
    let batch = samples
        .batch_factor
        .clone()
        .unwrap_or_else(|| "experiment".into());
    samples
        .rows
        .iter()
        .map(|r| SampleRow {
            sample: r.sample.clone(),
            keep: r.keep,
            group: signal(r.factors.get(&group).cloned().unwrap_or_default()),
            experiment: signal(r.factors.get(&batch).cloned().unwrap_or_default()),
        })
        .collect()
}
