use nsh_core::{
    element::desktop::{MenuItem, popup_menu},
    file_dialog::{FileFilter, OpenDialog},
    prelude::*,
};

use super::import_code::{
    generated_import_code, importable, imports_for, valid_variable, variable_name,
};
use crate::{
    look,
    panes::side::{action, field, note, tool_row},
    workbench::Workbench,
};

#[derive(Clone, PartialEq)]
pub(super) struct Draft {
    session: String,
    language: String,
    method: usize,
    path: String,
    name: String,
}

pub(super) fn menu(wb: &Workbench) {
    let Some((session, language)) = wb.bottom.console.kernel() else {
        return;
    };
    let mut items = Vec::new();
    for (i, kind) in imports_for(&language).iter().enumerate() {
        if kind.group {
            items.push(MenuItem::separator());
        }
        let (wb, session, language) = (wb.clone(), session.clone(), language.clone());
        items.push(
            MenuItem::new(format!("{} · {}", kind.label, kind.function)).on_select(move || {
                let draft = Draft {
                    session: session.clone(),
                    language: language.clone(),
                    method: i,
                    path: String::new(),
                    name: String::new(),
                };
                wb.side.variables.import.set(Some(draft));
            }),
        );
    }
    drop(popup_menu(items));
}

pub(super) fn card(wb: &Workbench) -> impl IntoElement {
    let wb = wb.clone();
    let draft = wb.side.variables.import;
    when(
        move || draft.with(Option::is_some),
        move || {
            let p = look::palette();
            let pick = wb.clone();
            let run = wb.clone();
            let copy = wb.clone();
            let from_mac = wb.host == sandhill_link::LOCAL;
            let preview = draft;
            view()
                .absolute()
                .z_index(2)
                .top(px(look::strip()))
                .left(px(look::GAP_4))
                .right(px(look::GAP_4))
                .bg(p.panel)
                .border_1()
                .border_color(p.line)
                .rounded(px(look::CONTROL_RADIUS))
                .shadow_md()
                .gap(px(look::GAP_4))
                .p(px(look::PANE_PAD_Y))
                .test_id("variable-import-card")
                .child(dynamic(move || {
                    draft.with(|d| {
                        let d = d.as_ref()?;
                        Some(
                            note(imports_for(&d.language).get(d.method)?.label, p.text)
                                .font_weight(FontWeight::MEDIUM),
                        )
                    })
                }))
                .child(
                    view()
                        .flex_row()
                        .gap(px(look::GAP_4))
                        .child(
                            field()
                                .flex_1()
                                .min_w(px(0.0))
                                .placeholder("File or folder path")
                                .value(move || {
                                    draft.with(|d| {
                                        d.as_ref().map_or(String::new(), |d| d.path.clone())
                                    })
                                })
                                .on_change(move |value: &str| {
                                    draft.update(|d| {
                                        if let Some(d) = d {
                                            d.path = value.into();
                                            if d.name.is_empty() {
                                                d.name = variable_name(value);
                                            }
                                        }
                                    })
                                }),
                        )
                        .child(from_mac.then(|| action("Choose…").on_press(move || choose(&pick)))),
                )
                .child(when(
                    move || {
                        draft.with(|d| {
                            d.as_ref()
                                .is_some_and(|d| imports_for(&d.language)[d.method].named(&d.path))
                        })
                    },
                    move || {
                        field()
                            .placeholder("Variable name")
                            .value(move || {
                                draft.with(|d| d.as_ref().map_or(String::new(), |d| d.name.clone()))
                            })
                            .on_change(move |s: &str| {
                                draft.update(|d| {
                                    if let Some(d) = d {
                                        d.name = s.into();
                                    }
                                })
                            })
                    },
                ))
                .child(dynamic(move || {
                    let d = preview.get()?;
                    if d.path.is_empty() {
                        return None;
                    }
                    Some(
                        scroll().max_h(px(look::row() * 4.0)).child(
                            note(code(&d), p.muted)
                                .font_family(look::MONO_FONT)
                                .select_text(),
                        ),
                    )
                }))
                .child(
                    tool_row()
                        .child(action("Cancel").on_press(move || draft.set(None)))
                        .child(action("Copy Code").on_press(move || {
                            if let Some(found) = checked(&copy) {
                                set_clipboard(found);
                            }
                        }))
                        .child(
                            action("Import")
                                .test_id("variable-import-confirm")
                                .on_press(move || {
                                    let Some(found) = checked(&run) else { return };
                                    let Some(d) = draft.get_untracked() else {
                                        return;
                                    };
                                    if run.bottom.console.import(&run, &d.session, found) {
                                        draft.set(None);
                                    }
                                }),
                        ),
                )
        },
    )
}

fn choose(wb: &Workbench) {
    let draft = wb.side.variables.import;
    let Some(d) = draft.get_untracked() else {
        return;
    };
    let Some(method) = imports_for(&d.language).get(d.method) else {
        return;
    };
    let dialog = if method.folder {
        OpenDialog::files_and_folders()
    } else {
        OpenDialog::files()
    };
    let dialog = dialog
        .directory(wb.project_path().unwrap_or_default())
        .filter(FileFilter::new(method.label, method.exts.iter().copied()));
    let answer = pick_paths(dialog);
    wb.task(async move {
        if let Ok(Some(paths)) = answer.await
            && let Some(file) = paths.first()
            && draft
                .get_untracked()
                .as_ref()
                .is_some_and(|current| current.session == d.session && current.method == d.method)
        {
            let path = file.to_string_lossy().into_owned();
            draft.update(|draft| {
                if let Some(d) = draft {
                    d.name = variable_name(&path);
                    d.path = path;
                }
            });
        }
    });
}

fn code(draft: &Draft) -> String {
    let method = &imports_for(&draft.language)[draft.method];
    generated_import_code(
        &draft.language,
        method,
        draft.path.trim(),
        None,
        draft.name.trim(),
    )
}

fn checked(wb: &Workbench) -> Option<String> {
    let draft = wb.side.variables.import.get_untracked()?;
    let method = &imports_for(&draft.language)[draft.method];
    let path = draft.path.trim();
    if path.is_empty() || !method.folder && !importable(method, path) {
        wb.notice.set(Some(format!(
            "Choose a file supported by {}.",
            method.label
        )));
        return None;
    }
    if method.named(path) && !valid_variable(draft.name.trim(), &draft.language) {
        wb.notice.set(Some("Enter a valid variable name.".into()));
        return None;
    }
    Some(code(&draft))
}
