//! Count by Hand for vessels (`docs/protocol.md`, Vessel hand count):
//! five 0.5 mm squares per vessel marker, placed on the fields in the
//! image view (`save_image_vessel_squares`; a move keeps the square's ID),
//! then every vessel clicked in each square with Sandhill's vessels hidden,
//! all five sent together (`confirm_image_vessel_squares`). Any change to
//! the squares clears that marker's earlier hand count.

use sandhill_proto::{Call, ImageRole, ImageVesselHandCount, ImageVesselSquare};

use super::area_facts::{self, SQUARES, SavedSquare};
use super::areas::VesselHand;
use crate::workbench::Workbench;

impl Workbench {
    /// Places a counting square centred at `centre` on `field`, or moves
    /// the square `moving` there. A refusal comes back to show in the
    /// image view; the daemon would refuse it too.
    pub fn images_place_square(
        &self,
        channel: u32,
        field: &str,
        centre: [f64; 2],
        moving: Option<&str>,
    ) -> Result<(), String> {
        let analysis = self.guided_analysis().ok_or("No analysis is open.")?;
        let imaging = analysis.imaging.as_deref().ok_or("No images yet.")?;
        let f = imaging
            .fields
            .iter()
            .find(|f| f.id == field)
            .ok_or("This field isn’t in the analysis.")?;
        if f.role != ImageRole::Sample || f.exclusion.is_some() {
            return Err("Squares go on sample fields in use.".into());
        }
        let frame = area_facts::square_frame(f, imaging.settings.manual_pixel_um, centre)
            .ok_or("A square needs the pixel size, which this field doesn’t have.")?;
        if !area_facts::frame_fits(f, frame) {
            return Err(
                "The whole 0.5 mm square must lie inside the field: click further from its edge."
                    .into(),
            );
        }
        if self.guide.images.with_untracked(|g| g.sending) {
            return Err("Wait for the last square to be saved.".into());
        }
        let facts = area_facts::areas(&analysis);
        let region = area_facts::region_at(&area_facts::regions(&analysis), field, centre);
        let mut list: Vec<ImageVesselSquare> =
            facts.squares(channel).iter().map(placement).collect();
        match moving {
            Some(id) => {
                let square = list
                    .iter_mut()
                    .find(|s| s.id == id)
                    .ok_or("That square is gone.")?;
                square.field = field.to_string();
                square.centre = centre;
                square.region = region;
            }
            None => {
                if list.len() >= SQUARES {
                    return Err(
                        "Five squares are placed: click one, then click where it goes.".into(),
                    );
                }
                let id = new_id(&list);
                list.push(ImageVesselSquare {
                    id,
                    field: field.to_string(),
                    region,
                    centre,
                });
            }
        }
        self.images_save_squares(channel, list);
        Ok(())
    }

    /// Takes a square away.
    pub fn images_remove_square(&self, channel: u32, id: &str) {
        let Some(analysis) = self.guided_analysis() else {
            return;
        };
        let list = area_facts::areas(&analysis)
            .squares(channel)
            .iter()
            .filter(|s| s.id != id)
            .map(placement)
            .collect();
        self.images_save_squares(channel, list);
    }

    fn images_save_squares(&self, channel: u32, squares: Vec<ImageVesselSquare>) {
        self.images_save(
            move |project, revision| Call::SaveImageVesselSquares {
                project,
                revision,
                channel,
                squares,
            },
            None,
        );
    }

    /// Place Squares…: a field in the image view with the marker's squares
    /// to place: the first square's field, else the first sample field a
    /// square fits on.
    pub fn images_place_squares(&self, channel: u32) {
        let Some(analysis) = self.guided_analysis() else {
            return;
        };
        let Some(field) = area_facts::areas(&analysis)
            .squares(channel)
            .first()
            .map(|s| s.field.clone())
            .or_else(|| square_fields(&analysis).into_iter().next())
        else {
            return;
        };
        crate::images::regions::place_squares_next(self, &field, channel);
        self.images_open_field(field);
    }

    /// Count by Hand… for a vessel marker's five squares, or Stop
    /// Counting (`None`).
    pub fn images_vessel_hand(&self, channel: Option<u32>) {
        self.areas_update(|a| {
            a.vessel_hand = channel.map(|channel| VesselHand {
                channel,
                square: 0,
                marks: vec![Vec::new(); SQUARES],
            })
        });
    }

