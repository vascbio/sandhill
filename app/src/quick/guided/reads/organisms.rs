//! Your reads' organism for a bulk count (`docs/design/fastq-bulk-plan.md`,
//! section 4 and phase 3; not drawn, so built in the drawn look of Your
//! reads' pills and cards): human and mouse from GENCODE, the Ensembl
//! species Sandhill pins (zebrafish and rat), and a person's own reference
//! files, checked on the counting device before they are used.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{
    GuidedOutcome, ReadsOrganism, ReadsReferenceCheck, ReadsReferenceInput, ReadsReferenceSpecies,
    ReadsSelection,
};

use super::view::{card, mark_line, ok_line};
use super::words;
use crate::look;
use crate::quick::guided::listed;
use crate::quick::guided::view::{GUIDE_PROSE, row, t};
use crate::quick::view::{field, gp, line, pill, small_button};
use crate::welcome::widgets::{self, Kind};

/// Your own reference files as chosen, paths on the counting device.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OwnReference {
    pub annotation: Option<String>,
    pub genome: Option<String>,
    pub transcripts: Option<String>,
    /// The background program is checking them.
    pub checking: bool,
    /// What it found, or why it couldn't look.
    pub check: Option<Result<ReadsReferenceCheck, String>>,
}

/// One of your own reference's files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Annotation,
    Genome,
    Transcripts,
}

impl Part {
    pub const ALL: [Part; 3] = [Part::Annotation, Part::Genome, Part::Transcripts];

    pub fn label(self) -> &'static str {
        match self {
            Part::Annotation => "Annotation (GTF)",
            Part::Genome => "Genome (FASTA)",
            Part::Transcripts => "Transcripts (FASTA)",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Part::Annotation => "annotation",
            Part::Genome => "genome",
            Part::Transcripts => "transcripts",
        }
    }

    /// The file's name as the chooser takes it.
    pub fn accepts(self) -> fn(&str) -> bool {
        match self {
            Part::Annotation => is_gtf,
            Part::Genome | Part::Transcripts => is_fasta,
        }
    }
}

/// A GTF annotation, plain or gzipped.
pub fn is_gtf(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".gtf") || lower.ends_with(".gtf.gz")
}

/// A FASTA file, plain or gzipped.
pub fn is_fasta(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let lower = lower.strip_suffix(".gz").unwrap_or(&lower);
    [".fa", ".fasta", ".fna"]
        .iter()
        .any(|end| lower.ends_with(end))
}

impl OwnReference {
    /// The files already in the selection, to change them.
    pub fn from_selection(selection: &ReadsSelection) -> Self {
        match &selection.reference {
            Some(ReadsReferenceInput::Files {
                genome,
                annotation,
                transcripts,
                ..
            }) => OwnReference {
                annotation: Some(annotation.clone()),
                genome: genome.clone(),
                transcripts: transcripts.clone(),
                ..Default::default()
            },
            _ => OwnReference::default(),
        }
    }

    pub fn get(&self, part: Part) -> Option<&String> {
        match part {
            Part::Annotation => self.annotation.as_ref(),
            Part::Genome => self.genome.as_ref(),
            Part::Transcripts => self.transcripts.as_ref(),
        }
    }

    pub fn set(&mut self, part: Part, path: Option<String>) {
        match part {
            Part::Annotation => self.annotation = path,
            Part::Genome => self.genome = path,
            Part::Transcripts => self.transcripts = path,
        }
        self.check = None;
    }

    /// The choice to check and use, once it names an annotation and a
    /// genome or transcripts.
    pub fn input(&self, name: &str) -> Option<ReadsReferenceInput> {
        let name = name.trim();
        let annotation = self.annotation.clone()?;
        (!name.is_empty() && (self.genome.is_some() || self.transcripts.is_some())).then(|| {
            ReadsReferenceInput::Files {
                name: name.to_string(),
                genome: self.genome.clone(),
                annotation,
                transcripts: self.transcripts.clone(),
            }
        })
    }
}

/// A pill in the Organism row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    /// Human or mouse, from GENCODE.
    Gencode(ReadsOrganism),
    /// An Ensembl species by its identifier ("danio_rerio").
    Ensembl(String),
    /// Your own reference files.
    Own,
}

/// What Your reads' organism buttons do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrganismAct {
    Pick(Pick),
    Choose(Part),
    Clear(Part),
    /// Use These Files: checked first, then saved.
    Use,
    /// Cancel: the own files' card closes.
    Cancel,
}

