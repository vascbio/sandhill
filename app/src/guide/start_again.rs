//! "Start Again in R…" and "Start Again in Python…" (Juanjose, 2026-11-26,
//! answer 5; drawn as `startAgain` in
//! `docs/design/ui/single-cell-python/screens-page.html`): the ☰ menu's row
//! in a single-cell guided analysis, and the card that asks. Confirmed, the
//! background program makes a new analysis beside this one in the other
//! language, with the same data and samples and no results
//! (`Call::GuidedStartAgain`), and it opens. Nothing is removed: this
//! analysis stays as it is.

use std::path::Path;

use nsh_core::prelude::*;
use sandhill_proto::{Call, GuidedKind, GuidedLanguage};

use crate::look::motion::Moves as _;
use crate::look::{self, Floats as _, palette};
use crate::window::button;
use crate::workbench::Workbench;

/// The card, while it asks.
#[derive(Clone, Debug, PartialEq)]
pub struct Asking {
    /// The language of the new analysis: the other one.
    pub language: GuidedLanguage,
    /// The new analysis's name, which is its folder's.
    pub name: String,
    pub counted_cells: bool,
    pub busy: bool,
    pub error: Option<String>,
}

/// The other language.
pub fn other(language: GuidedLanguage) -> GuidedLanguage {
    match language {
        GuidedLanguage::R => GuidedLanguage::Python,
        GuidedLanguage::Python => GuidedLanguage::R,
    }
}

/// The ☰ menu's row: "Start Again in R…".
pub fn menu_label(language: GuidedLanguage) -> String {
    format!("Start Again in {}…", language.label())
}

/// What the card says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Words {
    pub title: String,
    pub body: String,
    pub note: String,
    pub verb: String,
}

fn number(n: usize) -> String {
    const WORDS: [&str; 13] = [
        "no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve",
    ];
    WORDS
        .get(n)
        .map_or_else(|| n.to_string(), |w| (*w).to_owned())
}

/// The card's words for a new analysis `name` in `language`: R's eight
/// steps with Seurat and scop, saving .rds files, or Python's nine with
/// OmicVerse, saving .h5ad files; and which objects the other can't read.
pub fn words(name: &str, language: GuidedLanguage) -> Words {
    let label = language.label();
    let packages = match language {
        GuidedLanguage::R => "Seurat and scop",
        GuidedLanguage::Python => "OmicVerse",
    };
    let steps = number(GuidedKind::SingleCell.steps_in(language).len());
    Words {
        title: format!("Start again in {label}?"),
        body: format!(
            "Sandhill makes a new analysis, {name}, with the same data and samples and no results. It works through {label}'s {steps} steps with {packages}, saving .{} files.",
            language.object_extension()
        ),
        note: format!(
            "This analysis stays as it is. Tables can be opened by either; .{} files can't be read in {label}.",
            other(language).object_extension()
        ),
        verb: format!("Start Again in {label}"),
    }
}

/// The new analysis's name, as the background program makes it: "kang-pbmc
/// (R)", then " 2", " 3"… while a folder of that name is beside it.
pub fn sibling_name(name: &str, language: GuidedLanguage, taken: impl Fn(&str) -> bool) -> String {
    let base = format!("{name} ({})", language.label());
    if !taken(&base) {
        return base;
    }
    (2..1000)
        .map(|n| format!("{base} {n}"))
        .find(|candidate| !taken(candidate))
        .unwrap_or(base)
}

impl Workbench {
    /// The language a single-cell guided analysis would start again in
    /// (tracked); none for bulk.
    pub fn start_again_language(&self) -> Option<GuidedLanguage> {
        self.with_quick(|q| {
            q.analysis
                .as_ref()
                .filter(|a| {
                    a.kind == GuidedKind::SingleCell
                        && (a.reads.is_none() || crate::quick::guided::reads::counted(a))
                })
                .map(|a| other(a.language))
        })
        .flatten()
    }

    /// The ☰ menu's Start Again in R… (or Python…): the card that asks.
    pub fn ask_start_again(&self) {
        let Some(analysis) = self.guided_analysis() else {
            return;
        };
        if analysis.kind != GuidedKind::SingleCell {
            return;
        }
        let language = other(analysis.language);
        // This Mac's folders can be looked at; a server's can't, and its
        // background program adds the number if it needs one.
        let parent = self
            .project_path()
            .filter(|_| self.host == sandhill_link::LOCAL)
            .and_then(|path| Path::new(&path).parent().map(Path::to_path_buf));
        let name = sibling_name(&analysis.name, language, |candidate| {
            parent
                .as_ref()
                .is_some_and(|parent| parent.join(candidate).symlink_metadata().is_ok())
        });
        self.guide.start_again.set(Some(Asking {
            language,
            name,
            counted_cells: analysis.reads.is_some(),
            busy: false,
            error: None,
        }));
    }

    /// Cancel, Escape or a click outside the card.
    pub fn cancel_start_again(&self) {
        if !self
            .guide
            .start_again
            .with_untracked(|a| a.as_ref().is_some_and(|a| a.busy))
        {
            self.guide.start_again.set(None);
        }
    }

