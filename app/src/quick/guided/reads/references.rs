//! Choosing a reference other than human or mouse on the counting
//! device, for single-cell and for the quick count: Other… opens Ensembl's
//! published species and Use Your Own Files…. Single-cell counting needs a
//! genome FASTA and a GTF annotation; the quick count takes a transcript
//! FASTA too, with the genome or instead of it.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, ReadsOrganism, ReadsReferenceCheck, ReadsReferenceInput, ReadsReferenceSpecies,
};

use super::view::{ReadsActions, ReadsPage, muted};
use super::words;
use crate::quick::guided::view::{bold, column, row, t};
use crate::quick::view::{field, small_button};
use crate::welcome::widgets::Kind;
use crate::workbench::Workbench;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Picker {
    pub(crate) catalog: Option<Result<Vec<ReadsReferenceSpecies>, String>>,
    pub(crate) custom: Option<Custom>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Custom {
    pub(crate) genome: Option<String>,
    pub(crate) annotation: Option<String>,
    /// The quick count only.
    pub(crate) transcripts: Option<String>,
}

impl Custom {
    /// Ready for Use These Files: a GTF annotation with the genome, or for
    /// the quick count the genome, a transcript FASTA or both.
    pub(crate) fn complete(&self, single_cell: bool) -> bool {
        self.annotation.is_some()
            && (self.genome.is_some() || (!single_cell && self.transcripts.is_some()))
    }
}

/// The quick count's line in Your own reference.
pub(crate) const BULK_FILES: &str = "The quick count needs a GTF annotation and a genome FASTA, a transcript FASTA or both. With the genome, Sandhill makes the transcripts from the annotation’s exons; a transcript FASTA alone uses the smaller index.";

#[derive(Clone, Debug)]
pub(crate) enum Pick {
    Open,
    Cancel,
    Published(String),
    OwnFiles,
    File(ReferenceFile),
    Apply,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum ReferenceFile {
    Genome,
    Annotation,
    /// The quick count only.
    Transcripts,
}

impl ReferenceFile {
    fn button(self) -> &'static str {
        match self {
            Self::Genome => "Choose Genome FASTA…",
            Self::Annotation => "Choose GTF Annotation…",
            Self::Transcripts => "Choose Transcript FASTA…",
        }
    }

    pub(crate) fn accepts(self) -> fn(&str) -> bool {
        match self {
            Self::Genome | Self::Transcripts => |name| {
                let lower = name.to_ascii_lowercase();
                let bare = lower.strip_suffix(".gz").unwrap_or(&lower);
                [".fa", ".fasta", ".fna"]
                    .iter()
                    .any(|ext| bare.ends_with(ext))
            },
            Self::Annotation => |name| {
                let lower = name.to_ascii_lowercase();
                lower
                    .strip_suffix(".gz")
                    .unwrap_or(&lower)
                    .ends_with(".gtf")
            },
        }
    }
}

pub(super) fn picker(page: &ReadsPage, a: &ReadsActions) -> Option<View> {
    let picker = page.reads.reference_picker.as_ref()?;
    let usable = !page.reads.saving && !page.fixed;
    let button = |label: &str, act: Pick, kind: Kind, enabled| {
        let pick = a.reference.clone();
        small_button(label, kind, enabled && usable, move || pick(act.clone()))
    };
    let mut view = column().test_id("reads-reference-picker");
    if let Some(files) = &picker.custom {
        let name = page.reference_name;
        let single_cell = page.reads.single_cell;
        let chosen = |file: ReferenceFile, path: &Option<String>| {
            row()
                .child(button(file.button(), Pick::File(file), Kind::Plain, true))
                .children(
                    path.as_deref()
                        .map(|path| t(words::file_name(path).to_owned())),
                )
        };
        view = view
            .child(bold("Your own reference"))
            .child(muted(if single_cell {
                "Single-cell counting needs a genome FASTA and a GTF annotation so it can count introns."
            } else {
                BULK_FILES
            }))
            .child(field(name, "Reference name").label("Reference name").test_id("reads-reference-name"))
            .child(chosen(ReferenceFile::Genome, &files.genome))
            .children((!single_cell).then(|| chosen(ReferenceFile::Transcripts, &files.transcripts)))
            .child(chosen(ReferenceFile::Annotation, &files.annotation))
            .children(page.reads.saving.then(|| muted(if single_cell {
                "Checking the genome and annotation…"
            } else {
                "Checking the files…"
            })))
            .child(row()
                .child(button("Cancel", Pick::Cancel, Kind::Plain, true))
                .child(button("Use These Files", Pick::Apply, Kind::Primary,
                    files.complete(single_cell) && !name.get().trim().is_empty())));
    } else {
        view = view.child(bold("Choose a reference"));
        match &picker.catalog {
            Some(Ok(catalog)) => {
                for item in catalog
                    .iter()
                    .filter(|item| item.organism == ReadsOrganism::Other)
                {
                    view = view.child(
                        row()
                            .child(button(
                                &item.name,
                                Pick::Published(item.species.clone()),
                                Kind::Plain,
                                true,
                            ))
                            .child(muted(format!(
                                "{} · {} {} ({})",
                                item.scientific_name, item.provider, item.release, item.genome
                            ))),
                    );
                }
            }
            Some(Err(error)) => view = view.child(muted(error.clone())),
            None => view = view.child(muted("Looking up references…")),
        }
        view = view.child(
            row()
                .child(button("Cancel", Pick::Cancel, Kind::Plain, true))
                .child(button(
                    "Use Your Own Files…",
                    Pick::OwnFiles,
                    Kind::Plain,
                    true,
                )),
        );
    }
    Some(view)
}

impl Workbench {
    pub(crate) fn reads_reference_pick(&self, action: Pick) {
        match action {
            Pick::Open => self.reads_open_reference_picker(),
            Pick::Cancel => self.reads_update(|r| {
                r.reference_picker = None;
                r.save_error = None;
            }),
            Pick::Published(species) => {
                self.reads_use_reference(ReadsReferenceInput::Ensembl { species })
            }
            Pick::OwnFiles => {
                let (name, files) = match self.reads_selection().and_then(|s| s.reference) {
                    Some(ReadsReferenceInput::Files {
                        name,
                        genome,
                        annotation,
                        transcripts,
                    }) => (
                        name,
                        Custom {
                            genome,
                            annotation: Some(annotation),
                            transcripts,
                        },
                    ),
                    _ => (String::new(), Custom::default()),
                };
                self.guide.reads_reference_name.set(name);
                self.reads_update(|r| {
                    if let Some(picker) = &mut r.reference_picker {
                        picker.custom = Some(files);
                    }
                });
            }
            Pick::File(file) => self.reads_choose_reference_file(file),
            Pick::Apply => self.reads_check_reference_files(),
        }
    }

    fn reads_open_reference_picker(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        self.reads_update(|r| {
            r.reference_picker = Some(Picker::default());
            r.save_error = None;
        });
        let listed = daemon.call::<Vec<ReadsReferenceSpecies>>(Call::ListReadsOrganisms);
        let wb = self.clone();
        self.task(async move {
            let result = listed.await.map_err(|err| format!("{err:#}"));
            if wb.project_path().as_deref() == Some(&project) {
                wb.reads_update(|r| {
                    if let Some(picker) = &mut r.reference_picker {
                        picker.catalog = Some(result);
                    }
                });
            }
        });
    }

    fn reads_use_reference(&self, reference: ReadsReferenceInput) {
        self.reads_edit(|selection| {
            selection.organism = ReadsOrganism::Other;
            selection.reference = Some(reference);
        });
    }

    fn reads_choose_reference_file(&self, file: ReferenceFile) {
        let wb = self.clone();
        let project = self.project_path();
        let accepts = file.accepts();
        let selected = move |path: String| {
            if wb.project_path() != project {
                return;
            }
            wb.reads_update(|r| {
                if let Some(custom) = r.reference_picker.as_mut().and_then(|p| p.custom.as_mut()) {
                    if accepts(&path) {
                        match file {
                            ReferenceFile::Genome => custom.genome = Some(path),
                            ReferenceFile::Annotation => custom.annotation = Some(path),
                            ReferenceFile::Transcripts => custom.transcripts = Some(path),
                        }
                        r.save_error = None;
                    } else {
                        r.save_error = Some(match file {
                            ReferenceFile::Genome => "Choose a genome FASTA file (.fa, .fasta or .fna, optionally gzipped).",
                            ReferenceFile::Annotation => "Choose a GTF annotation file (.gtf, optionally gzipped).",
                            ReferenceFile::Transcripts => "Choose a transcript FASTA file (.fa, .fasta or .fna, optionally gzipped).",
                        }.into());
                    }
                }
            });
        };
        if self.host == sandhill_link::LOCAL {
            let picked = crate::checks::pick_paths(
                nsh_core::file_dialog::OpenDialog::files().button_label("Choose"),
            );
            self.task(async move {
                if let Ok(Some(paths)) = picked.await
                    && let Some(path) = paths.into_iter().next()
                {
                    selected(path.to_string_lossy().into_owned());
                }
            });
        } else {
            self.reads_pick_on_server(
                file.button().trim_end_matches('…').into(),
                accepts,
                Rc::new(selected),
                None,
            );
        }
    }

    fn reads_check_reference_files(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let (single_cell, files) = self.guide.reads.with_untracked(|r| {
            (
                r.single_cell,
                r.reference_picker.as_ref().and_then(|p| p.custom.clone()),
            )
        });
        let Some(files) = files.filter(|files| files.complete(single_cell)) else {
            return;
        };
        let Some(annotation) = files.annotation else {
            return;
        };
        let reference = ReadsReferenceInput::Files {
            name: self
                .guide
                .reads_reference_name
                .get_untracked()
                .trim()
                .into(),
            genome: files.genome,
            annotation,
            // Single-cell counting reads the genome and the annotation.
            transcripts: files.transcripts.filter(|_| !single_cell),
        };
        self.reads_update(|r| {
            r.saving = true;
            r.save_error = None;
        });
        let check = daemon.call::<ReadsReferenceCheck>(Call::CheckReadsReference {
            reference: reference.clone(),
            single_cell,
        });
        let wb = self.clone();
        self.task(async move {
            let answer = check.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            match answer {
                Ok(check) if check.problems.is_empty() => wb.reads_use_reference(reference),
                answer => wb.reads_update(|r| {
                    r.saving = false;
                    r.save_error = Some(match answer {
                        Ok(check) => check.problems.join(" "),
                        Err(err) => format!("{err:#}"),
                    });
                }),
            }
        });
    }
}
