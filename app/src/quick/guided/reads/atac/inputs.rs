//! Your reads, with group and replicate editable until Find the peaks starts.

use std::collections::BTreeMap;

use nsh_core::prelude::*;
use sandhill_proto::{GuidedOutcome, ReadsOrganism, ReadsSample};

use super::{CONFIRM_FIRST, Draft};
use crate::look::{
    self,
    columns::{column as fits, cut_text, letters, words as words_face},
};
use crate::quick::guided::copying::{typed, yes_no};
use crate::quick::guided::reads::{
    ReadsGuide,
    pipeline::words::{listed, number_word},
    view::{
        Act, ReadsActions, act, card, cell, cell_text, footer_bar, long_cell, mark_line, muted,
        ok_line, scrolling_table, table_box, table_row, tick, title,
    },
    words,
};
use crate::quick::guided::view::{bold, column, prose, row, t};
use crate::quick::single_cell::python::download::decimal_size;
use crate::quick::view::{field, gp, line, pill, small_button};
use crate::welcome::widgets::{self, Kind};

const EXPLANATION: &str = "Check that Sandhill found each sample’s files and its group. Pairs, lanes and names come from the file names; a row’s menu fixes a wrong guess. Groups and replicates are set here, before the peaks are found: nf-core merges each group’s replicates into one track and one set of peaks.";
const GUESSED: &str =
    "The groups and replicates are guesses from the names. Check them, then Confirm the Groups.";
const NO_GUESS: &str = "The names end without a number, so each sample is its own group of one. Give replicates the same group, then Confirm the Groups.";
const SHEET: &str = "An nf-core/atacseq sheet: its sample column is the group, and rows with the same group and replicate are one sample’s lanes or runs.";

pub(crate) struct Page<'a> {
    pub draft: &'a Draft,
    pub guide: &'a ReadsGuide,
    pub fixed: bool,
    pub name: Signal<String>,
    /// A ChIP-seq, CUT&RUN or CUT&Tag plan's answers, when the reads came
    /// for one, and its lines on how the reads differ (phase 5's
    /// `reads-from-plan`).
    pub planned: Option<&'a sandhill_proto::ChipPlan>,
    pub compared: &'a [String],
}

fn groups(draft: &Draft) -> BTreeMap<String, Vec<u32>> {
    let mut groups = BTreeMap::<String, Vec<u32>>::new();
    if let Ok(rows) = draft.assignments() {
        for row in rows {
            groups.entry(row.group).or_default().push(row.replicate);
        }
    }
    for group in groups.values_mut() {
        group.sort_unstable();
    }
    groups
}

fn no_guess(draft: &Draft) -> bool {
    !draft.edited
        && !draft.groups.is_empty()
        && draft.selection.sample_sheet.is_none()
        && draft.groups.iter().all(|row| {
            row.sample == row.group.get_untracked() && row.replicate.get_untracked() == "1"
        })
}

fn confirmed_line(groups: &BTreeMap<String, Vec<u32>>) -> String {
    let names = listed(&groups.keys().cloned().collect::<Vec<_>>());
    let sizes = groups.values().map(Vec::len).collect::<Vec<_>>();
    match sizes.first() {
        Some(&1) if sizes.iter().all(|n| *n == 1) => {
            format!("Groups confirmed: {names}, one replicate each.")
        }
        Some(&size) if sizes.iter().all(|n| *n == size) => format!(
            "Groups confirmed: {names}, {} replicates each.",
            number_word(size)
        ),
        _ => format!("Groups confirmed: {names}."),
    }
}

/// "Two groups of one. …", or "One group of one. …": each sample its own
/// group, when the names end without a number.
fn groups_of_one(total: usize) -> String {
    let n = super::super::pipeline::words::capital(&number_word(total));
    let kind = if total == 1 { "group" } else { "groups" };
    format!("{n} {kind} of one. Find changed regions needs two or more replicates per group.")
}