    /// Start Again in R (or Python): the new analysis is made and opens.
    pub fn start_again(&self) {
        let Some(asking) = self.guide.start_again.get_untracked().filter(|a| !a.busy) else {
            return;
        };
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        self.guide.start_again.update(|a| {
            if let Some(a) = a {
                a.busy = true;
                a.error = None;
            }
        });
        let made = daemon.call::<String>(Call::GuidedStartAgain {
            project,
            language: asking.language,
        });
        let wb = self.clone();
        self.task(async move {
            match made.await {
                Ok(folder) => {
                    wb.guide.start_again.set(None);
                    crate::shell::open_project(&wb.host, &folder);
                }
                Err(err) => wb.guide.start_again.update(|a| {
                    if let Some(a) = a {
                        a.busy = false;
                        a.error = Some(format!("{err:#}"));
                    }
                }),
            }
        });
    }
}

/// Fades a button and stops its presses while `on` is false.
fn enabled(b: View, on: bool) -> View {
    if on { b } else { b.opacity(0.5).disabled(true) }
}

/// The card that asks (drawn as `startAgain`), over the window: Escape or
/// a click outside is Cancel.
pub fn card(wb: &Workbench) -> AnyElement {
    let wb = wb.clone();
    let asking = wb.guide.start_again;
    dynamic(move || {
        let a = asking.get()?;
        let p = palette();
        let mut words = words(&a.name, a.language);
        if a.counted_cells {
            words.body = format!(
                "Sandhill makes a new analysis, {}, and copies the counted cells and raw droplet matrices. The new Guide starts at Your samples.",
                a.name
            );
        }
        let (cancel, escape, outside, go) = (wb.clone(), wb.clone(), wb.clone(), wb.clone());
        look::on_escape(move || escape.cancel_start_again());
        let verb = if a.busy {
            "Starting Again…".to_owned()
        } else {
            words.verb
        };
        Some(
            view()
                .absolute()
                .inset_0()
                .items_center()
                .justify_center()
                .bg(p.scrim)
                .on_press(move || outside.cancel_start_again())
                .child(
                    view()
                        .w(px(look::CARD_WIDTH))
                        .max_w(relative(0.95))
                        .p(px(look::CARD_PAD))
                        .gap(px(look::GAP_12))
                        .on_float()
                        .rises_in()
                        .test_id("start-again-card")
                        // A click on the card is not outside it.
                        .on_press(|| {})
                        .child(
                            text(words.title)
                                .text_size(move || px(look::title()))
                                .line_height(look::title_line())
                                .font_weight(FontWeight::SEMIBOLD),
                        )
                        .child(text(words.body))
                        .child(
                            text(words.note)
                                .text_size(move || px(look::small()))
                                .text_color(p.muted),
                        )
                        .child(a.error.map(|error| text(error).text_color(p.err)))
                        .child(
                            view()
                                .flex_row()
                                .justify_end()
                                .gap(px(look::GAP_8))
                                .child(enabled(
                                    button("Cancel", false)
                                        .test_id("start-again-cancel")
                                        .on_press(move || cancel.cancel_start_again()),
                                    !a.busy,
                                ))
                                .child(enabled(
                                    button(&verb, true)
                                        .test_id("start-again-go")
                                        .on_press(move || go.start_again()),
                                    !a.busy,
                                )),
                        ),
                ),
        )
    })
    .into_element()
}

#[cfg(test)]
mod tests {
    use sandhill_proto::GuidedLanguage;

    use super::{menu_label, sibling_name, words};

    #[test]
    fn the_card_says_what_starting_again_in_r_makes() {
        let words = words("kang-pbmc (R)", GuidedLanguage::R);
        assert_eq!(menu_label(GuidedLanguage::R), "Start Again in R…");
        assert_eq!(words.title, "Start again in R?");
        assert_eq!(
            words.body,
            "Sandhill makes a new analysis, kang-pbmc (R), with the same data and samples and no results. It works through R's eight steps with Seurat and scop, saving .rds files."
        );
        assert_eq!(
            words.note,
            "This analysis stays as it is. Tables can be opened by either; .h5ad files can't be read in R."
        );
        assert_eq!(words.verb, "Start Again in R");
    }

    #[test]
    fn the_card_mirrors_its_words_for_python() {
        let words = words("kang-pbmc (Python)", GuidedLanguage::Python);
        assert_eq!(menu_label(GuidedLanguage::Python), "Start Again in Python…");
        assert_eq!(words.title, "Start again in Python?");
        assert_eq!(
            words.body,
            "Sandhill makes a new analysis, kang-pbmc (Python), with the same data and samples and no results. It works through Python's nine steps with OmicVerse, saving .h5ad files."
        );
        assert_eq!(
            words.note,
            "This analysis stays as it is. Tables can be opened by either; .rds files can't be read in Python."
        );
        assert_eq!(words.verb, "Start Again in Python");
    }

    #[test]
    fn the_new_name_is_numbered_as_the_background_program_numbers_it() {
        assert_eq!(
            sibling_name("kang-pbmc", GuidedLanguage::R, |_| false),
            "kang-pbmc (R)"
        );
        let taken = ["kang-pbmc (Python)", "kang-pbmc (Python) 2"];
        assert_eq!(
            sibling_name("kang-pbmc", GuidedLanguage::Python, |name| taken
                .contains(&name)),
            "kang-pbmc (Python) 3"
        );
    }
}
