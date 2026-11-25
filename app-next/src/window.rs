//! A project window: the title bar, and the three columns under it (the
//! side panes and the file tree on the left, the editor and the Console in
//! the middle, the AI pane on the right). A straight port of
//! `app/src/view.rs`, `view/top_bar.rs`, `view/layout.rs` and
//! `shell/pane_sizes.rs`; panes phase 1 does not build yet show their tabs
//! over an empty pane.

use nsh_core::desktop::{TitleBarOptions, TitleBarStyle, WindowAttributes};
use nsh_core::element::desktop;
use nsh_core::prelude::*;

use crate::icons::{icon, picture};
use crate::look::{self, palette};
use crate::workbench::{Link, Workbench};

/// What the window was opened with: a folder to open as its project.
#[derive(Clone, Default)]
pub struct Start {
    pub folder: Option<String>,
}

/// The project window's root.
pub fn project_window(start: Start) -> impl IntoElement {
    let wb = Workbench::new(sandhill_link::LOCAL.to_string());
    provide_context(wb.clone());

    // The title bar is Sandhill's own: AppKit's is hidden, the traffic
    // lights placed as today's (12 from the left, 10 from the top).
    let mut bar = TitleBarOptions::default();
    bar.style = TitleBarStyle::Hidden;
    bar.height = Some(px(look::TITLE_BAR));
    bar.controls_offset = Some(point(px(12.0), px(10.0)));
    let mut attributes = WindowAttributes::default();
    attributes.title_bar = Some(bar);
    attributes.min_size = Some(Some(size(px(720.0), px(480.0))));
    let this_window = desktop::current_window();
    this_window.set(attributes);
    *wb.window.borrow_mut() = Some(this_window);

    wb.connect(start.folder);
    crate::menus::bind_window_keys(&wb);
    crate::checks::start(&wb);

    let p = palette();
    // Glass: the Mac's blur of what is behind the window, as today's
    // (`UnderWindowBackground`, behind the window, always active), with the
    // `wall` colour over it; glass off leaves the window solid.
    let glass = crate::settings::glass().then(|| {
        let mut b = MacOsBackdrop::default();
        b.material = MacOsBackdropMaterial::UnderWindowBackground;
        b.blending = MacOsBackdropBlending::BehindWindow;
        b.state = MacOsBackdropState::Active;
        b
    });
    view()
        .size_full()
        .macos_backdrop(glass)
        .bg(p.wall)
        .text_color(p.text)
        .font_family(look::UI_FONT)
        .text_size(px(look::chrome()))
        .child(title_bar(&wb))
        .child(columns(&wb))
        .child(trust_card(&wb))
        .child(notice(&wb))
}

// ---- Title bar ---------------------------------------------------------

fn title_bar(wb: &Workbench) -> View {
    let p = palette();
    view()
        .flex_row()
        .items_center()
        .h(px(look::TITLE_BAR))
        .pt(px(4.0))
        .pl(px(look::TITLE_BAR_LEFT))
        .pr(px(6.0))
        .gap(px(6.0))
        .window_drag(true)
        .child(device_capsule(wb))
        .child(project_capsule(wb))
        .child(view().flex_1())
        .child(
            view()
                .flex_row()
                .items_center()
                .px(px(2.0))
                .child(bar_icon("theme.light", false))
                .child(bar_icon("welcome", false))
                .child(bar_icon("sidebar.left", true))
                .child(bar_icon("sidebar.middle", true))
                .child(bar_icon("chat", true))
                .child(look::capsule_divider().bg(p.ink(16.0)))
                .child(bar_icon("search", false))
                .child(bar_icon("menu", false)),
        )
}

/// A round title-bar button: 28×20, a 16 px icon, muted (the text colour
/// when its column is on).
fn bar_icon(name: &str, on: bool) -> View {
    let p = palette();
    view()
        .w(px(28.0))
        .h(px(20.0))
        .rounded_full()
        .items_center()
        .justify_center()
        .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
        .child(icon(
            name,
            look::ICON_LARGE,
            if on { p.text } else { p.muted },
        ))
}