/// The pill picked now: the card being filled counts as Your Own Files.
pub fn picked(selection: &ReadsSelection, own_open: bool) -> Pick {
    if own_open {
        return Pick::Own;
    }
    match &selection.reference {
        None => Pick::Gencode(selection.organism),
        Some(ReadsReferenceInput::Ensembl { species }) => Pick::Ensembl(species.clone()),
        Some(ReadsReferenceInput::Files { .. }) => Pick::Own,
    }
}

/// The pills: human and mouse, the Ensembl species once listed, then your
/// own files.
pub fn choices(species: &[ReadsReferenceSpecies]) -> Vec<(Pick, String)> {
    let mut pills = vec![
        (Pick::Gencode(ReadsOrganism::Human), "Human".to_string()),
        (Pick::Gencode(ReadsOrganism::Mouse), "Mouse".to_string()),
    ];
    for s in species
        .iter()
        .filter(|s| s.organism == ReadsOrganism::Other)
    {
        pills.push((Pick::Ensembl(s.species.clone()), s.name.clone()));
    }
    pills.push((Pick::Own, OWN_PILL.into()));
    pills
}

pub const OWN_PILL: &str = "Your Own Files";

/// The line beside the pills: "It picks the reference: GENCODE 50 for
/// human, M39 for mouse, Ensembl 116 for zebrafish and rat."
pub fn organism_line(species: &[ReadsReferenceSpecies], own: bool) -> String {
    if own {
        return "It uses your own annotation and genome or transcripts.".into();
    }
    let ensembl: Vec<&ReadsReferenceSpecies> = species
        .iter()
        .filter(|s| s.organism == ReadsOrganism::Other)
        .collect();
    if ensembl.is_empty() {
        return words::ORGANISM_LINE.into();
    }
    let mut releases: Vec<&str> = Vec::new();
    for s in &ensembl {
        if !releases.contains(&s.release.as_str()) {
            releases.push(&s.release);
        }
    }
    let parts: Vec<String> = releases
        .iter()
        .map(|release| {
            let names: Vec<String> = ensembl
                .iter()
                .filter(|s| s.release == *release)
                .map(|s| words::lower_first(&s.name))
                .collect();
            format!("Ensembl {release} for {}", listed(&names))
        })
        .collect();
    format!(
        "{}, {}.",
        words::ORGANISM_LINE.trim_end_matches('.'),
        parts.join(", ")
    )
}

/// The own files card's line.
pub fn own_line(device: &words::Device) -> String {
    format!(
        "Choose the annotation (GTF) and the genome, the transcripts or both, on {}. With the genome, Sandhill makes the transcripts from the annotation’s exons and can use the full index; with transcripts only, it uses the smaller index. Sandhill keeps checked copies in its reference folder.",
        device.inside()
    )
}

/// What the check found: "12,345 transcripts in 2,345 genes."
pub fn check_line(check: &ReadsReferenceCheck) -> Option<String> {
    let transcripts = check.transcripts?;
    Some(match check.genes {
        Some(genes) => format!(
            "{} transcripts in {} genes.",
            crate::quick::guided::count(transcripts as u64),
            crate::quick::guided::count(genes as u64)
        ),
        None => format!(
            "{} transcripts.",
            crate::quick::guided::count(transcripts as u64)
        ),
    })
}

// ---- Drawing --------------------------------------------------------------------

/// The Organism row: its pills and the line beside them.
pub fn organism_row(
    selection: &ReadsSelection,
    species: &[ReadsReferenceSpecies],
    own_open: bool,
    usable: bool,
    act: &Rc<dyn Fn(OrganismAct)>,
) -> View {
    let p = gp();
    let now = picked(selection, own_open);
    let mut pills = view().flex_row().flex_wrap().gap(px(look::GAP_2));
    for (pick, label) in choices(species) {
        let on = pick == now;
        let id = match &pick {
            Pick::Gencode(o) => format!("reads-organism-{}", o.name()),
            Pick::Ensembl(s) => format!("reads-organism-{s}"),
            Pick::Own => "reads-organism-own".into(),
        };
        let send = act.clone();
        let target = pick.clone();
        let pl = pill(&label, on, move || send(OrganismAct::Pick(target.clone()))).test_id(&id);
        pills = pills.child(if usable || on {
            pl
        } else {
            widgets::enabled(pl, false)
        });
    }
    row()
        .child(t("Organism"))
        .child(pills)
        .child(line(organism_line(species, now == Pick::Own), p.muted))
}