pub(crate) fn rail(draft: &Draft) -> Option<String> {
    if draft.pending {
        return None;
    }
    let samples: Vec<_> = draft
        .selection
        .samples
        .iter()
        .filter(|s| s.included)
        .collect();
    let n = samples.len();
    let g = groups(draft).len();
    let layout = match samples
        .iter()
        .filter(|s| s.lanes.first().is_some_and(|lane| lane.read2.is_some()))
        .count()
    {
        0 => "single-end",
        paired if paired == n => "paired-end",
        _ => "mixed reads",
    };
    let size = samples.iter().map(|s| words::sample_bytes(s)).sum();
    Some(format!(
        "{n} {} in {g} {}, {layout}, {}",
        if n == 1 { "sample" } else { "samples" },
        if g == 1 { "group" } else { "groups" },
        decimal_size(size)
    ))
}

pub(crate) fn body(page: &Page, a: &ReadsActions, edited: &Act, confirm: &Act) -> View {
    let palette = gp();
    let draft = page.draft;
    let selection = &draft.selection;
    let editable = !page.fixed && !page.guide.saving;
    let no_guess = no_guess(draft);
    let groups = groups(draft);
    let sheet = selection.sample_sheet.as_deref().map(words::file_name);
    let assigned = if draft.pending {
        let message = if no_guess {
            NO_GUESS
        } else if draft.edited || sheet.is_some() {
            "Check the groups and replicates, then Confirm the Groups."
        } else {
            GUESSED
        };
        mark_line(GuidedOutcome::Warning, message, true)
    } else if let Some(sheet) = sheet.filter(|_| draft.from_sheet) {
        ok_line(format!(
            "{sheet} names each sample’s files, group and replicate: used as written."
        ))
    } else {
        ok_line(confirmed_line(&groups))
    };
    let samples = selection
        .samples
        .iter()
        .filter(|sample| sample.included)
        .collect::<Vec<_>>();
    let pairs = if samples
        .iter()
        .all(|s| s.lanes.iter().all(|l| l.read2.is_some()))
        && !samples.is_empty()
        && samples.iter().all(|s| s.lanes.len() == 2)
    {
        "Every sample has a read 1 and a read 2, in two lanes."
    } else {
        words::pairs_check(&selection.samples)
    };
    let mut body = column()
        .test_id("atac-reads")
        .child(title("Your reads"))
        .child(prose(EXPLANATION))
        .child(muted(words::LINKED))
        .child(mark_line(
            if samples.is_empty() {
                GuidedOutcome::Warning
            } else {
                GuidedOutcome::Pass
            },
            pairs,
            samples.is_empty(),
        ))
        .child(assigned)
        .children(crate::quick::guided::reads::view::ends_lines(
            &page.guide.ends_differ,
            selection,
            editable,
            &a.two_samples,
        ))
        .child(bold(words::summary(
            &selection.samples,
            &words::common_folder(selection).unwrap_or_default(),
        )))
        .child(
            row()
                .child(t("Organism"))
                .children(
                    [
                        (ReadsOrganism::Human, "Human"),
                        (ReadsOrganism::Mouse, "Mouse"),
                    ]
                    .into_iter()
                    .map(|(kind, label)| {
                        let choose = a.organism.clone();
                        widgets::enabled(
                            pill(label, selection.organism == kind, move || choose(kind)),
                            editable,
                        )
                    }),
                )
                .child(line(
                    "It picks the reference: GENCODE 50 for human, M39 for mouse.",
                    palette.muted,
                )),
        )
        .child(table(page, a, edited, editable));
    if page.fixed {
        body = body.child(muted("The samples are fixed after finding peaks starts."));
    }
    let mut group_card = card(if draft.from_sheet {
        "Sample sheet"
    } else {
        "Groups"
    });
    if let Some(sheet) = sheet.filter(|_| draft.from_sheet) {
        group_card = group_card
            .child(t(sheet.to_owned()))
            .child(line(SHEET, palette.muted))
            .child(
                small_button("Choose Another…", Kind::Plain, editable, act(&a.sheet))
                    .test_id("reads-choose-sheet"),
            );
    } else if no_guess {
        group_card = group_card.child(line(groups_of_one(groups.len()), palette.muted));
    } else {
        for (group, replicates) in &groups {
            let numbers = listed(&replicates.iter().map(u32::to_string).collect::<Vec<_>>());
            let kind = if replicates.len() == 1 {
                "replicate"
            } else {
                "replicates"
            };
            group_card =
                group_card.child(line(format!("{group}: {kind} {numbers}."), palette.muted));
        }
        if !page.fixed {
            group_card = group_card.child(line(
                if draft.pending {
                    if draft.edited {
                        "Check the groups and replicates."
                    } else {
                        "Guessed from the names. Type in a row to change it."
                    }
                } else {
                    "Confirmed. Typing in a row asks again."
                },
                palette.muted,
            ));
        }
    }
    if draft.pending {
        group_card = group_card.child(
            small_button(
                "Confirm the Groups",
                Kind::Primary,
                editable && !samples.is_empty(),
                act(confirm),
            )
            .test_id("atac-confirm-groups"),
        );
    }
    let checksums = checksum_line(page.guide);
    body = body.child(view().flex_row().flex_wrap().gap(px(look::GAP_8))
        .child(group_card)
        .child(card("Checksums").child(line(checksums, palette.muted)))
        .child(card("Before the pipeline").child(line(
            "Sandhill reads the first pair of each lane for the read length; nf-core’s FastQC checks the rest.", palette.muted,
        ))));
    if let Some(error) = &page.guide.save_error {
        body = body.child(mark_line(GuidedOutcome::Fail, error.clone(), true));
    }
    body
}

