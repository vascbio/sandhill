//! Settings → General: this Mac's choices for every project (Juanjose,
//! 2026-11-15). Each choice is saved in Sandhill's local settings.
//!
//! Every save bumps the settings' version (`settings::changed`), so what
//! shows a choice follows it at once in every window: the interface and
//! code sizes and the code font (`look.rs`), and Glass (`glass.rs`).

use nsh_core::prelude::*;

use super::prefs::{self, Typography};
use super::widgets::{self, Kind, Size, wp};
use super::{Welcome, show_page};
use crate::icons::icon;
use crate::look;

/// The file types whose long lines can wrap, as the editor's Wrap button
/// keys them. CSV and TSV never wrap, so their columns keep their colours.
const WRAP_KINDS: [(&str, &str); 16] = [
    ("python", "Python"),
    ("r", "R"),
    ("markdown", "Markdown"),
    ("text", "Plain text"),
    ("bash", "Shell"),
    ("json", "JSON"),
    ("yaml", "YAML"),
    ("toml", "TOML"),
    ("fasta", "FASTA"),
    ("fastq", "FASTQ"),
    ("bio-table", "Genomics table"),
    ("tree", "Tree (Newick, Nexus)"),
    ("nextflow", "Nextflow"),
    ("wdl", "WDL"),
    ("bibtex", "BibTeX"),
    ("code", "Other code"),
];

/// How the Files pane sorts: the key saved and its label.
const SORTS: [(&str, &str); 3] = [
    ("name", "Name"),
    ("size", "Size"),
    ("modified", "Date modified"),
];

/// General's own state: the code font list.
#[derive(Clone)]
pub struct GeneralState {
    pub font_menu: Signal<bool>,
    /// The installed monospaced fonts, found when the list first opens.
    pub mono_fonts: Signal<Option<Vec<String>>>,
    pub font_trigger: ElementRef,
}

impl GeneralState {
    pub fn new() -> Self {
        GeneralState {
            font_menu: signal(false),
            mono_fonts: signal(None),
            font_trigger: element_ref(),
        }
    }
}

impl Default for GeneralState {
    fn default() -> Self {
        Self::new()
    }
}

impl Welcome {
    fn choose_typography(&self, picked: Typography) {
        prefs::save_typography(&picked);
        self.bump();
    }

    /// Saves the file history limits and sends them to every connected
    /// device, Welcome's and the project windows'.
    fn set_history_limit(
        &self,
        field: fn(&mut sandhill_proto::FileHistoryLimits) -> &mut u32,
        value: u32,
    ) {
        let mut limits = prefs::file_history_limits();
        *field(&mut limits) = value;
        prefs::save_file_history_limits(limits);
        let mut daemons: Vec<_> = self
            .connected_daemons()
            .into_iter()
            .map(|(_, d)| d)
            .collect();
        daemons.extend(
            self.projects_open()
                .into_iter()
                .filter_map(|(wb, ..)| wb.daemon()),
        );
        for daemon in daemons {
            let send = daemon.call_in_order::<serde_json::Value>(limits.into());
            spawn(async move {
                if let Err(err) = send.await {
                    tracing::warn!(%err, "could not send file history limits");
                }
            });
        }
        self.bump();
    }

    /// The check aid's way to open the code font list.
    pub fn list_mono_fonts_now(&self) {
        if self.general.mono_fonts.get_untracked().is_none() {
            self.list_mono_fonts();
        }
    }

    fn list_mono_fonts(&self) {
        let fonts = self.general.mono_fonts;
        // The font menu is drawn again as it opens.
        self.task(async move {
            let found = run_on_main_thread(monospaced_families)
                .await
                .unwrap_or_default();
            fonts.set(Some(found));
        });
    }
}