    /// A click in the square shown: a mark, or the mark within `radius`
    /// source pixels taken back.
    pub fn images_vessel_mark(&self, x: f64, y: f64, radius: f64) {
        let Some(square) = self.vessel_square_shown() else {
            return;
        };
        let at = square.keep_inside([x, y]);
        self.areas_update(|a| {
            let Some(hand) = a.vessel_hand.as_mut() else {
                return;
            };
            let Some(marks) = hand.marks.get_mut(hand.square) else {
                return;
            };
            let near = marks
                .iter()
                .position(|m| ((m[0] - x).powi(2) + (m[1] - y).powi(2)).sqrt() <= radius);
            match near {
                Some(i) => {
                    marks.remove(i);
                }
                None => marks.push(at),
            }
        });
    }

    /// Undo: the square's last mark taken back.
    pub fn images_vessel_undo(&self) {
        self.areas_update(|a| {
            if let Some(hand) = a.vessel_hand.as_mut()
                && let Some(marks) = hand.marks.get_mut(hand.square)
            {
                marks.pop();
            }
        });
    }

    /// Next Square, or Finish after the fifth: all five sent together.
    pub fn images_vessel_next(&self) {
        let last = self.areas_with(|a| {
            a.vessel_hand
                .as_ref()
                .map(|h| h.square + 1 >= h.marks.len())
        });
        match last {
            Some(true) => self.images_vessel_confirm(),
            Some(false) => self.areas_update(|a| {
                if let Some(hand) = a.vessel_hand.as_mut() {
                    hand.square += 1;
                }
            }),
            None => {}
        }
    }

    /// The five squares' marks sent (`confirm_image_vessel_squares`); the
    /// comparison shows once they are scored.
    fn images_vessel_confirm(&self) {
        let (Some(daemon), Some((project, revision, _)), Some(analysis)) =
            (self.daemon(), self.areas_target(), self.guided_analysis())
        else {
            return;
        };
        let Some(hand) = self.areas_with(|a| a.vessel_hand.clone()) else {
            return;
        };
        let facts = area_facts::areas(&analysis);
        let squares = facts.squares(hand.channel);
        if squares.len() != SQUARES || self.guide.images.with_untracked(|g| g.sending) {
            return;
        }
        let counts = squares
            .iter()
            .zip(&hand.marks)
            .map(|(s, marks)| ImageVesselHandCount {
                square: s.id.clone(),
                marks: marks.iter().map(|m| s.keep_inside(*m)).collect(),
            })
            .collect();
        self.images_update(|g| {
            g.sending = true;
            g.error = None;
        });
        let sent = daemon.call::<serde_json::Value>(Call::ConfirmImageVesselSquares {
            project: project.clone(),
            revision,
            channel: hand.channel,
            counts,
        });
        let wb = self.clone();
        self.task(async move {
            let sent = sent.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            wb.images_update(|g| {
                g.sending = false;
                match &sent {
                    // Scored: the count put away, the comparison shown.
                    Ok(_) => g.areas.vessel_hand = None,
                    Err(err) => g.error = Some(format!("{err:#}")),
                }
            });
            wb.images_reload();
        });
    }

    /// The square being counted, as saved.
    pub fn vessel_square_shown(&self) -> Option<SavedSquare> {
        let hand = self.areas_with(|a| a.vessel_hand.clone())?;
        let analysis = self.guided_analysis()?;
        area_facts::areas(&analysis)
            .squares(hand.channel)
            .get(hand.square)
            .cloned()
    }
}

fn placement(s: &SavedSquare) -> ImageVesselSquare {
    ImageVesselSquare {
        id: s.id.clone(),
        field: s.field.clone(),
        region: s.region.clone(),
        centre: s.centre,
    }
}

/// A new square's ID, unique among the marker's squares.
fn new_id(list: &[ImageVesselSquare]) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    (0..)
        .map(|n| format!("square-{now}-{n}"))
        .find(|id| !list.iter().any(|s| &s.id == id))
        .unwrap_or_default()
}

/// The sample fields in use that a 0.5 mm square fits on.
pub fn square_fields(analysis: &sandhill_proto::GuidedAnalysis) -> Vec<String> {
    let Some(imaging) = analysis.imaging.as_deref() else {
        return Vec::new();
    };
    imaging
        .fields
        .iter()
        .filter(|f| f.role == ImageRole::Sample && f.exclusion.is_none())
        .filter(|f| {
            let middle = [f64::from(f.width) / 2.0, f64::from(f.height) / 2.0];
            area_facts::square_frame(f, imaging.settings.manual_pixel_um, middle)
                .is_some_and(|frame| area_facts::frame_fits(f, frame))
        })
        .map(|f| f.id.clone())
        .collect()
}
