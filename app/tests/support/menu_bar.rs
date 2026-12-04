//! The menu bar as the Mac shows it, for the Edit menu's tests
//! (`edit_menu.rs`, `edit_menu_chat.rs`): who answers Edit ▸ Cut, Copy,
//! Paste and Select All, and choosing one of Sandhill's own.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use nsh_core::{
    EventKind, EventPayload, MountItem, PayloadValue, ROOT_ID,
    desktop::{DesktopCommand, MenuItem},
};
use nsh_testing::Headless;

/// The menu bar the app put up last (its latest `SetMenu`).
pub type MenuBar = Arc<Mutex<Option<Arc<[MenuItem]>>>>;

/// Keeps the menu bar the app puts up, as the Mac shows it.
pub fn watch_menu_bar(app: &mut Headless) -> MenuBar {
    let bar = MenuBar::default();
    let seen = bar.clone();
    app.observe(move |_, batch| {
        for item in &batch.items {
            if let MountItem::Command {
                command: nsh_core::Command::Desktop(desktop),
                ..
            } = item
                && let DesktopCommand::SetMenu(items) = &**desktop
            {
                *seen.lock().unwrap() = items.clone();
            }
        }
    });
    bar
}

/// Who answers an Edit item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    /// macOS's item (a role): its action goes to the view that has the
    /// keyboard, and macOS greys it out when that view can't.
    MacOs,
    /// Sandhill's own, enabled or greyed out.
    Sandhill(bool),
}

/// Nothing selected in an editor: Cut and Copy are macOS's, Select All the
/// editor's.
pub const NONE_SELECTED: [Item; 3] = [Item::MacOs, Item::MacOs, Item::Sandhill(true)];
/// Text selected in an editor: Cut, Copy and Select All are the editor's.
pub const SELECTED: [Item; 3] = [
    Item::Sandhill(true),
    Item::Sandhill(true),
    Item::Sandhill(true),
];
/// No editor has the keyboard: all macOS's.
pub const ALL_MACOS: [Item; 3] = [Item::MacOs, Item::MacOs, Item::MacOs];

/// Edit ▸ `label` in the menu bar shown now, with its id (0 for macOS's).
pub fn edit_item(bar: &MenuBar, label: &str) -> (Item, u32) {
    let bar = bar.lock().unwrap();
    let edit = bar
        .as_deref()
        .expect("a menu bar")
        .iter()
        .find_map(|item| match item {
            MenuItem::Submenu { label, items, .. } if label == "Edit" => Some(items),
            _ => None,
        })
        .expect("an Edit menu");
    edit.iter()
        .find_map(|item| match item {
            MenuItem::Action(action)
                if action.label == label
                    || (action.label.is_empty()
                        && action.role.is_some_and(|role| role.label() == label)) =>
            {
                let who = match action.role {
                    Some(_) => Item::MacOs,
                    None => Item::Sandhill(action.enabled),
                };
                Some((who, action.id))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("the Edit menu has no {label}"))
}

/// Waits for Edit ▸ Cut, Copy and Select All to be `items`; Paste is
/// always macOS's.
pub fn wait_items(app: &mut Headless, bar: &MenuBar, what: &str, items: [Item; 3]) {
    let seen = bar.clone();
    let now = move || ["Cut", "Copy", "Select All", "Paste"].map(|label| edit_item(&seen, label).0);
    let want = [items[0], items[1], items[2], Item::MacOs];
    let check = now.clone();
    if app
        .wait_until(what, Duration::from_secs(30), move |_| check() == want)
        .is_err()
    {
        panic!(
            "{what}: Edit ▸ Cut, Copy, Select All and Paste are {:?}",
            now()
        );
    }
}

/// Chooses Edit ▸ `label` from the menu bar, as a click on it does: the
/// app hears the item's id.
pub fn choose(app: &mut Headless, bar: &MenuBar, label: &str) {
    let (who, id) = edit_item(bar, label);
    assert_eq!(who, Item::Sandhill(true), "Edit ▸ {label}");
    select(app, id);
}

/// `menu` ▸ `label` in the menu bar shown now: the id of Sandhill's item,
/// `None` when the bar has no such item.
pub fn menu_item(bar: &MenuBar, menu: &str, label: &str) -> Option<u32> {
    let bar = bar.lock().unwrap();
    bar.as_deref()?.iter().find_map(|item| match item {
        MenuItem::Submenu {
            label: name, items, ..
        } if name == menu => items.iter().find_map(|item| match item {
            MenuItem::Action(action) if action.label == label => Some(action.id),
            _ => None,
        }),
        _ => None,
    })
}

/// Chooses `menu` ▸ `label`, one of Sandhill's own items, from the menu
/// bar shown now.
pub fn choose_from(app: &mut Headless, bar: &MenuBar, menu: &str, label: &str) {
    let id = menu_item(bar, menu, label)
        .unwrap_or_else(|| panic!("the menu bar has no {menu} ▸ {label}"));
    select(app, id);
}

/// The app hears its menu item `id` chosen, as a click on it does.
fn select(app: &mut Headless, id: u32) {
    app.engine().control().dispatch_event(
        ROOT_ID,
        EventKind::Menu,
        EventPayload::Map(vec![("id", PayloadValue::Number(f64::from(id)))]),
    );
}

/// Chooses Edit ▸ `label` and waits for the clipboard to hold `copied`.
pub fn choose_and_copy(app: &mut Headless, bar: &MenuBar, label: &str, copied: &str) {
    app.set_clipboard(Some("before".into()));
    choose(app, bar, label);
    let want = copied.to_string();
    if app
        .wait_until(
            &format!("Edit ▸ {label} copied"),
            Duration::from_secs(30),
            move |s| s.clipboard() == Some(want.as_str()),
        )
        .is_err()
    {
        panic!(
            "Edit ▸ {label}: the clipboard holds {:?}, not {copied:?}",
            app.screen().clipboard()
        );
    }
}
