//! Find and replace in the open document's source, across its cell editors
//! (or a script's one editor): a port of `app/src/editor/find.rs`.
//!
//! A bar under the editor's action row: the query ("Find in source"), "N of
//! M", the case ("Aa") and whole-word ("Word") toggles, previous and next,
//! and with ⌥⌘F a second row to replace. ⌘F opens it with the selection as
//! the query, ⌘G and ⇧⌘G go to the next and previous match (wrapping),
//! Return and Shift+Return in the query do the same, Escape closes it.
//!
//! Each editor highlights the matches itself (nsh's `search`); Sandhill
//! keeps the one list of matches across the editors, in order, and moves
//! between them by selecting the match in its editor.

use crate::look::FieldLook as _;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use nsh_base::editor::EditorKept;
use nsh_base::{EditorApi, EditorPosition, EditorSearch, EditorSelection};
use nsh_core::element::after_render;
use nsh_core::prelude::*;
use regex::RegexBuilder;

use crate::look::{self, palette};

/// One match: the editor it is in (its place in the document's order) and
/// its bytes in that editor's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    pub cell: usize,
    pub range: Range<usize>,
}

fn word(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// Every match of `query` in `sources`, in order, not overlapping.
/// Use the editor's Unicode case folding. Matches keep their original
/// UTF-8 byte positions.
pub fn matches(sources: &[String], query: &str, case: bool, whole: bool) -> Vec<Match> {
    if query.is_empty() {
        return Vec::new();
    }
    let Ok(needle) = RegexBuilder::new(&regex::escape(query))
        .case_insensitive(!case)
        .build()
    else {
        return Vec::new();
    };
    let mut result = Vec::new();
    for (cell, source) in sources.iter().enumerate() {
        for found in needle.find_iter(source) {
            let range = found.range();
            if !whole
                || (!source[..range.start].chars().next_back().is_some_and(word)
                    && !source[range.end..].chars().next().is_some_and(word))
            {
                result.push(Match { cell, range });
            }
        }
    }
    result
}

/// The position of byte `at` of `text` in an editor (UTF-16 columns).
pub fn position(text: &str, at: usize) -> EditorPosition {
    let before = &text[..at.min(text.len())];
    let line = before.matches('\n').count() as u32;
    let start = before.rfind('\n').map_or(0, |n| n + 1);
    EditorPosition::new(line, before[start..].encode_utf16().count() as u32)
}

/// An editor the search covers.
#[derive(Clone)]
struct Target {
    order: usize,
    editor: ComponentRef<nsh_base::Editor>,
    view: ElementRef,
}

/// One window's find session.
#[derive(Clone)]
pub struct Find {
    pub open: Signal<bool>,
    pub replacing: Signal<bool>,
    pub query: Signal<String>,
    pub replacement: Signal<String>,
    pub case: Signal<bool>,
    pub word: Signal<bool>,
    /// The matches, across the editors in order.
    pub found: Signal<Vec<Match>>,
    /// The match "N of M" counts from (0 until one is gone to).
    pub current: Signal<usize>,
    /// Whether Next or Previous was used since the query changed.
    navigated: Signal<bool>,
    targets: Rc<RefCell<Vec<Target>>>,
    /// The editor that last took the keyboard (its order).
    focused: Rc<std::cell::Cell<Option<usize>>>,
    has_focus: Rc<std::cell::Cell<bool>>,
    /// Counts editors taking and giving up the keyboard (after they bind
    /// their own keys), so the editor keys follow.
    pub focus_ticks: Signal<u64>,
    query_input: ElementRef,
    /// What the editors about to be made were left with, by their order,
    /// until each has taken it ([`Self::come_back`]).
    kept: Rc<RefCell<HashMap<usize, EditorKept>>>,
}

impl Default for Find {
    fn default() -> Self {
        Self::new()
    }
}

impl Find {
    pub fn new() -> Find {
        Find {
            open: signal(false),
            replacing: signal(false),
            query: signal(String::new()),
            replacement: signal(String::new()),
            case: signal(false),
            word: signal(false),
            found: signal(Vec::new()),
            current: signal(0),
            navigated: signal(false),
            targets: Rc::default(),
            focused: Rc::default(),
            has_focus: Rc::default(),
            focus_ticks: signal(0),
            query_input: element_ref(),
            kept: Rc::default(),
        }
    }

    /// What each editor of the document holds beside its text (its undo,
    /// selections, folds and scroll), by its order, as another document
    /// takes its place. Every editor of a document is made anew when its
    /// tab shows again, and all of them come through [`Self::attach`].
    pub fn leave(&self) -> HashMap<usize, EditorKept> {
        // One left again before it was drawn holds nothing yet.
        let mut kept = std::mem::take(&mut *self.kept.borrow_mut());
        for (order, editor) in self.apis() {
            kept.entry(order).or_insert_with(|| editor.leave());
        }
        kept
    }

    /// The editors attached next are those left with `kept`.
    pub fn come_back(&self, kept: HashMap<usize, EditorKept>) {
        *self.kept.borrow_mut() = kept;
    }

    /// What each editor highlights: the query while the bar is open.
    pub fn search(&self) -> Option<EditorSearch> {
        if !self.open.get() {
            return None;
        }
        let query = self.query.get();
        if query.is_empty() {
            return None;
        }
        let mut s = EditorSearch::new(query);
        s.case_sensitive = self.case.get();
        s.whole_word = self.word.get();
        Some(s)
    }

    /// Lets the search cover `editor`, the `order`th of the document's
    /// editors: it highlights the matches and is reached by Next. Its view
    /// (which the scroll views around it reveal) wraps it, filling what it
    /// is put in.
    pub fn attach(
        &self,
        editor: nsh_base::EditorElement,
        api: ComponentRef<nsh_base::Editor>,
        order: usize,
    ) -> View {
        let holder = element_ref();
        {
            let mut targets = self.targets.borrow_mut();
            targets.retain(|t| t.order != order);
            targets.push(Target {
                order,
                editor: api,
                view: holder,
            });
            targets.sort_by_key(|t| t.order);
        }
        let waiting = self.kept.clone();
        after_render(move || {
            let Some(editor) = api.api::<EditorApi>() else {
                return;
            };
            let kept = waiting.borrow_mut().remove(&order);
            if let Some(kept) = kept {
                editor.come_back(kept);
            }
        });
        let this = self.clone();
        view()
            .flex_1()
            .element_ref(&holder)
            .child(editor.search(move || this.search()))
    }

    /// The `order`th editor took the keyboard.
    pub fn focused(&self, order: usize) {
        self.focused.set(Some(order));
        self.has_focus.set(true);
        self.tick();
    }

    fn tick(&self) {
        let ticks = self.focus_ticks;
        spawn(async move {
            timer(std::time::Duration::ZERO).await;
            ticks.update(|n| *n += 1);
        });
    }

    /// The `order`th editor gave the keyboard up.
    pub fn blurred(&self, order: usize) {
        if self.focused.get() == Some(order) {
            self.has_focus.set(false);
            self.tick();
        }
    }

    /// The place of the editor that has the keyboard now, if one does.
    pub fn focused_order(&self) -> Option<usize> {
        self.has_focus.get().then(|| self.focused.get()).flatten()
    }

    /// The editor that has the keyboard now, if one does.
    pub fn focused_editor(&self) -> Option<Rc<EditorApi>> {
        if !self.has_focus.get() {
            return None;
        }
        self.editor(self.focused.get()?).map(|(api, _)| api)
    }

    /// The text selected in the editor that last had the keyboard.
    pub fn selected_text(&self) -> Option<String> {
        let order = self.focused.get()?;
        let target = self
            .targets
            .borrow()
            .iter()
            .find(|t| t.order == order)
            .cloned()?;
        Some(target.editor.api::<EditorApi>()?.selected_text())
    }

    /// Forgets the editors (another document opened).
    pub fn clear(&self) {
        self.targets.borrow_mut().clear();
        self.kept.borrow_mut().clear();
        self.focused.set(None);
        // The editors went without telling they lost the keyboard: the
        // editor keys unbind.
        self.has_focus.set(false);
        self.tick();
        self.hide();
        self.found.set(Vec::new());
        self.current.set(0);
        self.navigated.set(false);
    }

    fn apis(&self) -> Vec<(usize, Rc<EditorApi>)> {
        self.targets
            .borrow()
            .iter()
            .filter_map(|t| Some((t.order, t.editor.api::<EditorApi>()?)))
            .collect()
    }

    /// Finds again: the query, the options or a text changed.
    pub fn refresh(&self) {
        if !self.open.get_untracked() {
            return;
        }
        let apis = self.apis();
        let sources: Vec<String> = apis.iter().map(|(_, a)| a.value()).collect();
        let found = matches(
            &sources,
            &self.query.get_untracked(),
            self.case.get_untracked(),
            self.word.get_untracked(),
        );
        // `cell` becomes the editor's order, as attached.
        let found: Vec<Match> = found
            .into_iter()
            .map(|m| Match {
                cell: apis[m.cell].0,
                range: m.range,
            })
            .collect();
        let n = found.len();
        self.found.set(found);
        if self.current.get_untracked() >= n {
            self.current.set(0);
        }
    }

    /// Opens the bar (with the replace row for ⌥⌘F), the selected text of
    /// a focused editor as the query, and puts the keyboard in the query.
    pub fn show(&self, replace: bool, selected: Option<String>) {
        batch(|| {
            self.open.set(true);
            if replace {
                self.replacing.set(true);
            }
            if let Some(s) = selected.filter(|s| !s.is_empty() && !s.contains('\n')) {
                self.query.set(s);
                self.current.set(0);
                self.navigated.set(false);
            }
        });
        self.refresh();
        self.query_input.focus();
    }

    /// Closes the bar and its highlights.
    pub fn hide(&self) {
        batch(|| {
            self.open.set(false);
            self.replacing.set(false);
        });
    }

    /// Sets the query, as typing it in the bar does.
    pub fn set_query(&self, query: &str) {
        self.query.set(query.to_string());
        self.requery();
    }

    /// The `order`th editor's methods and view, while it is shown.
    pub fn editor(&self, order: usize) -> Option<(Rc<EditorApi>, ElementRef)> {
        let target = self
            .targets
            .borrow()
            .iter()
            .find(|t| t.order == order)
            .cloned()?;
        Some((target.editor.api::<EditorApi>()?, target.view))
    }

    /// The query, case or word changed.
    fn requery(&self) {
        self.current.set(0);
        self.navigated.set(false);
        self.refresh();
    }

    /// Goes to the next match (`forward`) or the previous one, wrapping.
    pub fn step(&self, forward: bool) {
        if !self.open.get_untracked() {
            if self.query.get_untracked().is_empty() {
                return;
            }
            self.open.set(true);
        }
        self.refresh();
        let n = self.found.with_untracked(Vec::len);
        if n == 0 {
            return;
        }
        let at = self.current.get_untracked().min(n - 1);
        let next = match (self.navigated.get_untracked(), forward) {
            (false, true) => at,
            (false, false) => n - 1,
            (true, true) => (at + 1) % n,
            (true, false) => (at + n - 1) % n,
        };
        self.current.set(next);
        self.navigated.set(true);
        self.reveal(next);
    }

    /// Selects match `i` in its editor and scrolls it into view.
    fn reveal(&self, i: usize) {
        let Some(m) = self.found.with_untracked(|f| f.get(i).cloned()) else {
            return;
        };
        let target = self
            .targets
            .borrow()
            .iter()
            .find(|t| t.order == m.cell)
            .cloned();
        let Some(target) = target else {
            return;
        };
        let Some(api) = target.editor.api::<EditorApi>() else {
            return;
        };
        let text = api.value();
        let (start, end) = (position(&text, m.range.start), position(&text, m.range.end));
        api.set_selections(vec![EditorSelection::new(start, end)]);
        api.reveal_position(start, true);
        // A cell's editor grows with its text inside the cells' scroll view:
        // that one scrolls to it.
        let mut options = nsh_core::RevealOptions::default();
        options.vertical = nsh_core::ScrollAlignment::Nearest;
        target.view.reveal(options);
    }

    /// Replaces the current match (`all`: every match) with the replacement.
    pub fn replace(&self, all: bool) {
        let with = self.replacement.get_untracked();
        if all {
            for (_, api) in self.apis() {
                api.replace_all(with.clone());
            }
            self.refresh();
            return;
        }
        if !self.navigated.get_untracked() {
            self.step(true);
        }
        let Some(m) = self
            .found
            .with_untracked(|f| f.get(self.current.get_untracked()).cloned())
        else {
            return;
        };
        if let Some((_, api)) = self.apis().into_iter().find(|(o, _)| *o == m.cell) {
            api.replace(with);
        }
        self.refresh();
        // On to the match after the replaced one, now at the same place.
        let n = self.found.with_untracked(Vec::len);
        if n > 0 {
            let at = self.current.get_untracked().min(n - 1);
            self.current.set(at);
            self.reveal(at);
        }
    }

    /// The bar's height, for what lays out under it.
    pub fn height(&self) -> f32 {
        if !self.open.get() {
            return 0.0;
        }
        let row = look::control_card();
        let rows = if self.replacing.get() {
            2.0 * row + 4.0
        } else {
            row
        };
        rows + 2.0 * 6.0 + 0.5
    }
}

/// Binds ⌘F, ⌥⌘F, ⌘G and ⇧⌘G for the window, wherever the keyboard is;
/// they act on the find of the project in front (`front`).
pub fn bind_keys(front: impl Fn() -> Option<Find> + 'static) {
    let options = KeyOptions {
        when: nsh_core::keymap::When::Always,
        ..Default::default()
    };
    let front = Rc::new(front);
    let f = front.clone();
    on_key_with("mod+f", options, move |_| {
        if let Some(f) = f() {
            f.show(false, f.selected_text());
        }
    });
    let f = front.clone();
    on_key_with("alt+mod+f", options, move |_| {
        if let Some(f) = f() {
            f.show(true, f.selected_text());
        }
    });
    let f = front.clone();
    on_key_with("mod+g", options, move |_| {
        if let Some(f) = f() {
            f.step(true);
        }
    });
    on_key_with("shift+mod+g", options, move |_| {
        if let Some(f) = front() {
            f.step(false);
        }
    });
}

/// A field of the bar.
fn field(placeholder: &str) -> nsh_core::element::Input {
    let p = palette();
    nsh_core::element::input()
        .placeholder(placeholder.to_string())
        .flex_1()
        .min_w(px(60.0))
        .h(px(look::control_row() + 2.0))
        .px(px(look::GAP_6))
        .field_look()
        .bg(look::liquid::field_fill(p.bg))
        .text_size(move || px(look::small()))
}

/// A text button of the bar ("Aa", "Word", "Replace"), filled while `on`.
fn toggle(label: &str, on: impl Fn() -> bool + 'static) -> View {
    let p = palette();
    view()
        .flex_row()
        .items_center()
        .h(move || px(look::control_row()))
        .px(px(look::TAB_PAD))
        .rounded(px(look::CONTROL_RADIUS))
        .bg(move || if on() { p.ink(10.0) } else { p.ink(0.0) })
        .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
        .child(
            text(label.to_string())
                .text_size(move || px(look::label()))
                .text_color(p.muted),
        )
}

/// An icon button of the bar (the one icon button).
fn icon_button(name: &str, label: &str) -> View {
    look::icon_button(name, false, || false)
        .label(label.to_string())
        .tooltip(look::tip(label))
}

/// The bar, under the editor's action row while find is open.
pub fn find_bar(find: &Find) -> AnyElement {
    let find = find.clone();
    let open = find.open;
    when(
        move || open.get(),
        move || {
            let p = palette();
            let f = find.clone();
            let query = {
                let (on_change, on_key) = (f.clone(), f.clone());
                field("Find in source")
                    .value(move || f.query.get())
                    .element_ref(&f.query_input)
                    .test_id("find-query")
                    .on_change(move |q: &str| {
                        // Only a new query starts over (a field reports
                        // its text again as it loses the keyboard).
                        if on_change.query.with_untracked(|old| old != q) {
                            on_change.query.set(q.to_string());
                            on_change.requery();
                        }
                    })
                    .on_key_down(move |k: &nsh_core::KeyEvent| match k.key.as_ref() {
                        "Enter" => on_key.step(!k.modifiers.shift),
                        "Escape" => on_key.hide(),
                        _ => {}
                    })
            };
            let f = find.clone();
            let (found, current, asked) = (f.found, f.current, f.query);
            // "2 of 5"; none found, in words (idea D; it said "0 of 0").
            let count = text(move || {
                let n = found.with(Vec::len);
                if n == 0 {
                    return if asked.with(String::is_empty) {
                        String::new()
                    } else {
                        "No matches".into()
                    };
                }
                format!("{} of {n}", current.get().min(n - 1) + 1)
            })
            .test_id("find-count")
            .text_size(move || px(look::small()))
            .text_color(p.muted);
            let (c, w) = (f.case, f.word);
            let (fc, fw, prev, next, close) =
                (f.clone(), f.clone(), f.clone(), f.clone(), f.clone());
            let first = view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(look::GAP_4))
                .child(query)
                .child(count)
                .child(toggle("Aa", move || c.get()).on_press(move || {
                    fc.case.update(|v| *v = !*v);
                    fc.requery();
                }))
                .child(toggle("Word", move || w.get()).on_press(move || {
                    fw.word.update(|v| *v = !*v);
                    fw.requery();
                }))
                .child(
                    icon_button("arrow.up", "Previous match (⇧⌘G)")
                        .test_id("find-previous")
                        .on_press(move || prev.step(false)),
                )
                .child(
                    icon_button("arrow.down", "Next match (⌘G)")
                        .test_id("find-next")
                        .on_press(move || next.step(true)),
                )
                .child(
                    icon_button("close", "Close find")
                        .test_id("find-close")
                        .on_press(move || close.hide()),
                );
            let f = find.clone();
            let replacing = f.replacing;
            let second = when(
                move || replacing.get(),
                move || {
                    let (r, one, all) = (f.clone(), f.clone(), f.clone());
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(look::GAP_4))
                        .child(
                            field("Replace with")
                                .value(move || r.replacement.get())
                                .test_id("find-replacement")
                                .on_change(move |t: &str| r.replacement.set(t.to_string())),
                        )
                        .child(
                            toggle("Replace", || false)
                                .test_id("find-replace")
                                .on_press(move || one.replace(false)),
                        )
                        .child(
                            toggle("Replace all", || false)
                                .test_id("find-replace-all")
                                .on_press(move || all.replace(true)),
                        )
                },
            );
            view()
                .gap(px(look::GAP_4))
                .p(px(look::GAP_6))
                .border_b(px(0.5))
                .border_b_color(p.line)
                .child(first)
                .child(second)
        },
    )
    .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// A script's editor left with its caret at line 40, then made again:
    /// by its tab, or by a link to one of its lines in the Terminal.
    #[cfg(target_os = "macos")]
    #[test]
    fn an_editor_comes_back_as_left_and_a_link_to_a_line_goes_to_the_line() {
        use nsh_testing::Headless;
        use std::time::Duration;

        #[component]
        fn Tabs() -> impl IntoElement {
            let wb = crate::workbench::Workbench::new("local".into());
            let script: String = (1..=300).map(|n| format!("counts_{n} <- {n}\n")).collect();
            let script = crate::notebook::parse("de.R", &script).unwrap();
            wb.open_file.set(Some("de.R".into()));
            wb.notebook.set(Some(script));
            let shown = signal(true);
            let said = signal(String::new());
            let left = Rc::new(RefCell::new(HashMap::new()));
            let press = |name: &str, run: Box<dyn Fn()>| {
                view()
                    .test_id(name)
                    .child(text(name.to_string()))
                    .on_press(run)
            };
            let find = wb.find.clone();
            let line_40 = move || {
                let (editor, _) = find.editor(0).unwrap();
                let caret = EditorPosition::new(39, 3);
                editor.set_selections(vec![EditorSelection::caret(caret)]);
            };
            let (find, kept) = (wb.find.clone(), left.clone());
            let leave = move || {
                *kept.borrow_mut() = find.leave();
                find.clear();
                shown.set(false);
            };
            let (find, kept) = (wb.find.clone(), left.clone());
            let back = move || {
                find.come_back(kept.take());
                shown.set(true);
            };
            let link = wb.side.editor_link;
            let to_200 = move || link.set(Some(("de.R".into(), 200, 1)));
            let find = wb.find.clone();
            let ask = move || {
                let (editor, _) = find.editor(0).unwrap();
                let line = editor.selections()[0].head.line + 1;
                let waiting = find.kept.borrow().len();
                said.set(format!("line {line}, {waiting} waiting"));
            };
            let page = wb.clone();
            view()
                .size_full()
                .child(press("caret", Box::new(line_40)))
                .child(press("leave", Box::new(leave)))
                .child(press("back", Box::new(back)))
                .child(press("link", Box::new(to_200)))
                .child(press("ask", Box::new(ask)))
                .child(text(move || said.get()))
                .child(dynamic(move || {
                    if shown.get() {
                        crate::viewers::document_view(&page)
                    } else {
                        text("Another tab").into_element()
                    }
                }))
        }

        let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Tabs>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(700.0), px(600.0));
        let _ = crate::daemon::init_runtime();
        let mut app = Headless::start(config).unwrap();
        let soon = Duration::from_secs(5);
        app.wait_for_within("id:document", soon).unwrap();
        let mut go = |presses: &[&str], says: Option<&str>| {
            for name in presses {
                app.press(&format!("id:{name}")).unwrap();
                app.wait(Duration::from_millis(100)).unwrap();
            }
            if let Some(says) = says {
                app.wait_for_within(&format!("text:{says}"), soon).unwrap();
            }
        };
        go(&["caret", "leave"], Some("Another tab"));
        go(&["back", "ask"], Some("line 40, 0 waiting"));
        go(&["leave"], Some("Another tab"));
        go(&["link", "back", "ask"], Some("line 200, 0 waiting"));
    }

    proptest! {
        #[test]
        fn case_insensitive_find_matches_all_forms_of_sigma(
            prefix in "[a-zA-Z]{1,8}",
            source_sigma in prop::sample::select(vec!['Σ', 'σ', 'ς']),
            query_sigma in prop::sample::select(vec!['Σ', 'σ', 'ς']),
        ) {
            let source = format!("{prefix}{source_sigma}");
            let query = format!("{}{query_sigma}", prefix.to_ascii_uppercase());
            let end = source.len();
            prop_assert_eq!(matches(&[source], &query, false, true), vec![Match { cell: 0, range: 0..end }]);
        }
    }

    #[test]
    fn find_in_any_case_matches_final_sigma_without_changing_byte_offsets() {
        let source = vec!["aΣ ΑΣ ας".into()];
        assert_eq!(
            matches(&source, "AΣ", false, true),
            vec![Match {
                cell: 0,
                range: 0..3
            }]
        );
        assert_eq!(
            matches(&source, "ΑΣ", false, true),
            vec![
                Match {
                    cell: 0,
                    range: 4..8
                },
                Match {
                    cell: 0,
                    range: 9..13
                }
            ]
        );
    }

    #[test]
    fn whole_word_unicode_and_case() {
        let source = vec!["cat cats Cat _cat cat_ 猫cat cat猫 café CAFÉ".into()];
        assert_eq!(
            matches(&source, "cat", false, true)
                .iter()
                .map(|m| m.range.clone())
                .collect::<Vec<_>>(),
            vec![0..3, 9..12]
        );
        assert_eq!(matches(&source, "cat", true, true).len(), 1);
        assert_eq!(matches(&source, "café", false, true).len(), 2);
        assert!(matches(&["İ".into()], "i", false, false).is_empty());
    }

    #[test]
    fn global_index_preserves_cell_and_byte_offsets() {
        let sources = vec!["é x x".into(), "".into(), "x".into()];
        assert_eq!(
            matches(&sources, "x", true, false),
            vec![
                Match {
                    cell: 0,
                    range: 3..4
                },
                Match {
                    cell: 0,
                    range: 5..6
                },
                Match {
                    cell: 2,
                    range: 0..1
                }
            ]
        );
        assert!(matches(&sources, "", true, false).is_empty());
    }

    #[test]
    fn positions_count_utf16_columns() {
        let text = "ab\né😀x";
        assert_eq!(position(text, 0), EditorPosition::new(0, 0));
        assert_eq!(position(text, 3), EditorPosition::new(1, 0));
        // é is one unit, 😀 two.
        assert_eq!(position(text, text.len() - 1), EditorPosition::new(1, 3));
    }
}
