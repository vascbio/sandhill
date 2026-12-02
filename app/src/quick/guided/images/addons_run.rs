//! The add-ons that come only on request (questions 546 and 547): the
//! NVIDIA card for finding cells on a Linux server, and Bio-Formats for
//! the files the Python readers can't open. Each shows its review, with
//! the licences, before anything is added (`plan_imaging_addon`); adding
//! runs as sandhill-imaging's job (`run_imaging_tools`).

use sandhill_proto::{
    Call, CellDevice, ImageAside, ImagingAddon, ImagingCellToolsReview, QuickInstalling,
};

use super::{AddonCard, Work};
use crate::workbench::{Workbench, now_ms};

/// A set-aside file Bio-Formats can read: the reader said so, or it is a
/// format only Bio-Formats opens (Imaris, Olympus .vsi).
pub fn for_bio_formats(aside: &ImageAside) -> bool {
    let ext = aside
        .file
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    let reason = aside.reason.to_ascii_lowercase();
    // A brightfield .vsi belongs with the slides' plan, not here.
    let slide = reason.contains("brightfield") || reason.contains("whole-slide");
    !slide && (aside.reason.contains("Bio-Formats") || matches!(ext.as_str(), "ims" | "vsi"))
}

impl Workbench {
    /// An add-on's review card opened, and its review read.
    pub fn images_addon_open(&self, addon: ImagingAddon) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        self.images_update(|g| {
            g.addon = Some(AddonCard {
                addon,
                review: None,
            })
        });
        let read = daemon.call::<serde_json::Value>(Call::PlanImagingAddon { addon });
        let wb = self.clone();
        self.task(async move {
            let review = read.await.map_err(|e| format!("{e:#}")).and_then(|v| {
                serde_json::from_value::<ImagingCellToolsReview>(v.clone())
                    .map(|r| (r, v["nvidia"].clone()))
                    .map_err(|e| format!("{e:#}"))
            });
            wb.images_update(|g| {
                if let Some(card) = g.addon.as_mut().filter(|c| c.addon == addon) {
                    card.review = Some(review);
                }
            });
        });
    }

    /// The card put away; nothing added.
    pub fn images_addon_close(&self) {
        self.images_update(|g| g.addon = None);
    }

    /// Add Bio-Formats, or Use the Card: the reviewed add-on made as
    /// sandhill-imaging's job. After it, Your images reads the files again
    /// (Bio-Formats), or Find the cells uses the card (NVIDIA).
    pub fn images_addon_add(&self) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let Some((addon, token)) = self.guide.images.with_untracked(|g| {
            let card = g.addon.as_ref()?;
            let token = match &card.review {
                Some(Ok((r, _))) => r.imaging.tools.review.clone()?,
                _ => return None,
            };
            Some((card.addon, token))
        }) else {
            return;
        };
        self.images_update(|g| {
            g.sending = true;
            g.error = None;
            g.failed = None;
            g.after_addon = Some(addon);
        });
        let started = daemon.call::<QuickInstalling>(Call::RunImagingTools { review: token });
        let wb = self.clone();
        self.task(async move {
            match started.await {
                Ok(job) => {
                    wb.images_update(|g| {
                        g.sending = false;
                        g.addon = None;
                    });
                    wb.images_follow(Work::Tools, job.job, Some(job.log), now_ms());
                }
                Err(err) => {
                    wb.images_update(|g| {
                        g.sending = false;
                        g.after_addon = None;
                    });
                    // Each device keeps one review: one read since in another
                    // window is read again here, to be approved once more.
                    if format!("{err:#}").contains("Review sandhill-imaging") {
                        wb.images_addon_open(addon);
                    } else {
                        wb.images_update(|g| {
                            if let Some(card) = g.addon.as_mut() {
                                card.review = Some(Err(format!("{err:#}")));
                            }
                        });
                    }
                }
            }
        });
    }

    /// After an add-on's job: the NVIDIA card is used for the next find;
    /// true when the job was an add-on's.
    pub(super) fn images_after_addon(&self, ok: bool) -> bool {
        let Some(addon) = self.guide.images.with_untracked(|g| g.after_addon) else {
            return false;
        };
        self.images_update(|g| g.after_addon = None);
        if ok && addon == ImagingAddon::Nvidia {
            self.cells_update(|c| c.settings.device = CellDevice::Nvidia);
        }
        // Bio-Formats goes on to read the files again, as a first make does.
        addon == ImagingAddon::Nvidia
    }

    /// Find the cells on the processor again, not the card.
    pub fn images_use_processor(&self) {
        self.cells_update(|c| c.settings.device = CellDevice::Default);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aside(file: &str, reason: &str) -> ImageAside {
        ImageAside {
            file: file.into(),
            field: None,
            reason: reason.into(),
            export: None,
        }
    }

    #[test]
    fn bio_formats_is_offered_for_the_files_it_can_read() {
        assert!(for_bio_formats(&aside(
            "P07_T_field01.ims",
            "This format needs the optional Bio-Formats reader."
        )));
        assert!(for_bio_formats(&aside("P08_T_overview.vsi", "Unreadable.")));
        assert!(!for_bio_formats(&aside("notes.docx", "Not a picture.")));
        assert!(!for_bio_formats(&aside(
            "HE_slide_02.vsi",
            "Brightfield: belongs to the whole-slide workflow."
        )));
    }
}