pub(crate) fn checksum_line(guide: &ReadsGuide) -> String {
    let Some(state) = &guide.state else {
        return "Looking for a facility’s MD5 list beside the reads…".into();
    };
    let lists = &state.quick_check.checksums;
    if lists.is_empty() {
        return "None found beside the reads. A facility’s MD5 list there would be compared before the pipeline starts.".into();
    }
    lists.iter().map(|list| {
        let name = words::file_name(&list.file);
        if list.selected_files > 0 {
            format!("{name} is beside the reads: Sandhill compares {} files with it before the pipeline starts.", list.selected_files)
        } else {
            format!("{name} is beside the reads. Sandhill compares any matching files before the pipeline starts.")
        }
    }).collect::<Vec<_>>().join("\n")
}

pub(crate) fn footer(page: &Page, next: &Act) -> View {
    let p = gp();
    let ready = !page.draft.pending && !page.guide.saving;
    let (mark, message) = if page.draft.pending {
        (("warning", p.warn), CONFIRM_FIRST)
    } else {
        (("step.done", p.ok), "Ready to continue")
    };
    footer_bar(
        Some(mark),
        message.into(),
        vec![small_button("Continue", Kind::Primary, ready, act(next)).test_id("guided-continue")],
    )
}

fn table(page: &Page, a: &ReadsActions, edited: &Act, editable: bool) -> View {
    let p = gp();
    let draft = page.draft;
    let samples = &draft.selection.samples;
    let h = look::dense_row();
    let guess = draft.pending && !draft.edited && draft.selection.sample_sheet.is_none();
    let used = |sample: &ReadsSample| used(page, sample);
    // What a row's fields say once they are words; a field the user types
    // in has room for as many letters at every size, and never grows.
    let said = |value: fn(&super::GroupField) -> Signal<String>| -> Vec<String> {
        (samples.iter())
            .filter(|sample| !(editable && used(sample)))
            .filter_map(|sample| draft.groups.iter().find(|g| g.sample == sample.name))
            .map(|group| value(group).get_untracked())
            .collect()
    };
    let use_w = use_width(h);
    let sample_w = sample_width(samples, guess, h * 6.0);
    let group_w = fits("Group")
        .words(said(|g| g.group))
        .least(letters(h * 4.6))
        .width();
    let replicate_w = fits("Replicate")
        .words(said(|g| g.replicate))
        .least(letters(h * 3.5))
        .width();
    let reads_w = reads_width(samples, h * 4.8);
    let size_w = size_width(samples, h * 2.8);
    let menu_w = h * 1.3;
    let bold_cell = |s: &str| cell_text(s).font_weight(FontWeight::SEMIBOLD);
    let n = samples.iter().filter(|s| s.included).count();
    let all = if n == 0 {
        Some(false)
    } else if n == samples.len() {
        Some(true)
    } else {
        None
    };
    let change_all = a.tick.clone();
    let mut table = table_box().w_full().test_id("atac-reads-table").child(
        table_row(true, false)
            .child(
                cell(use_w).child(
                    row()
                        .gap(px(look::GAP_4))
                        .child(
                            tick(all, editable, "Use all samples", move |on| {
                                change_all(None, on)
                            })
                            .test_id("atac-use-all"),
                        )
                        .child(bold_cell("Use")),
                ),
            )
            .child(cell(sample_w).child(bold_cell("Sample")))
            .child(cell(group_w).child(bold_cell("Group")))
            .child(cell(replicate_w).child(bold_cell("Replicate")))
            .child(cell(reads_w).child(bold_cell("Reads")))
            .child(long_cell(h * FILES, view().child(bold_cell("Files"))))
            .child(cell(size_w).items_end().child(bold_cell("Size")))
            .child(cell(menu_w)),
    );
    for (ix, sample) in samples.iter().enumerate() {
        let used = used(sample);
        let colour = if used { p.text } else { p.muted };
        let toggle = a.tick.clone();
        let menu = a.menu.clone();
        let choice = draft
            .groups
            .iter()
            .find(|group| group.sample == sample.name);
        let assignment = |label: &str, field_value: Option<Signal<String>>, width, id: &str| {
            let mut column = cell(width);
            if let Some(value) = field_value {
                column = if editable && used {
                    let edited = edited.clone();
                    column
                        .child(
                            field(value, "")
                                .label(format!("{label} for {}", sample.name))
                                .on_change(move |new_value: &str| {
                                    value.set(new_value.to_owned());
                                    edited();
                                })
                                .test_id(&format!("atac-{id}-{ix}")),
                        )
                        .child(typed(value))
                } else {
                    column.child(cell_text(value.get_untracked()).text_color(colour))
                };
            }
            column
        };
        let name = if page.guide.renaming == Some((ix, false)) {
            let done = a.rename_done.clone();
            let cancel = a.rename_cancel.clone();
            cell(sample_w)
                .child(widgets::on_escape(
                    field(page.name, "")
                        .label(format!("New name for {}", sample.name))
                        .test_id("reads-rename-field")
                        .on_submit(move |_: &str| done()),
                    move || cancel(),
                ))
                .child(typed(page.name))
        } else {
            cell(sample_w).child(name_and_guess(&sample.name, guess, colour))
        };
        table = table.child(
            table_row(false, ix % 2 == 1)
                .test_id(&format!("atac-reads-row-{ix}"))
                .child(
                    cell(use_w)
                        .child(tick(
                            Some(used),
                            editable,
                            &format!("Use {}", sample.name),
                            move |on| toggle(Some(ix), on),
                        ))
                        .child(yes_no(used)),
                )
                .child(name)
                .child(assignment(
                    "Group",
                    choice.map(|c| c.group),
                    group_w,
                    "group",
                ))
                .child(assignment(
                    "Replicate",
                    choice.map(|c| c.replicate),
                    replicate_w,
                    "replicate",
                ))
                .child(cell(reads_w).child(cell_text(reads_said(sample)).text_color(colour)))
                .child(files_cell(sample, h))
                .child(
                    cell(size_w).items_end().child(
                        cell_text(size_said(sample))
                            .tabular_nums()
                            .text_color(colour),
                    ),
                )
                .child(cell(menu_w).children(editable.then(|| {
                    widgets::icon_button("more", false)
                        .label(format!("{}’s files and name", sample.name))
                        .on_press(move || menu(ix))
                }))),
        );
    }
    scrolling_table(
        table,
        use_w + sample_w + group_w + replicate_w + reads_w + size_w + menu_w + h * FILES,
    )
}

