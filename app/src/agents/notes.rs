//! The project notes in the AI pane (`docs/design/rho-ideas-plan.md`, idea
//! A; Juanjose, 2026-12-17, Q1436–Q1440): the card an agent's
//! `notes_suggest` leaves after its reply, whose Add to Notes alone writes
//! the section (Q1438), and the notes on the new conversation page: Open,
//! how many sections and who added the latest, the sections that may be out
//! of date (Q1440), and the open items, each filling the box (Q1439: the
//! agent reads the notes itself; nothing goes with a message).

use nsh_core::prelude::*;
use sandhill_proto::{Call, NOTES_FILE, NotesDecision, NotesSection, NotesStale, NotesSummary};

use crate::{
    icons::{agent as agent_mark, icon},
    look::{self, palette},
    welcome::widgets::{self, Kind, Size},
    workbench::Workbench,
};

/// The open items the page shows, and each one's most lines; the rest are
/// in the notes (Juanjose, 2026-12-21, Q1540 A).
const OPEN_SHOWN: usize = 2;
const OPEN_LINES: u32 = 2;

/// The notes as the daemon last told them.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Notes {
    summary: Signal<Option<NotesSummary>>,
}

impl Notes {
    pub(crate) fn new() -> Self {
        Notes {
            summary: signal(None),
        }
    }

    pub(crate) fn clear(&self) {
        self.summary.set(None);
    }

    /// The project has notes (tracked): the provider notice names them.
    pub(crate) fn exist(&self) -> bool {
        self.summary
            .with(|s| s.as_ref().is_some_and(|s| !s.titles.is_empty()))
    }

    /// The summary, for the check aid.
    pub(crate) fn summary(&self) -> Option<NotesSummary> {
        self.summary.get_untracked()
    }
}

/// Reads the notes from the daemon: when the project opens, when the new
/// conversation page shows (a file may have changed) and when another
/// window changed them.
pub(crate) fn load(wb: &Workbench) {
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let read = daemon.call::<NotesSummary>(Call::NotesSummary {
        project: project.clone(),
    });
    let wb = wb.clone();
    wb.clone().task(async move {
        if let Ok(summary) = read.await
            && wb.project_path().as_deref() == Some(project.as_str())
        {
            set(&wb, summary);
        }
    });
}

/// Reads the notes again each time the new conversation page shows: a
/// file a section names may have changed since, or another window may
/// have added to them.
pub(crate) fn watch(wb: &Workbench) {
    let wb = wb.clone();
    effect(move || {
        if wb.agents.selected.get().is_none() {
            load(&wb);
        }
    });
}

fn set(wb: &Workbench, summary: NotesSummary) {
    let notes = wb.agents.notes.summary;
    if notes.with_untracked(|now| now.as_ref() != Some(&summary)) {
        notes.set(Some(summary));
    }
}

/// Add to Notes (`added` holds the section, the agent and the
/// conversation's name) or Dismiss. The card changes at once; the daemon
/// keeps what was chosen, or the card comes back.
fn decide(wb: &Workbench, key: String, added: Option<(NotesSection, String, String)>) {
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let decision = if added.is_some() {
        NotesDecision::Added
    } else {
        NotesDecision::Dismissed
    };
    wb.agents.notes.summary.update(|now| {
        now.get_or_insert_with(NotesSummary::default)
            .decided
            .insert(key.clone(), decision);
    });
    let call = match added {
        Some((section, agent, conversation)) => Call::NotesAdd {
            project: project.clone(),
            key,
            section,
            agent: Some(agent),
            conversation: Some(conversation),
        },
        None => Call::NotesDismiss {
            project: project.clone(),
            key,
        },
    };
    let reply = daemon.call::<NotesSummary>(call);
    let wb = wb.clone();
    wb.clone().task(async move {
        match reply.await {
            Ok(summary) => {
                if wb.project_path().as_deref() == Some(project.as_str()) {
                    set(&wb, summary);
                }
            }
            Err(err) => {
                wb.agents.problem.set(Some(format!(
                    "The project notes couldn't be changed: {err:#}"
                )));
                load(&wb);
            }
        }
    });
}

/// Opens the notes in the editor's Rendered view.
pub(crate) fn open(wb: &Workbench) {
    wb.open_file(NOTES_FILE.to_string());
    // Opening a document shows its source; the notes are for reading.
    wb.markdown_rendered.set(true);
}

fn small(label: impl Into<String>) -> Text {
    widgets::small(label, palette().muted)
}

fn heading(label: impl Into<String>) -> Text {
    widgets::small(label, palette().text).style_with(|s| s.font_weight(FontWeight::SEMIBOLD))
}