/// The installed monospaced font families, as Core Text lists them.
fn monospaced_families() -> Vec<String> {
    use nsh_platform_macos::objc2::MainThreadMarker;
    use objc2_app_kit::{NSFont, NSFontManager, NSFontTraitMask};
    let Some(mtm) = MainThreadMarker::new() else {
        return Vec::new();
    };
    let manager = NSFontManager::sharedFontManager(mtm);
    let Some(names) = manager.availableFontNamesWithTraits(NSFontTraitMask::FixedPitchFontMask)
    else {
        return Vec::new();
    };
    let mut families: Vec<String> = names
        .iter()
        .filter_map(|name| NSFont::fontWithName_size(&name, 12.0))
        .filter_map(|font| font.familyName())
        .map(|f| f.to_string())
        .filter(|name| !name.starts_with('.'))
        .collect();
    families.sort_by_key(|name| name.to_lowercase());
    families.dedup();
    families
}

pub fn page(w: &Welcome) -> AnyElement {
    let _ = w.tick.get();
    let now = prefs::general();
    let theme_w = w.clone();
    let themes = widgets::choice_tabs(
        &["System", "Light", "Dark"],
        Some(match now.appearance.as_deref() {
            Some("light") => 1,
            Some("dark") => 2,
            _ => 0,
        }),
        move |i| theme_w.choose_appearance([None, Some("light"), Some("dark")][i]),
    );
    let sort_w = w.clone();
    let sorts = widgets::choice_tabs(
        &SORTS.map(|(_, label)| label),
        SORTS.iter().position(|(key, _)| *key == now.tree_sort),
        move |i| {
            prefs::save_tree_sort(SORTS[i].0);
            sort_w.bump();
        },
    );
    let mut kinds = view()
        .flex_row()
        .flex_wrap()
        .w_full()
        .gap_y(px(look::GAP_8))
        .pt(px(look::GAP_8));
    for (kind, label) in WRAP_KINDS {
        let wrap_w = w.clone();
        kinds = kinds.child(view().w(percentage(0.25)).child(widgets::checkbox(
            prefs::editor_soft_wrap(kind),
            label,
            move |on| {
                prefs::save_editor_soft_wrap(kind, on);
                wrap_w.bump();
            },
        )));
    }
    let flag = |key: &'static str| {
        let w = w.clone();
        move |on: bool| {
            prefs::save_flag(key, on);
            w.bump();
        }
    };
    let glass_w = w.clone();
    // Juanjose, 2026-12-04: ⇧⌘M types magrittr's pipe when chosen, as
    // RStudio's "Use native pipe operator" off.
    let pipe_w = w.clone();
    let pipes = widgets::choice_tabs(
        &prefs::R_PIPES,
        prefs::R_PIPES.iter().position(|p| *p == prefs::r_pipe()),
        move |i| {
            prefs::save_r_pipe(prefs::R_PIPES[i]);
            pipe_w.bump();
        },
    );
    view()
        .w_full()
        .gap(px(look::GAP_12))
        .child(widgets::page_head(
            "General",
            "Choices for every project on this Mac. The buttons beside the editor, notebooks and panes change the same choices.",
        ))
        .child(widgets::settings_group("Appearance", {
            let mut rows = vec![
                widgets::settings_row(
                    "Theme",
                    Some("System follows the Mac's light or dark appearance."),
                )
                .child(themes.test_id("general-theme"))
                .into_element(),
                widgets::switch_row(
                    "Glass",
                    "The window shows a blur of what is behind it. Off, it is solid.",
                    prefs::glass_saved(),
                    move |on| {
                        prefs::save_glass(on);
                        glass_w.bump();
                    },
                ),
            ];
            if look::liquid::here() {
                rows.extend(liquid_rows(w));
            } else {
                rows.push(see_through_row());
            }
            rows
        }))
        .child(fonts_group(w))
        .child(file_history_group(w))
        .child(widgets::settings_group(
            "Notebooks and Quarto",
            vec![
                widgets::switch_row(
                    "Show their runs in the Console",
                    "Code run in notebooks and Quarto documents appears in the Console too.",
                    now.notebook_console,
                    flag("notebookConsole"),
                ),
                widgets::switch_row(
                    "Suggest the next cell after each run",
                    "With Claude Code or Codex, as the notebook's Suggest button does.",
                    now.ghost_cells,
                    flag("ghostCells"),
                ),
                widgets::switch_row(
                    "Follow the AI's edits",
                    "Notebooks scroll to, and light up, the cells an agent adds or changes.",
                    now.follow_agent,
                    flag("followAgent"),
                ),
            ],
        ))
        // Beside the other AI choices (Juanjose, 2026-11-26;
        // `docs/design/plot-style-plan.md`): on by default, for new
        // conversations.
        .child(widgets::settings_group(
            "AI agents",
            vec![
                widgets::switch_row(
                    "Use PubOmixR for AI-made R plots",
                    "Agents write your PubOmixR theme and colours into the R plots they make. Applies to new conversations.",
                    now.use_pubomixr_for_ai_plots,
                    flag(prefs::USE_PUBOMIXR_FOR_AI_PLOTS),
                ),
                // Juanjose, 2027-01-01: on by default. In the card's own words.
                widgets::switch_row(
                    "Suggest adding to the project notes",
                    "A card with Add to Notes after a piece of work. Turned off, the cards go at once and new conversations suggest none. Your notes stay, and agents still read them.",
                    now.suggest_notes,
                    flag(prefs::SUGGEST_NOTES),
                ),
                // Juanjose, 2026-12-13, Q1305–Q1307: on by default. A
                // Guide's step too (Juanjose, 2026-12-23, Q1803 A).
                widgets::switch_row(
                    "Notify when an agent or a Guide's step finishes",
                    "A macOS notification when an agent asks you something, or when its turn or a step of a minute or more ends, while it isn't on screen.",
                    now.agent_notifications,
                    flag(prefs::AGENT_NOTIFICATIONS),
                ),
            ],
        ))
        .child(widgets::settings_group(
            "Editor",
            vec![
                view()
                    .w_full()
                    .px(px(look::PANE_PAD_X))
                    .py(px(look::PANE_PAD_Y))
                    .child(text("Wrap long lines"))
                    .child(widgets::small(
                        "For each kind of file. The Wrap button in the editor changes the same choice.",
                        wp().muted,
                    ))
                    .child(kinds)
                    .into_element(),
                widgets::settings_row(
                    "Pipe typed by ⇧⌘M",
                    Some("In R scripts, notebooks and the Console. %>% needs magrittr or dplyr loaded."),
                )
                .child(pipes.test_id("general-r-pipe"))
                .into_element(),
            ],
        ))
        .child(widgets::settings_group(
            "Files",
            vec![widgets::settings_row("Sort files by", Some("Folders always come first."))
                .child(sorts)
                .into_element()],
        ))
        .child(widgets::settings_group(
            "Plots and tables",
            vec![
                widgets::switch_row(
                    "Show the settings column in plot windows",
                    "Format, size and where plots are saved. Each plot window can still hide it.",
                    now.plot_settings,
                    flag("plotSettingsShown"),
                ),
                widgets::switch_row(
                    "Show the column panel when a table opens",
                    "In the Data Explorer: each column's missing values and statistics.",
                    now.column_panel,
                    flag("deColumnStats"),
                ),
            ],
        ))
        .into_element()
}