/// The least room of the files, in rows; they take what the page has more.
pub(super) const FILES: f32 = 4.0;

/// The step still uses the sample: ticked, and not left out by the run.
pub(super) fn used(page: &Page, sample: &ReadsSample) -> bool {
    sample.included
        && !page
            .guide
            .pipeline
            .state
            .as_ref()
            .is_some_and(|state| state.left_out.iter().any(|row| row.sample == sample.name))
}

/// "Use" beside its tick, for all samples.
pub(super) fn use_width(h: f32) -> f32 {
    fits("Use")
        .beside_heading(look::icon() + look::GAP_4)
        .least(h * 2.7)
        .width()
}

/// The names whole, each with its Guess while the groups are guesses.
pub(super) fn sample_width(samples: &[ReadsSample], guess: bool, least: f32) -> f32 {
    let names = words_face().widest(samples.iter().map(|s| &s.name)).ceil();
    let tag = if guess {
        look::GAP_4 + words_face().width("Guess").ceil() + 2.0 * look::GAP_4
    } else {
        0.0
    };
    fits("Sample").holds(names + tag).least(least).width()
}

pub(super) fn name_and_guess(name: &str, guess: bool, colour: AdaptiveColor) -> View {
    let p = gp();
    row()
        .gap(px(look::GAP_4))
        .child(cell_text(name.to_string()).text_color(colour))
        .children(guess.then(|| {
            cell_text("Guess")
                .select_none()
                .text_color(p.muted)
                .px(px(look::GAP_4))
                .rounded(px(look::CONTROL_RADIUS))
                .bg(p.ink(look::ROW_HOVER))
        }))
}