/// A file's line in the own files card: its label, its name (or None
/// chosen), Choose… and, for the optional ones, Remove.
fn part_line(part: Part, own: &OwnReference, usable: bool, act: &Rc<dyn Fn(OrganismAct)>) -> View {
    let p = gp();
    let chosen = own.get(part);
    let name = chosen.map_or("None chosen".to_string(), |path| {
        words::file_name(path).to_string()
    });
    let (choose, clear) = (act.clone(), act.clone());
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .child(t(part.label()).w(px(look::row() * 5.0)).flex_none())
        .child(
            line(name, if chosen.is_some() { p.text } else { p.muted })
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Middle)
                .flex_1()
                .min_w(px(0.0)),
        )
        .child(
            small_button("Choose…", Kind::Plain, usable, move || {
                choose(OrganismAct::Choose(part))
            })
            .test_id(&format!("reads-own-choose-{}", part.id())),
        )
        .children((part != Part::Annotation && chosen.is_some()).then(|| {
            small_button("Remove", Kind::Plain, usable, move || {
                clear(OrganismAct::Clear(part))
            })
            .test_id(&format!("reads-own-clear-{}", part.id()))
        }))
}

/// Your own reference's card, while its files are chosen: a name, the
/// annotation and the FASTA files, what the check found, then Cancel and
/// Use These Files.
pub fn own_card(
    own: &OwnReference,
    name: Signal<String>,
    device: &words::Device,
    usable: bool,
    act: &Rc<dyn Fn(OrganismAct)>,
) -> View {
    let p = gp();
    let mut c = card("Your reference")
        .w_full()
        .max_w(px(GUIDE_PROSE + 80.0))
        .test_id("reads-own-card")
        .child(line(own_line(device), p.muted))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(t("Name").w(px(look::row() * 5.0)).flex_none())
                .child(
                    field(name, "Its name, such as Axolotl")
                        .flex_1()
                        .min_w(px(0.0))
                        .label("Your reference’s name".to_string())
                        .test_id("reads-own-name"),
                ),
        );
    for part in Part::ALL {
        c = c.child(part_line(part, own, usable && !own.checking, act));
    }
    if own.checking {
        c = c.child(line("Checking the files…", p.muted));
    }
    match &own.check {
        Some(Ok(check)) => {
            if let Some(found) = check_line(check) {
                c = c.child(if check.problems.is_empty() {
                    ok_line(found)
                } else {
                    view().child(line(found, p.muted))
                });
            }
            for problem in &check.problems {
                c = c.child(mark_line(GuidedOutcome::Fail, problem.clone(), false));
            }
        }
        Some(Err(err)) => c = c.child(mark_line(GuidedOutcome::Fail, err.clone(), false)),
        None => {}
    }
    let ready = own.annotation.is_some() && (own.genome.is_some() || own.transcripts.is_some());
    let (cancel, run) = (act.clone(), act.clone());
    c.child(
        row()
            .child(
                small_button("Cancel", Kind::Plain, true, move || {
                    cancel(OrganismAct::Cancel)
                })
                .test_id("reads-own-cancel"),
            )
            .child(
                small_button(
                    "Use These Files",
                    Kind::Primary,
                    usable && ready && !own.checking,
                    move || run(OrganismAct::Use),
                )
                .test_id("reads-own-use"),
            ),
    )
}

/// Your own reference once chosen: its name and files, quietly, with
/// Change Files… before counting starts.
pub fn own_summary(
    selection: &ReadsSelection,
    usable: bool,
    act: &Rc<dyn Fn(OrganismAct)>,
) -> Option<View> {
    let p = gp();
    let Some(ReadsReferenceInput::Files {
        name,
        genome,
        annotation,
        transcripts,
    }) = &selection.reference
    else {
        return None;
    };
    let files: Vec<String> = [Some(annotation), genome.as_ref(), transcripts.as_ref()]
        .into_iter()
        .flatten()
        .map(|path| words::file_name(path).to_string())
        .collect();
    let change = act.clone();
    Some(
        view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(look::GAP_8))
            .max_w(px(GUIDE_PROSE + 80.0))
            .test_id("reads-own-summary")
            .child(view().flex_1().min_w(px(0.0)).child(line(
                format!("Your reference {name}: {}.", files.join(", ")),
                p.muted,
            )))
            .child(
                small_button("Change Files…", Kind::Plain, usable, move || {
                    change(OrganismAct::Pick(Pick::Own))
                })
                .test_id("reads-own-change"),
            ),
    )
}

// ---- On the workbench -------------------------------------------------------------