/// How see-through the glass is, under Glass (Juanjose, 2026-12-01: "Yes,
/// I'd like to have it"): Finder's sidebar at the mark, today's glass;
/// solid at the left end, as Glass off; more see-through than Finder at
/// the right. Each step applies at once in every window (`look::wall`,
/// `look::glass_surface`, `look::side_pane`), and the level is saved where
/// the move ends: a save draws this page again, which would end a drag.
/// Faded and still while Glass is off.
fn see_through_row() -> AnyElement {
    widgets::settings_row(
        "See-through",
        Some("How much of what is behind the window shows through the glass. The mark is Finder's sidebar, the default."),
    )
    .child(
        clear_slider(
            prefs::see_through(),
            prefs::glass_saved(),
            "See-through",
            |level, ended| {
                if ended {
                    prefs::save_see_through(level);
                    look::see_through_moving(None);
                } else {
                    look::see_through_moving(Some(level));
                }
            },
        )
        .test_id("general-see-through"),
    )
    .into_element()
}

/// Glass's rows on a Mac with Liquid Glass (Juanjose, 2026-12-31, Q1729): the
/// left column, and the middle and right ones together, each on glass or
/// solid and with a slider of its own; one slider for what floats; and all
/// of it as Sandhill comes.
/// They follow at once and are saved as [`see_through_row`]'s. Faded and
/// still while Glass is off.
fn liquid_rows(w: &Welcome) -> Vec<AnyElement> {
    use prefs::Sheet;
    let glass = prefs::glass_saved();
    let mut rows: Vec<AnyElement> = [
        (
            Sheet::Left,
            "Left column",
            "Files, Variables, Git and Packages, and Welcome's sidebar.",
            "general-glass-left",
        ),
        (
            Sheet::Middle,
            "Middle and right columns",
            "The editor, tables, the Console and the Terminal; the AI, the Viewer and Help; Welcome's pages.",
            "general-glass-middle",
        ),
    ]
    .into_iter()
    .map(|(sheet, label, detail, id)| {
        let now = prefs::sheet_glass(sheet);
        let switch_w = w.clone();
        widgets::settings_row(label, Some(detail))
            .child(
                clear_slider(
                    now.level,
                    glass && now.on,
                    &format!("{label}: see-through"),
                    move |level, ended| {
                        if ended {
                            prefs::save_sheet_level(sheet, level);
                            look::liquid::sheet_moving(sheet, None);
                        } else {
                            look::liquid::sheet_moving(sheet, Some(level));
                        }
                    },
                )
                .test_id(id),
            )
            .child(
                widgets::switch(now.on, glass, label, move |on| {
                    prefs::save_sheet_on(sheet, on);
                    switch_w.bump();
                })
                .test_id(&format!("{id}-on")),
            )
            .into_element()
    })
    .collect();
    rows.push(
        widgets::settings_row(
            "Menus, buttons and cards",
            Some("Popups, dialogs, tabs and the AI's cards. At Solid they are as without glass."),
        )
        .child(
            clear_slider(
                prefs::glass_floats(),
                glass,
                "Menus, buttons and cards: see-through",
                |level, ended| {
                    if ended {
                        prefs::save_glass_floats(level);
                        look::liquid::parts::moving(None);
                    } else {
                        look::liquid::parts::moving(Some(level));
                    }
                },
            )
            .test_id("general-glass-floats"),
        )
        .into_element(),
    );
    let usual = prefs::glass_floats() == prefs::SEE_THROUGH_DEFAULT
        && Sheet::ALL
            .iter()
            .all(|s| prefs::sheet_glass(*s) == prefs::SheetGlass::default());
    let restore_w = w.clone();
    rows.push(
        widgets::settings_row(
            "Sandhill's own glass",
            Some("Every column on glass, and every slider at the mark."),
        )
        .child(
            widgets::enabled(
                widgets::button("Restore Defaults", None, Kind::Plain, Size::Row),
                glass && !usual,
            )
            .test_id("general-glass-restore")
            .on_press(move || {
                prefs::restore_glass();
                restore_w.bump();
            }),
        )
        .into_element(),
    );
    rows
}