/// "Paired · 2 lanes".
pub(super) fn reads_said(sample: &ReadsSample) -> String {
    let first = sample.lanes.first();
    let layout = if first.is_some_and(|lane| lane.read2.is_some()) {
        "Paired"
    } else {
        "Single"
    };
    if sample.lanes.len() > 1 {
        format!("{layout} · {} lanes", sample.lanes.len())
    } else {
        layout.into()
    }
}

pub(super) fn reads_width(samples: &[ReadsSample], least: f32) -> f32 {
    fits("Reads")
        .words(samples.iter().map(reads_said))
        .least(least)
        .width()
}

pub(super) fn size_said(sample: &ReadsSample) -> String {
    decimal_size(words::sample_bytes(sample))
}

pub(super) fn size_width(samples: &[ReadsSample], least: f32) -> f32 {
    fits("Size")
        .digits(samples.iter().map(size_said))
        .least(least)
        .width()
}

/// A sample's files, by name.
pub(super) fn files_cell(sample: &ReadsSample, h: f32) -> View {
    let muted = gp().muted;
    let files: Vec<&str> = (sample.lanes.iter())
        .flat_map(|lane| lane.files())
        .map(|file| words::file_name(&file.path))
        .collect();
    long_cell(
        h * FILES,
        cut_text(files.join(", "), |t| t.text_color(muted)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// The number a sentence starts with, as a word or in figures.
    fn number_in(sentence: &str) -> usize {
        let first = sentence.split_whitespace().next().unwrap().to_lowercase();
        match first.as_str() {
            "one" => 1,
            "two" => 2,
            "three" => 3,
            "four" => 4,
            n => n.parse().unwrap(),
        }
    }

    proptest! {
        /// For every count, the word agrees with the number (8c8ab0f8:
        /// "One groups of one").
        #[test]
        fn the_group_word_agrees_with_the_number(total in 1..10_000usize) {
            let sentence = groups_of_one(total);
            prop_assert_eq!(number_in(&sentence), total);
            let word = sentence.split_whitespace().nth(1).unwrap();
            prop_assert_eq!(word, if total == 1 { "group" } else { "groups" }, "{}", sentence);
        }

        /// And so do the replicates once the groups are confirmed.
        #[test]
        fn the_replicate_word_agrees_with_the_number(
            size in 1..50usize,
            names in prop::collection::btree_set("[A-Z][a-z0-9]{0,6}", 1..5),
        ) {
            let groups: BTreeMap<String, Vec<u32>> = names
                .into_iter()
                .map(|name| (name, (1..=size as u32).collect()))
                .collect();
            let line = confirmed_line(&groups);
            if size == 1 {
                prop_assert!(line.ends_with(", one replicate each."), "{}", line);
            } else {
                prop_assert!(
                    line.ends_with(&format!(", {} replicates each.", number_word(size))),
                    "{}",
                    line
                );
            }
        }
    }
}