impl crate::workbench::Workbench {
    /// The published references, for the Organism row and the header.
    pub(crate) fn reads_list_species(&self) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let listed =
            daemon.call::<Vec<ReadsReferenceSpecies>>(sandhill_proto::Call::ListReadsOrganisms);
        let wb = self.clone();
        self.task(async move {
            // An older background program has no list: the row keeps
            // human and mouse.
            if let Ok(species) = listed.await {
                wb.guide.reads.update(|r| r.species = species);
            }
        });
    }

    /// The Organism row's pills and your own files' card.
    pub(crate) fn reads_organism_act(&self, act: OrganismAct) {
        let Some(selection) = self
            .reads_analysis()
            .and_then(|a| a.reads.map(|r| r.selection))
        else {
            return;
        };
        match act {
            OrganismAct::Pick(Pick::Gencode(organism)) => {
                self.guide.reads.update(|r| r.own = None);
                if selection.reference.is_some() || selection.organism != organism {
                    self.reads_edit(|s| {
                        s.organism = organism;
                        s.reference = None;
                    });
                }
            }
            OrganismAct::Pick(Pick::Ensembl(species)) => {
                self.guide.reads.update(|r| r.own = None);
                let same = matches!(
                    &selection.reference,
                    Some(ReadsReferenceInput::Ensembl { species: now }) if *now == species
                );
                if !same {
                    self.reads_edit(|s| {
                        s.organism = ReadsOrganism::Other;
                        s.reference = Some(ReadsReferenceInput::Ensembl { species });
                    });
                }
            }
            OrganismAct::Pick(Pick::Own) => {
                let name = match &selection.reference {
                    Some(ReadsReferenceInput::Files { name, .. }) => name.clone(),
                    _ => String::new(),
                };
                self.guide.reads_own_name.set(name);
                self.guide
                    .reads
                    .update(|r| r.own = Some(OwnReference::from_selection(&selection)));
            }
            OrganismAct::Choose(part) => self.reads_choose_own(part),
            OrganismAct::Clear(part) => self.guide.reads.update(|r| {
                if let Some(own) = r.own.as_mut() {
                    own.set(part, None);
                }
            }),
            OrganismAct::Use => self.reads_use_own(),
            OrganismAct::Cancel => self.guide.reads.update(|r| r.own = None),
        }
    }

    /// Choose… one of your own reference's files, with the device's own
    /// chooser: the Mac's file window, or Sandhill's on a server.
    fn reads_choose_own(&self, part: Part) {
        let wb = self.clone();
        let take = move |path: String| {
            if !(part.accepts())(&path) {
                let why = match part {
                    Part::Annotation => "Choose a GTF annotation: .gtf or .gtf.gz.",
                    Part::Genome | Part::Transcripts => {
                        "Choose a FASTA file: .fa, .fasta or .fna, gzipped or not."
                    }
                };
                wb.guide.reads.update(|r| {
                    if let Some(own) = r.own.as_mut() {
                        own.check = Some(Err(why.into()));
                    }
                });
                return;
            }
            wb.guide.reads.update(|r| {
                if let Some(own) = r.own.as_mut() {
                    own.set(part, Some(path));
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
                    take(path.to_string_lossy().into_owned());
                }
            });
        } else {
            self.reads_pick_on_server(
                format!("Choose the {}", part.label()),
                part.accepts(),
                Rc::new(take),
                None,
            );
        }
    }

    /// Use These Files: the background program checks them on the
    /// counting device; with no problem, they become the reference.
    fn reads_use_own(&self) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let name = self.guide.reads_own_name.get_untracked();
        let Some(input) = self
            .guide
            .reads
            .with_untracked(|r| r.own.as_ref().and_then(|own| own.input(&name)))
        else {
            self.guide.reads.update(|r| {
                if let Some(own) = r.own.as_mut() {
                    own.check = Some(Err(
                        "Name your reference and choose its annotation and a genome or transcripts."
                            .into(),
                    ));
                }
            });
            return;
        };
        self.guide.reads.update(|r| {
            if let Some(own) = r.own.as_mut() {
                own.checking = true;
                own.check = None;
            }
        });
        let checked =
            daemon.call::<ReadsReferenceCheck>(sandhill_proto::Call::CheckReadsReference {
                reference: input.clone(),
                single_cell: false,
            });
        let wb = self.clone();
        self.task(async move {
            let checked = checked.await.map_err(|err| format!("{err:#}"));
            let good = checked.as_ref().is_ok_and(|c| c.problems.is_empty());
            wb.guide.reads.update(|r| {
                if let Some(own) = r.own.as_mut() {
                    own.checking = false;
                    own.check = Some(checked);
                }
                if good {
                    r.own = None;
                }
            });
            if good {
                wb.reads_edit(|s| {
                    s.organism = ReadsOrganism::Other;
                    s.reference = Some(input);
                });
            }
        });
    }
}