/// A slider from Solid to Clear with a mark at Sandhill's own; `change` gets
/// each level it moves through, and with `true` the one it ends at.
fn clear_slider(level: u8, usable: bool, label: &str, change: impl Fn(u8, bool) + 'static) -> View {
    widgets::slider(
        f32::from(level),
        0.0..=f32::from(prefs::SEE_THROUGH_MOST),
        5.0,
        Some(f32::from(prefs::SEE_THROUGH_DEFAULT)),
        ("Solid", "Clear"),
        usable,
        label,
        move |level, ended| change(level.round() as u8, ended),
    )
}

fn file_history_group(w: &Welcome) -> View {
    use sandhill_proto::FileHistoryLimits as Limits;
    type Field = fn(&mut Limits) -> &mut u32;
    let now = prefs::file_history_limits();
    let controls: [(&str, Option<&str>, u32, Field); 4] = [
        (
            "Keep versions for (days)",
            Some("Versions are stored on the computer that holds the file."),
            now.days,
            |l| &mut l.days,
        ),
        ("Versions per file", None, now.per_file, |l| &mut l.per_file),
        ("Largest file (MB)", None, now.file_mb, |l| &mut l.file_mb),
        ("Space on each computer (MB)", None, now.total_mb, |l| {
            &mut l.total_mb
        }),
    ];
    widgets::settings_group(
        "File history",
        controls
            .into_iter()
            .map(|(label, detail, value, field)| {
                let w = w.clone();
                widgets::settings_row(label, detail)
                    .child(widgets::stepper(
                        value as f32,
                        1.0..=1_000_000.0,
                        move |v| w.set_history_limit(field, v as u32),
                    ))
                    .into_element()
            })
            .collect(),
    )
}

