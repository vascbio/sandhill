//! The menu bar's Edit ▸ Cut, Copy and Select All in the code editors
//! (scripts, notebook cells, the Quarto page, and the Console's prompt and
//! runs) and in the chat box (`menus.rs`).
//!
//! nsh's editors take the keyboard through a hidden native input one point
//! wide that holds no text (its caret "sink"): the code editor's, and the
//! rich text editor's under the chat box. macOS's Edit items send `cut:`,
//! `copy:` and `selectAll:` to the view that has the keyboard, so they
//! reached that empty input: Cut and Copy were greyed out even with text
//! selected, and Select All selected nothing. ⌘X, ⌘C and ⌘A worked because
//! they are the editors' own key bindings, which nsh runs before the menu
//! bar's keys.
//!
//! While one of these editors has the keyboard, Edit ▸ Select All is
//! Sandhill's, and so are Cut and Copy while text is selected in it (Cut
//! only where the text can be edited): they run the editor's own commands,
//! as those keys do. With nothing selected, Cut and Copy stay macOS's,
//! which grey themselves out unless text selected around the editor can be
//! copied (a conversation's messages above the chat box). Paste stays
//! macOS's: the input passes a paste on to the editor, as ⌘V.

use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use nsh_base::rich_editor::view::{
    RichEditor, RichEditorApi, RichEditorElement, RichEditorSelection,
};
use nsh_base::{Editor, EditorApi, EditorCommand, EditorElement, EditorSelection};
use nsh_core::element::desktop::{self, WindowRef};
use nsh_core::prelude::*;

use crate::workbench::Workbench;

/// The code editor or chat box that has the keyboard in a project's
/// window, for the Edit menu.
#[derive(Clone, Copy)]
pub struct CodeEditors {
    focused: Signal<Option<Focused>>,
    /// The editor given the keyboard (`give`), until one is heard to have
    /// taken it.
    given: Stored<Option<Rc<EditorApi>>>,
    /// Counts the selection reports of the editors (`follow`).
    moves: Signal<u64>,
    /// What the Edit items can do there, read by the menu bar: it is made
    /// again only when this changes, not at each move of the caret.
    edit: Memo<Option<EditorMenu>>,
}

/// One editor that has the keyboard.
#[derive(Clone)]
struct Focused {
    /// Its number, so that a blur arriving after the next editor's focus
    /// forgets only itself.
    id: u64,
    editor: Target,
    window: WindowRef,
}

/// The same editor: the rest is its own for as long as it lives.
impl PartialEq for Focused {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

/// Which kind of editor has the keyboard.
#[derive(Clone)]
enum Target {
    /// A code editor; `read_only`: Cut stays macOS's there.
    Code {
        api: ComponentRef<Editor>,
        read_only: bool,
    },
    /// The chat box (nsh's rich text editor); `editable` says, as it is
    /// read, whether its text can be edited now.
    Chat {
        api: ComponentRef<RichEditor>,
        editable: Rc<dyn Fn() -> bool>,
    },
}

/// What Edit ▸ Cut and Copy can do in the editor that has the keyboard
/// (its Select All always can).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorMenu {
    /// Text is selected.
    pub copy: bool,
    /// Text is selected, and the editor can be edited.
    pub cut: bool,
}

impl Default for CodeEditors {
    fn default() -> Self {
        let focused = signal(None::<Focused>);
        let moves = signal(0u64);
        Self {
            focused,
            given: stored(None),
            moves,
            edit: computed(move || {
                let editor = focused.with(|f| f.as_ref().map(|f| f.editor.clone()))?;
                // Read again at each report of a selection, and when the
                // text changes: text the app gives a code editor (the
                // Console's prompt emptied after a run, a line recalled)
                // moves its selection without a report. The chat box
                // reports its selection at each change of its text.
                let _ = moves.get();
                let (selected, editable) = match editor {
                    Target::Code { api, read_only } => (
                        api.api::<EditorApi>().is_some_and(|api| {
                            let _ = api.text_revision_tracked();
                            any_selected(&api.selections())
                        }),
                        !read_only,
                    ),
                    Target::Chat { api, editable } => (
                        api.api::<RichEditorApi>()
                            .is_some_and(|api| !api.selection().empty),
                        editable(),
                    ),
                };
                Some(EditorMenu {
                    copy: selected,
                    cut: selected && editable,
                })
            }),
        }
    }
}