fn row() -> View {
    view().flex_row().items_center().gap(px(look::GAP_4))
}

/// One part of a suggested section: its name, then its items, each with a
/// bullet when there are several, or (the files) on one line, as drawn.
fn part(label: &str, items: &[String], one_line: bool) -> Option<View> {
    if items.is_empty() {
        return None;
    }
    let p = palette();
    let mut part = view().gap(px(look::GAP_2)).child(small(label));
    if one_line {
        return Some(part.child(text(items.join(", ")).text_color(p.text)));
    }
    for item in items {
        let mut line = row().items_start().gap(px(look::GAP_6));
        if items.len() > 1 {
            line = line.child(text("•").text_color(p.muted));
        }
        part = part.child(line.child(text(item.clone()).text_color(p.text).flex_1()));
    }
    Some(part)
}

/// What an agent's suggestion leaves after its reply (Q1438): the section
/// as it would be written, Dismiss and Add to Notes; once added, a line
/// that says so with Open; once dismissed, nothing. Nothing either while
/// General's switch is off, until it is turned on again (Juanjose,
/// 2027-01-01). `step` is the suggestion's step in the open conversation.
pub(crate) fn card(wb: &Workbench, step: String, section: NotesSection) -> AnyElement {
    let asked = wb
        .agents
        .of_current(|c| (c.info.id.clone(), c.info.kind.clone()));
    let Some((conversation, kind)) = asked.get() else {
        return view().into_element();
    };
    let key = format!("{conversation}/{step}");
    let who = super::kind_of(&kind).map_or("The agent", |k| k.name);
    let title = section.title.clone();
    let notes = wb.agents.notes.summary;
    let state = {
        let key = key.clone();
        computed(move || {
            crate::settings::changed();
            let suggest = crate::settings::general().suggest_notes;
            notes.with(|now| {
                now.as_ref()
                    .map(|now| (now.decided.get(&key).copied(), now.titles.contains(&title)))
                    .filter(|(decided, _)| suggest || decided.is_some())
            })
        })
    };
    let wb = wb.clone();
    dynamic(move || {
        // Until the daemon has said, nothing: a card already decided
        // doesn't flash its buttons. Nor one the user wants no more of.
        let Some((decided, replaces)) = state.get() else {
            return view().into_element();
        };
        let p = palette();
        match decided {
            Some(NotesDecision::Dismissed) => view().into_element(),
            Some(NotesDecision::Added) => {
                let wb = wb.clone();
                row()
                    .gap(px(look::GAP_6))
                    .test_id("agent-notes-added")
                    .child(icon("check", look::icon_small, p.muted))
                    .child(small("Added to the project notes"))
                    .child(
                        widgets::button("Open", None, Kind::Plain, Size::Row)
                            .test_id("agent-notes-open")
                            .on_press(move || open(&wb)),
                    )
                    .into_element()
            }
            None => {
                let (dismiss, add) = (wb.clone(), wb.clone());
                let (dismiss_key, add_key) = (key.clone(), key.clone());
                let section_now = section.clone();
                // On KokonutUI's tray and card, Add to Notes in ink
                // (Juanjose, 2026-12-18, Q1469, Q1470).
                let body = view()
                    .w_full()
                    .gap(px(look::GAP_8))
                    .child(
                        row()
                            .gap(px(look::GAP_6))
                            .child(agent_mark(&kind, look::icon_small, p.text))
                            .child(heading(format!(
                                "{who} suggests adding to the project notes"
                            ))),
                    )
                    .child(
                        text(section.title.clone())
                            .text_color(p.text)
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(part("Found", &section.found, false))
                    .child(part("Decided", &section.decided, false))
                    .child(part("Files", &section.files, true))
                    .child(part("Still open", &section.still_open, false))
                    .child(replaces.then(|| {
                        small("Added, it takes the place of the section with the same title.")
                    }))
                    .child(
                        row()
                            .justify_end()
                            .gap(px(look::GAP_4))
                            .child(
                                super::surfaces::ghost_button("Dismiss")
                                    .test_id("agent-notes-dismiss")
                                    .on_press(move || decide(&dismiss, dismiss_key.clone(), None)),
                            )
                            .child(
                                super::surfaces::ink_button("Add to Notes")
                                    .test_id("agent-notes-add")
                                    .on_press(move || {
                                        let name = add.agents.current_untracked();
                                        let name = name.map(|c| c.name()).unwrap_or_default();
                                        let added = (section_now.clone(), who.to_string(), name);
                                        decide(&add, add_key.clone(), Some(added))
                                    }),
                            ),
                    );
                super::surfaces::tray_card(body)
                    .test_id("agent-notes-card")
                    .into_element()
            }
        }
    })
    .into_element()
}

/// "today", "yesterday", else "on Dec 14".
fn when(ms: i64) -> String {
    use chrono::TimeZone as _;
    let Some(at) = chrono::Local.timestamp_millis_opt(ms).single() else {
        return String::new();
    };
    let today = chrono::Local::now().date_naive();
    match (today - at.date_naive()).num_days() {
        0 => "today".into(),
        1 => "yesterday".into(),
        _ => at.format("on %b %-d").to_string(),
    }
}

/// "2 sections · Codex added the latest today".
pub(crate) fn sections_line(summary: &NotesSummary) -> String {
    let count = summary.titles.len();
    let mut line = format!("{count} section{}", if count == 1 { "" } else { "s" });
    if let Some(latest) = &summary.latest {
        let which = if count == 1 { "it" } else { "the latest" };
        line.push_str(&format!(
            " · {} added {which} {}",
            latest.agent,
            when(latest.at_ms)
        ));
    }
    line
}

/// "1 section may be out of date: analysis.qmd changed after it was
/// written."
pub(crate) fn stale_line(stale: &[NotesStale]) -> Option<String> {
    let mut files: Vec<&str> = Vec::new();
    for section in stale {
        for file in &section.files {
            if !files.contains(&file.as_str()) {
                files.push(file);
            }
        }
    }
    let first = files.first()?;
    let named = match files.len() {
        1 => first.to_string(),
        2 => format!("{first} and {}", files[1]),
        n => format!("{first} and {} other files", n - 1),
    };
    Some(if stale.len() == 1 {
        format!("1 section may be out of date: {named} changed after it was written.")
    } else {
        format!(
            "{} sections may be out of date: {named} changed after they were written.",
            stale.len()
        )
    })
}

/// The notes on the new conversation page, a raised card in its group
/// (Juanjose, 2026-12-21, Q1538 A, Q1540): "Project notes" and Open, how
/// many sections and who added the latest, the sections that may be out of
/// date (Q1440), then at most two open items, each a ring and at most two
/// lines ending in "…", and how many more. None until the project has
/// some. Every line wraps inside the card: nsh never shrinks a text that
/// isn't told it may, and the items ran out of the pane before.
pub(crate) fn block(wb: &Workbench) -> Option<View> {
    let summary = wb
        .agents
        .notes
        .summary
        .get()
        .filter(|s| !s.titles.is_empty())?;
    let p = palette();
    let opener = wb.clone();
    let mut card = super::surfaces::raised(view(), look::AI_INNER_RADIUS)
        .w_full()
        .px(px(look::GAP_12))
        .py(px(look::GAP_8))
        .gap(px(look::GAP_4))
        .test_id("agent-notes")
        .child(
            row()
                .w_full()
                .gap(px(look::GAP_6))
                .child(super::view::start_heading("Project notes").flex_1())
                .child(
                    super::surfaces::ghost_button("Open")
                        .mr(px(-look::GAP_6))
                        .test_id("agent-notes-open")
                        .on_press(move || open(&opener)),
                ),
        )
        .child(
            view()
                .w_full()
                .test_id("agent-notes-sections")
                .child(small(sections_line(&summary))),
        );
    if let Some(line) = stale_line(&summary.stale) {
        card = card.child(
            row()
                .w_full()
                .items_start()
                .gap(px(look::GAP_6))
                .test_id("agent-notes-stale")
                .child(
                    icon("warning", look::icon_small, p.warn)
                        .flex_shrink(0.0)
                        .mt(px(look::GAP_2)),
                )
                .child(small(line).flex_1().min_w(px(0.0))),
        );
    }
    for item in summary.open.iter().take(OPEN_SHOWN) {
        let a = wb.agents.clone();
        let words = item.clone();
        card = card.child(
            row()
                .w_full()
                .items_start()
                .gap(px(look::GAP_8))
                .mx(px(-look::GAP_6))
                .px(px(look::GAP_6))
                .py(px(look::GAP_4))
                .rounded(px(look::CONTROL_RADIUS))
                .hover(|s| s.bg(palette().ink(look::ROW_HOVER)))
                .test_id("agent-notes-item")
                .child(
                    view()
                        .size(px(look::AI_NOTE_RING))
                        .mt(move || px(look::ai_note_ring_top()))
                        .rounded_full()
                        .border(px(look::AI_RING))
                        .border_color(p.muted)
                        .flex_shrink(0.0),
                )
                .child(
                    text(item.clone())
                        .text_color(p.text)
                        .number_of_lines(OPEN_LINES)
                        .flex_1()
                        .min_w(px(0.0)),
                )
                // As Start with's pills: the box gets the words, and
                // nothing is sent.
                .on_press(move || a.update_draft(|draft| draft.text = words.clone())),
        );
    }
    let more = summary.open.len().saturating_sub(OPEN_SHOWN);
    if more > 0 {
        card = card.child(small(format!("{more} more in the notes")).test_id("agent-notes-more"));
    }
    Some(card)
}

/// The check aid's `agent notes …` (`checks.rs`): `add` and `dismiss` on
/// the open conversation's latest card, `open`, `load`, and `state`.
pub(crate) fn check(wb: &Workbench, value: &str) -> Result<Option<String>, String> {
    match value {
        "add" | "dismiss" => {
            let c = wb.agents.current().ok_or("no conversation")?;
            let (step, section) = c
                .chart()
                .items
                .into_iter()
                .rev()
                .find_map(|item| match item {
                    super::chat::Item::Notes { step, section, .. } => Some((step, section)),
                    _ => None,
                })
                .ok_or("no suggestion for the notes")?;
            let who = super::kind_of(&c.info.kind).map_or("The agent", |k| k.name);
            let added = (value == "add").then(|| (section, who.to_string(), c.name()));
            decide(wb, format!("{}/{step}", c.info.id), added);
        }
        "open" => open(wb),
        "load" => load(wb),
        "state" => {
            let summary = wb.agents.notes.summary();
            // The open conversation's cards, and its steps' tools.
            let (cards, tools): (Vec<String>, Vec<String>) = wb
                .agents
                .current()
                .map(|c| {
                    let items = c.chart().items;
                    let cards = items
                        .iter()
                        .filter_map(|item| match item {
                            super::chat::Item::Notes { step, section, .. } => {
                                Some(format!("{step}: {}", section.title))
                            }
                            _ => None,
                        })
                        .collect();
                    let tools = items
                        .iter()
                        .flat_map(|item| match item {
                            super::chat::Item::Work { parts, .. } => parts
                                .iter()
                                .filter_map(|part| match part {
                                    super::chat::WorkPart::Step { step, .. } => {
                                        Some(format!("{} {:?}", step.tool, step.status))
                                    }
                                    _ => None,
                                })
                                .collect::<Vec<_>>(),
                            _ => Vec::new(),
                        })
                        .collect();
                    (cards, tools)
                })
                .unwrap_or_default();
            return Ok(Some(format!(
                "agent-notes: {} · cards {cards:?} · steps {tools:?}",
                serde_json::to_string(&summary).unwrap_or_default()
            )));
        }
        other => {
            return Err(format!(
                "agent notes: {other} is not add, dismiss, open, load or state"
            ));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn out_of_date_says_which_files_and_how_many_sections() {
        let one = |title: &str, files: &[&str]| NotesStale {
            title: title.into(),
            files: files.iter().map(|f| f.to_string()).collect(),
        };
        assert_eq!(stale_line(&[]), None);
        assert_eq!(
            stale_line(&[one("Dexamethasone", &["analysis.qmd"])]).unwrap(),
            "1 section may be out of date: analysis.qmd changed after it was written."
        );
        assert_eq!(
            stale_line(&[one(
                "Dexamethasone",
                &["analysis.qmd", "results/deseq2_dex.csv"]
            )])
            .unwrap(),
            "1 section may be out of date: analysis.qmd and results/deseq2_dex.csv changed after it was written."
        );
        assert_eq!(
            stale_line(&[
                one("Dexamethasone", &["analysis.qmd", "a.csv"]),
                one("Donors", &["analysis.qmd", "b.csv"]),
            ])
            .unwrap(),
            "2 sections may be out of date: analysis.qmd and 2 other files changed after they were written."
        );
    }

    #[test]
    fn the_sections_line_names_who_added_the_latest() {
        let mut summary = NotesSummary {
            titles: vec!["Dexamethasone against untreated".into()],
            ..NotesSummary::default()
        };
        assert_eq!(sections_line(&summary), "1 section");
        summary.latest = Some(sandhill_proto::NotesAdded {
            title: "Dexamethasone against untreated".into(),
            agent: "Codex".into(),
            at_ms: chrono::Local::now().timestamp_millis(),
        });
        assert_eq!(sections_line(&summary), "1 section · Codex added it today");
        summary.titles.push("Donors".into());
        assert_eq!(
            sections_line(&summary),
            "2 sections · Codex added the latest today"
        );
    }
}