/// The code font and the two text sizes (Juanjose, 2026-11-18). The interface
/// always uses the system font.
fn fonts_group(w: &Welcome) -> View {
    let now = prefs::typography();
    let default = now.code_font.is_none()
        && now.code_size == prefs::DEFAULT_SIZE
        && now.ui_size == prefs::DEFAULT_SIZE;
    let (code_w, ui_w, reset_w) = (w.clone(), w.clone(), w.clone());
    let (italic_w, ligatures_w) = (w.clone(), w.clone());
    let (code_now, ui_now, reset_now) = (now.clone(), now.clone(), now.clone());
    let (italic_now, ligatures_now) = (now.clone(), now.clone());
    widgets::settings_group(
        "Fonts",
        vec![
            widgets::settings_row(
                "Code font",
                Some("Any monospaced font on this Mac. The interface always uses the system font."),
            )
            .child(font_select(w, &now))
            .into_element(),
            widgets::settings_row(
                "Code size",
                Some("Scripts, notebook code cells, the Console and the terminal."),
            )
            .child(widgets::stepper(now.code_size, prefs::CODE_SIZES, move |size| {
                code_w.choose_typography(Typography {
                    code_size: size,
                    ..code_now.clone()
                })
            }))
            .into_element(),
            widgets::settings_row(
                "Interface size",
                Some("Text in menus, panes, tabs, buttons and rendered documents. Rows and buttons grow to fit."),
            )
            .child(widgets::stepper(now.ui_size, prefs::UI_SIZES, move |size| {
                ui_w.choose_typography(Typography {
                    ui_size: size,
                    ..ui_now.clone()
                })
            }))
            .into_element(),
            // Juanjose, 2026-11-29: "add a switch in setting to
            // enable/disable italic font in syntax highligting, as well as
            // a ligature switch." Both off by default (Juanjose,
            // 2026-11-29: "set both to false for default").
            widgets::switch_row(
                "Italic in syntax highlighting",
                "Syntax colours draw argument names, library() and import in italic. Off, code is never italic.",
                now.italic,
                move |on| {
                    italic_w.choose_typography(Typography {
                        italic: on,
                        ..italic_now.clone()
                    })
                },
            ),
            widgets::switch_row(
                "Ligatures",
                "Fonts that have them draw ->, != and |> as one sign; SF Mono has none. Off, each character shows on its own.",
                now.ligatures,
                move |on| {
                    ligatures_w.choose_typography(Typography {
                        ligatures: on,
                        ..ligatures_now.clone()
                    })
                },
            ),
            widgets::settings_row(
                "Defaults",
                Some("SF Mono for code, and 14 for both sizes."),
            )
            .child(
                widgets::enabled(widgets::button("Restore", None, Kind::Plain, Size::Row), !default)
                    .on_press(move || {
                        // The font and the sizes; the switches stay.
                        reset_w.choose_typography(Typography {
                            code_font: None,
                            code_size: prefs::DEFAULT_SIZE,
                            ui_size: prefs::DEFAULT_SIZE,
                            ..reset_now.clone()
                        })
                    }),
            )
            .into_element(),
        ],
    )
}