impl CodeEditors {
    /// A code editor or the chat box has the keyboard: known as it takes
    /// it, a frame or so before the window hears.
    pub(crate) fn taken(&self) -> bool {
        self.focused.with_untracked(Option::is_some)
    }

    /// What Edit ▸ Cut and Copy can do: `None` unless a code editor or
    /// the chat box has the keyboard, when the Edit items are macOS's.
    pub fn edit_menu(&self) -> Option<EditorMenu> {
        self.edit.get()
    }

    /// Edit ▸ Cut, Copy or Select All (`command`), as its key in the
    /// editor that has the keyboard. False when none has it any more, or
    /// its window is not the one in front (a window of the table with no
    /// menus of its own): the menu's own item is then the caller's.
    pub fn run(&self, command: EditorCommand) -> bool {
        let Some(focused) = self.focused.get_untracked() else {
            return false;
        };
        // A window not reported yet is taken to be in front.
        if !untracked(|| focused.window.state().is_none_or(|state| state.focused)) {
            return false;
        }
        match focused.editor {
            Target::Code { api, .. } => {
                let Some(api) = api.api::<EditorApi>() else {
                    return false;
                };
                api.run(command);
            }
            Target::Chat { api, .. } => {
                let Some(api) = api.api::<RichEditorApi>() else {
                    return false;
                };
                match command {
                    EditorCommand::Cut => api.cut(),
                    EditorCommand::Copy => api.copy(),
                    EditorCommand::SelectAll => api.select_all(),
                    _ => return false,
                }
            }
        }
        true
    }

    /// Gives `editor` the keyboard. One pressed at that very moment, which
    /// isn't heard until after, keeps it (`focus`).
    pub(crate) fn give(&self, editor: Rc<EditorApi>) {
        self.given.replace(Some(editor.clone()));
        editor.focus();
    }

    /// `editor` has the keyboard now.
    fn focus(&self, id: u64, editor: Target, window: WindowRef) {
        // Another than the one given it is heard first: it was pressed
        // before, and has just lost the keyboard to that one.
        if let Some(given) = self.given.replace(None) {
            match &editor {
                Target::Code { api, .. } => {
                    if let Some(api) = api.api::<EditorApi>()
                        && !Rc::ptr_eq(&api, &given)
                    {
                        api.focus();
                    }
                }
                Target::Chat { api, .. } => {
                    if let Some(api) = api.api::<RichEditorApi>() {
                        api.focus();
                    }
                }
            }
        }
        self.focused.set(Some(Focused { id, editor, window }));
    }

    /// Text was selected or the selection moved in an editor.
    fn moved(&self) {
        self.moves.update(|n| *n = n.wrapping_add(1));
    }

    /// Forgets editor `id` if it is the one the menu acts on.
    fn forget(&self, id: u64) {
        if self
            .focused
            .with_untracked(|f| f.as_ref().is_some_and(|f| f.id == id))
        {
            self.focused.set(None);
        }
    }
}

/// A number for each editor followed, so that one's blur forgets only it.
fn next_id() -> u64 {
    static EDITORS: AtomicU64 = AtomicU64::new(0);
    EDITORS.fetch_add(1, Ordering::Relaxed)
}

/// `editor` (whose methods `api` reaches) tells the Edit menu when it has
/// the keyboard and whether code is selected in it; `read_only`: Cut stays
/// macOS's there (greyed out), as ⌘X only copies.
pub fn follow(
    wb: &Workbench,
    editor: EditorElement,
    api: ComponentRef<Editor>,
    read_only: bool,
) -> EditorElement {
    let id = next_id();
    let editors = wb.code_editors;
    let window = desktop::current_window();
    cleanup(move || editors.forget(id));
    editor
        .on_focus(move || {
            editors.focus(id, Target::Code { api, read_only }, window.clone());
        })
        .on_blur(move || editors.forget(id))
        .on_selection_change(move |_: &Vec<EditorSelection>| editors.moved())
}