/// This Mac's name, its system and the connection's state.
fn device_capsule(wb: &Workbench) -> View {
    let p = palette();
    let link = wb.link;
    let name = host_name();
    look::capsule(look::control_card())
        .max_w(px(180.0))
        .px(px(look::GAP_8))
        .gap(px(look::GAP_4))
        .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
        .child(icon("device.mac", look::ICON_SMALL, p.text))
        .child(text(name).text_size(px(look::small())).number_of_lines(1))
        .child(
            view()
                .size(px(7.0))
                .rounded_full()
                .bg(move || match link.get() {
                    Link::Ready => p.ok,
                    Link::Connecting => p.busy,
                    Link::Failed(_) => p.err,
                }),
        )
}

/// The Mac's name, as the title bar shows it.
fn host_name() -> String {
    std::process::Command::new("scutil")
        .args(["--get", "ComputerName"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "This Mac".into())
}

/// The open project: its icon and name, then its documents' tabs.
fn project_capsule(wb: &Workbench) -> AnyElement {
    let wb = wb.clone();
    when(
        move || wb.project.with(Option::is_some),
        move || {
            let wb = wb.clone();
            let name = wb.project;
            let open = wb.open_file;
            look::capsule(look::control_card())
                .gap(px(look::GAP_2))
                .pl(px(look::EDGE))
                .pr(px(look::GAP))
                .child(picture("folders/project", look::ICON_LARGE))
                .child(
                    text(move || {
                        name.with(|p| p.as_ref().map(|p| p.name.clone()).unwrap_or_default())
                    })
                    .text_size(px(look::small()))
                    .font_weight(FontWeight::SEMIBOLD)
                    .pl(px(4.0))
                    .max_w(px(180.0))
                    .number_of_lines(1),
                )
                // The open document's tab, led by its icon; it follows the
                // document that is open.
                .child(dynamic(move || {
                    open.get().map(|file| {
                        let label = file.rsplit('/').next().unwrap_or(&file).to_string();
                        view()
                            .flex_row()
                            .items_center()
                            .child(look::capsule_divider())
                            .child(look::tab_with_icon(
                                &label,
                                true,
                                Some(
                                    picture(&crate::icons::file_icon(&file), look::ICON_LARGE)
                                        .into_element(),
                                ),
                            ))
                    })
                }))
        },
    )
    .into_element()
}

// ---- Columns -----------------------------------------------------------

fn columns(wb: &Workbench) -> View {
    let widths = computed(|| {
        let w = window().width.0;
        look::column_widths(w, 0.25, 0.25)
    });
    view()
        .flex_1()
        .flex_row()
        .pt(px(look::GAP))
        .px(px(look::EDGE))
        .pb(px(look::EDGE))
        .gap(px(look::GAP))
        .child(
            view()
                .w(move || px(widths.get().0))
                .h_full()
                .gap(px(look::GAP))
                .child(
                    look::side_pane()
                        .flex_1()
                        .child(strip(&["Variables", "Kernels", "Help", "Packages"], 0))
                        .child(empty_note("Variables come in phase 3.")),
                )
                .child(
                    look::side_pane()
                        .flex_1()
                        .child(crate::tree::files_pane(wb)),
                ),
        )
        .child(
            view()
                .w(move || px(widths.get().1))
                .h_full()
                .gap(px(look::GAP))
                .child(look::pane().flex_1().child(crate::cells::editor_pane(wb)))
                .child(
                    look::side_pane()
                        .h(move || px(console_height()))
                        .child(strip(&["Console", "Terminal", "Jobs"], 0))
                        .child(empty_note("The Console comes in phase 3.")),
                ),
        )
        .child(
            look::side_pane()
                .w(move || px(widths.get().2))
                .h_full()
                .child(strip(&["Claude"], 0))
                .child(empty_note("The AI pane comes in phase 4.")),
        )
}

/// The Console's share (0.35) of the height under the title bar.
fn console_height() -> f32 {
    let h = window().height.0;
    let room = h - look::TITLE_BAR - 2.0 * look::GAP - look::EDGE;
    (room * 0.35).clamp(80.0, (h - look::TITLE_BAR - 160.0).max(80.0))
}

/// A pane's strip: its tabs in a capsule, `strip()` high, a hairline under.
pub fn strip(tabs: &[&str], picked: usize) -> View {
    let p = palette();
    let mut track = look::capsule(look::tab_track()).gap(px(1.0));
    for (i, t) in tabs.iter().enumerate() {
        track = track.child(look::tab(t, i == picked));
    }
    view()
        .flex_row()
        .items_center()
        .h(px(look::strip()))
        .px(px(4.0))
        .gap(px(4.0))
        .flex_shrink_0()
        .border_b(px(0.5))
        .border_b_color(p.glass_edge)
        .bg(look::bar_bg(false))
        .child(track)
}

fn empty_note(note: &str) -> View {
    view().flex_1().items_center().justify_center().child(
        text(note.to_string())
            .text_size(px(look::small()))
            .text_color(palette().faint),
    )
}

// ---- Trust and notices -------------------------------------------------

/// The question asked the first time a folder is opened (today's wording,
/// `app/src/welcome/trust.rs`).
fn trust_card(wb: &Workbench) -> AnyElement {
    let p = palette();
    let wb = wb.clone();
    let asking = wb.asking_trust;
    when(
        move || asking.get(),
        move || {
            let wb = wb.clone();
            let trust = wb.clone();
            let name = wb
                .project
                .with_untracked(|p| p.as_ref().map(|p| p.name.clone()))
                .unwrap_or_default();
            view()
                .absolute()
                .inset_0()
                .items_center()
                .justify_center()
                .child(
                    look::pane()
                        .w(px(440.0))
                        .p(px(20.0))
                        .gap(px(12.0))
                        .child(text(format!("Trust {name}?")).text_size(px(look::title())).font_weight(FontWeight::SEMIBOLD))
                        .child(text("Trusting it lets R, Python, the Terminal, Git and AI agents run code its files set up. Restricted Mode only shows its files.").text_color(p.muted).text_size(px(look::small())))
                        .child(
                            view()
                                .flex_row()
                                .justify_end()
                                .gap(px(8.0))
                                .child(button("Open in Restricted Mode", false).on_press(move || asking.set(false)))
                                .child(button("Trust Folder", true).on_press(move || trust.trust())),
                        ),
                )
        },
    )
    .into_element()
}

/// A labelled button, as Kit's look has it: 26 high, round 6.
pub fn button(label: &str, primary: bool) -> View {
    let p = palette();
    let b = view()
        .flex_row()
        .items_center()
        .h(px(look::control_card()))
        .px(px(12.0))
        .rounded(px(look::CONTROL_RADIUS))
        .cursor_pointer();
    if primary {
        b.bg(p.accent).child(
            text(label.to_string())
                .text_size(px(look::small()))
                .text_color(look::primary_text()),
        )
    } else {
        b.border_1()
            .border_color(p.line)
            .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
            .child(text(label.to_string()).text_size(px(look::small())))
    }
}

fn notice(wb: &Workbench) -> AnyElement {
    let p = palette();
    let note = wb.notice;
    when(
        move || note.with(Option::is_some),
        move || {
            view()
                .absolute()
                .bottom(px(16.0))
                .left(px(0.0))
                .right(px(0.0))
                .items_center()
                .child(
                    look::pane()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .px(px(12.0))
                        .py(px(8.0))
                        .child(
                            text(move || note.get().unwrap_or_default())
                                .text_size(px(look::small())),
                        )
                        .child(view().on_press(move || note.set(None)).child(icon(
                            "close",
                            look::ICON_SMALL,
                            p.muted,
                        ))),
                )
        },
    )
    .into_element()
}