/// The code font picker: the system's first, then every installed
/// monospaced font, found the first time the list opens.
fn font_select(w: &Welcome, now: &Typography) -> View {
    let p = wp();
    let system = "System (SF Mono)".to_string();
    let shown = now.code_font.clone().unwrap_or_else(|| system.clone());
    let open = w.general.font_menu;
    let toggle = w.clone();
    let trigger = view()
        .flex_row()
        .items_center()
        .min_w(px(0.0))
        .max_w(px(240.0))
        .h(move || px(look::control_row()))
        .gap(px(look::GAP_4))
        .px(px(look::GAP_8))
        .rounded_full()
        .bg(p.cap_bg)
        .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
        .element_ref(&w.general.font_trigger)
        .test_id("general-code-font")
        .child(widgets::line(shown).text_size(move || px(look::label())))
        .child(icon("chevron.down", look::icon_small, p.muted))
        .on_press(move || {
            let opening = !toggle.general.font_menu.get_untracked();
            toggle.general.font_menu.set(opening);
            if opening && toggle.general.mono_fonts.get_untracked().is_none() {
                toggle.list_mono_fonts();
            }
        });
    let list_w = w.clone();
    let current = now.clone();
    view().relative().flex_shrink_0().child(trigger).child(when(
        move || open.get(),
        move || {
            let w = list_w.clone();
            let current = current.clone();
            let fonts = w.general.mono_fonts;
            let close = w.clone();
            overlay()
                .anchor(&w.general.font_trigger)
                .placement(Placement::Bottom)
                .align(Align::End)
                .offset(px(look::GAP_2))
                .on_press_outside(move |_: &Point<Points>| close.general.font_menu.set(false))
                .child(dynamic(move || {
                    let finding = fonts.with(Option::is_none);
                    let options: Vec<(Option<String>, String)> =
                        std::iter::once((None, "System (SF Mono)".to_string()))
                            .chain(
                                fonts
                                    .get()
                                    .unwrap_or_default()
                                    .into_iter()
                                    .map(|f| (Some(f.clone()), f)),
                            )
                            .collect();
                    let mut list = look::menu().min_w(px(220.0)).max_w(px(320.0));
                    let mut items = view();
                    for (font, label) in options {
                        let on = font == current.code_font;
                        let pick = (w.clone(), current.clone());
                        items = items.child(
                            view()
                                .flex_row()
                                .items_center()
                                .min_h(move || px(look::menu_row_h()))
                                .px(px(look::GAP_6))
                                .gap(px(look::GAP_6))
                                .rounded(px(look::CONTROL_RADIUS))
                                .hover(move |s| s.bg(p.ink(look::MENU_TINT)))
                                .style_when(move || on, move |s| s.bg(p.ink(look::MENU_TINT)))
                                .child(
                                    view()
                                        .w(move || px(look::icon()))
                                        .child(on.then(|| icon("check", look::icon, p.text))),
                                )
                                .child(widgets::line(label))
                                .on_press(move || {
                                    pick.0.general.font_menu.set(false);
                                    pick.0.choose_typography(Typography {
                                        code_font: font.clone(),
                                        ..pick.1.clone()
                                    });
                                }),
                        );
                    }
                    list = list.child(scroll().max_h(px(348.0)).child(items));
                    if finding {
                        list = list.child(
                            view()
                                .h(move || px(look::row()))
                                .px(px(look::GAP_8))
                                .justify_center()
                                .child(text("Finding fonts…").text_color(p.muted)),
                        );
                    }
                    list
                }))
        },
    ))
}

#[allow(dead_code, reason = "⌘, opens General from the menus")]
pub fn open() {
    show_page(super::Page::General);
}