/// The chat box (`editor`, whose methods `api` reaches) tells the Edit
/// menu when it has the keyboard and whether text is selected in it;
/// `editable` says whether its text can be edited now (Cut stays macOS's,
/// greyed out, while it can't).
pub fn follow_chat(
    wb: &Workbench,
    editor: RichEditorElement,
    api: ComponentRef<RichEditor>,
    editable: Rc<dyn Fn() -> bool>,
) -> RichEditorElement {
    let id = next_id();
    let editors = wb.code_editors;
    let window = desktop::current_window();
    cleanup(move || editors.forget(id));
    editor
        .on_focus(move || {
            let editable = editable.clone();
            editors.focus(id, Target::Chat { api, editable }, window.clone());
        })
        .on_blur(move || editors.forget(id))
        .on_selection_change(move |_: &RichEditorSelection| editors.moved())
}

/// Some code is selected: a selection that is more than a caret.
fn any_selected(selections: &[EditorSelection]) -> bool {
    selections.iter().any(|s| s.anchor != s.head)
}

/// Two editors, one given the keyboard as the other is pressed.
#[cfg(test)]
mod tests {
    use std::time::Duration;

    use nsh_testing::Headless;

    use super::*;

    #[component]
    fn Cells() -> impl IntoElement {
        let wb = Workbench::new("local".into());
        let editors = wb.code_editors;
        let cell = |text: &str| {
            let cell = crate::editor::code_editor("python", text, |_| {});
            (
                follow(&wb, cell.element, cell.api, false).into_element(),
                cell.api,
            )
        };
        let (first, first_api) = cell("len('TP53')");
        let (second, second_api) = cell("len('EGFR')");
        let has_it = move |api: ComponentRef<Editor>| {
            editors.focused.with(|focused| match focused {
                Some(Focused {
                    editor: Target::Code { api: has, .. },
                    ..
                }) => *has == api,
                _ => false,
            })
        };
        let ended = signal(0);
        let settle = move || {
            spawn(async move {
                // Longer than the editors take to tell.
                timer(Duration::from_millis(200)).await;
                ended.update(|n| *n += 1);
            });
        };
        let give = move || editors.give(first_api.api::<EditorApi>().unwrap());
        view()
            .size_full()
            .child(view().h(px(80.0)).child(first))
            .child(view().h(px(80.0)).child(second))
            .child(
                text("Give")
                    .on_press(move || {
                        give();
                        settle();
                    })
                    .test_id("give"),
            )
            .child(
                text("Press and give")
                    .on_press(move || {
                        give();
                        // What is heard of the second, pressed before that.
                        let (id, window) = (next_id(), desktop::current_window());
                        let (api, read_only) = (second_api, false);
                        editors.focus(id, Target::Code { api, read_only }, window);
                        editors.forget(id);
                        settle();
                    })
                    .test_id("both"),
            )
            .child(text(move || {
                let has = match (has_it(first_api), has_it(second_api)) {
                    (true, _) => "first",
                    (_, true) => "second",
                    _ => "neither",
                };
                format!("{} ended, {has} has it", ended.get())
            }))
    }

    #[test]
    fn an_editor_pressed_as_another_is_given_the_keyboard_keeps_it() {
        let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Cells>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(400.0), px(300.0));
        let mut app = Headless::start(config).unwrap();
        let wait = Duration::from_secs(10);
        app.wait_for_within("id:give", wait).unwrap();
        app.press("id:give").unwrap();
        app.wait_for_within("text:1 ended, first has it", wait)
            .unwrap();
        app.press("id:both").unwrap();
        app.wait_for_within("text:2 ended, second has it", wait)
            .unwrap();
        // The one given it and no other: it has it.
        app.press("id:give").unwrap();
        app.wait_for_within("text:3 ended, first has it", wait)
            .unwrap();
    }
}
