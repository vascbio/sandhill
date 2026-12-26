use std::{cell::RefCell, rc::Rc};

use ghostty_vt::{focus, key::Action, paste, terminal::ScrollViewport};
use nsh_base::{
    Terminal, TerminalApi, TerminalCursor, TerminalEmulator, TerminalEmulatorEvent,
    TerminalEmulatorFactory, TerminalEvent, TerminalLine, TerminalModes, TerminalSize, terminal,
};
use nsh_core::{JsonValue, KeyEvent, MouseButton, prelude::*};

use crate::{
    GhosttyEmulator,
    grid_input::{self, Pointer},
    native as grid,
};

/// The transport lives outside the view. Connect these events to the
/// local or remote program, and feed its output to `GhosttyTerminalApi`.
#[derive(Clone, Debug, PartialEq, Event)]
pub enum GhosttyTerminalEvent {
    #[args(bytes)]
    Data(Vec<u8>),
    #[args(cols, rows)]
    Resize(u32, u32),
    #[args(title)]
    TitleChange(SharedString),
    Bell,
    #[args(link)]
    OpenLink(crate::Link),
}

#[derive(Clone, Copy, PartialEq, Props)]
pub struct GhosttyTerminalProps {
    #[prop(default = 1000)]
    pub scrollback: Prop<u32>,
    pub font_family: Prop<Option<SharedString>>,
    #[prop(default = Points(13.0))]
    pub font_size: Prop<Points>,
    #[prop(default = Points(18.0))]
    pub line_height: Prop<Points>,
    /// Use Sandhill's single AppKit grid instead of nsh's built-in rows.
    /// Register it with `register_native_terminal` when setting up the app.
    #[prop(default)]
    pub native_renderer: Prop<bool>,
    #[prop(default)]
    pub transparent: Prop<bool>,
    /// Job logs use the same grid but do not accept keyboard or mouse reports.
    #[prop(default)]
    pub read_only: Prop<bool>,
    /// Whether the font's ligatures are drawn (Sandhill's General
    /// Ligatures switch): the AppKit grid's; nsh's rows take it from the
    /// window's root.
    #[prop(default = true)]
    pub ligatures: Prop<bool>,
}

type SharedEmulator = Rc<RefCell<GhosttyEmulator>>;

/// A terminal's screen and history can outlive its mounted view.
#[derive(Clone)]
pub struct TerminalBuffer(SharedEmulator);

impl PartialEq for TerminalBuffer {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl TerminalBuffer {
    pub fn new(scrollback: u32) -> crate::VtResult<Self> {
        Self::with_size(scrollback, (18, 36))
    }

    /// A buffer of `cols` × `rows` cells: the size its program was started
    /// with, so its screen reads right before any view is shown.
    pub fn with_cells(scrollback: u32, cols: u16, rows: u16) -> crate::VtResult<Self> {
        Self::sized(TerminalSize::new(cols, rows), scrollback, (18, 36))
    }

    fn with_size(scrollback: u32, pixels: (u32, u32)) -> crate::VtResult<Self> {
        Self::sized(TerminalSize::default(), scrollback, pixels)
    }

    fn sized(size: TerminalSize, scrollback: u32, pixels: (u32, u32)) -> crate::VtResult<Self> {
        Ok(Self(Rc::new(RefCell::new(GhosttyEmulator::new(
            size,
            scrollback as usize,
            pixels,
        )?))))
    }

    /// The visible grid, including when no terminal view is mounted.
    pub fn screen_text(&self) -> String {
        let emulator = self.0.borrow();
        let end = emulator.line_count();
        let start = end.saturating_sub(emulator.screen_height());
        (start..end)
            .map(|row| emulator.line(row).text())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn feed(&self, bytes: &[u8]) -> Vec<TerminalEmulatorEvent> {
        let mut emulator = self.0.borrow_mut();
        emulator.feed(bytes);
        emulator.take_events()
    }
}

#[derive(Clone)]
enum Renderer {
    Nsh(ComponentRef<Terminal>),
    Native(ElementRef, Rc<grid::Surface>),
}

#[derive(Clone)]
pub struct GhosttyTerminalApi {
    emulator: SharedEmulator,
    renderer: Renderer,
    keyboard: ElementRef,
    events: Scope<GhosttyTerminalEvent>,
    read_only: bool,
    link_down: Rc<std::cell::RefCell<Option<crate::Link>>>,
}

impl GhosttyTerminalApi {
    /// Feed an arbitrary output chunk, including partial UTF-8 characters.
    /// No decoding or reassembly is needed in the transport.
    pub fn write(&self, bytes: &[u8]) {
        self.feed(bytes, false);
        self.redraw();
    }

    /// Restore historical output without sending replies to the live program.
    pub fn replay(&self, bytes: &[u8]) {
        self.feed(bytes, true);
        self.redraw();
    }

    fn feed(&self, bytes: &[u8], replay: bool) {
        self.emulator.borrow_mut().feed(bytes);
        self.forward_events(!replay);
    }

    /// The visible grid as plain text.
    pub fn screen_text(&self) -> String {
        TerminalBuffer(self.emulator.clone()).screen_text()
    }

    /// The part of the grid currently in view, including when scrolled.
    pub fn viewport_text(&self) -> String {
        self.emulator
            .borrow()
            .viewport()
            .iter()
            .map(|row| row.line.text())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Scripted drag for the app's own check window, in native grid cells.
    pub fn check_drag(&self, start: (f64, f64), end: (f64, f64)) {
        use ghostty_vt::{key::Mods, mouse::Button};
        use grid_input::Action::{Motion, Press, Release};

        for (action, (x, y)) in [(Press, start), (Motion, end), (Release, end)] {
            self.pointer(Pointer {
                action,
                button: Some(Button::Left),
                x,
                y,
                time: 1.0,
                mods: Mods::empty(),
                delta: 0.0,
                held: action != Release,
            });
        }
    }

    /// Sends a Command-click through the same pointer path as AppKit.
    pub fn check_link(&self, x: f64, y: f64) {
        let mut pointer = Pointer {
            action: grid_input::Action::Press,
            button: Some(ghostty_vt::mouse::Button::Left),
            x,
            y,
            time: 0.0,
            mods: ghostty_vt::key::Mods::SUPER,
            delta: 0.0,
            held: true,
        };
        self.pointer(pointer);
        pointer.action = grid_input::Action::Release;
        pointer.held = false;
        self.pointer(pointer);
    }

    pub fn selected_text(&self) -> Option<String> {
        grid_input::selected_text(&self.emulator.borrow().terminal)
    }

    pub fn send_keys(&self, text: String) {
        self.send(text.into_bytes());
    }

    pub fn scroll_lines(&self, lines: isize) {
        self.emulator
            .borrow_mut()
            .scroll(ScrollViewport::Delta(lines));
        self.redraw();
    }

    /// Give the terminal the window's keyboard focus.
    pub fn focus(&self) {
        self.keyboard.focus();
    }

    fn redraw(&self) {
        match &self.renderer {
            Renderer::Nsh(rows) => {
                if let Some(view) = rows.api::<TerminalApi>() {
                    // nsh 0.6.1 only exposes a string write. The shared
                    // emulator has the real bytes. Invalidate its rows.
                    view.write(String::new());
                }
            }
            Renderer::Native(view, surface) => {
                let emulator = self.emulator.borrow();
                let cursor = if emulator.terminal.is_viewport_active() == Ok(true) {
                    emulator.cursor()
                } else {
                    None
                };
                surface.publish(emulator.viewport(), cursor);
                view.command("redraw", JsonValue::Null);
            }
        }
    }

    fn forward_events(&self, live: bool) {
        let events = self.emulator.borrow_mut().take_events();
        for event in events {
            match event {
                TerminalEmulatorEvent::Reply(bytes) if live && !self.read_only => {
                    self.events.emit(GhosttyTerminalEvent::Data(bytes))
                }
                TerminalEmulatorEvent::Title(title) => self
                    .events
                    .emit(GhosttyTerminalEvent::TitleChange(title.into())),
                TerminalEmulatorEvent::Bell if live => self.events.emit(GhosttyTerminalEvent::Bell),
                _ => {}
            }
        }
    }

    fn native_event(&self, event: &NativeEvent) {
        match event.name.as_ref() {
            "size" => {
                let Some([cols, rows, width, height]) = event
                    .data
                    .as_array()
                    .and_then(|values| <&[JsonValue; 4]>::try_from(values.as_slice()).ok())
                    .map(|values| values.each_ref().map(|v| v.as_u64().unwrap_or(1) as u32))
                else {
                    return;
                };
                self.emulator
                    .borrow_mut()
                    .resize_pixels(TerminalSize::new(cols as u16, rows as u16), (width, height));
                self.events.emit(GhosttyTerminalEvent::Resize(cols, rows));
                self.forward_events(true);
                self.redraw();
            }
            "pointer" => {
                if let Some(pointer) = Pointer::parse(&event.data) {
                    self.pointer(pointer);
                }
            }
            _ => {}
        }
    }

    fn pointer(&self, pointer: Pointer) {
        if pointer.action == grid_input::Action::Press {
            self.focus();
        }
        let get_link = || self.emulator.borrow().link_at(pointer);
        if pointer.action == grid_input::Action::Release {
            let down = self.link_down.borrow_mut().take();
            if let Some(link) = down {
                if get_link().as_ref() == Some(&link) {
                    self.events.emit(GhosttyTerminalEvent::OpenLink(link));
                }
                return;
            }
        }
        if pointer.action == grid_input::Action::Motion && self.link_down.borrow().is_some() {
            return;
        }
        if pointer.action == grid_input::Action::Press
            && pointer.button == Some(ghostty_vt::mouse::Button::Left)
            && pointer.mods.contains(ghostty_vt::key::Mods::SUPER)
            && let Some(link) = get_link()
        {
            self.link_down.replace(Some(link));
            return;
        }
        let result = self.emulator.borrow_mut().pointer(pointer);
        match result {
            Ok(bytes) if !bytes.is_empty() && !self.read_only => {
                self.events.emit(GhosttyTerminalEvent::Data(bytes));
            }
            Ok(_) => {}
            Err(error) => tracing::warn!(%error, "cannot handle terminal pointer input"),
        }
        self.redraw();
    }

    fn send(&self, bytes: Vec<u8>) {
        if bytes.is_empty() || self.read_only {
            return;
        }
        if matches!(self.renderer, Renderer::Native(..)) {
            let mut emulator = self.emulator.borrow_mut();
            if emulator.terminal.is_viewport_active() == Ok(false) {
                emulator.scroll(ScrollViewport::Bottom);
                drop(emulator);
                self.redraw();
            }
        }
        self.events.emit(GhosttyTerminalEvent::Data(bytes));
    }
}

// Registers the API without exposing the binary transport to TS.
#[methods]
impl GhosttyTerminalApi {}

/// A terminal with Ghostty's parser and key encoder.
#[component(methods = GhosttyTerminalApi)]
pub fn GhosttyTerminal(
    props: GhosttyTerminalProps,
    cx: Scope<GhosttyTerminalEvent>,
) -> impl IntoElement {
    let buffer = use_context::<TerminalBuffer>().map(Ok).unwrap_or_else(|| {
        TerminalBuffer::with_size(
            props.scrollback.get_untracked(),
            (
                (props.font_size.get_untracked().0 * 1.2).round() as u32,
                (props.line_height.get_untracked().0 * 2.0).round() as u32,
            ),
        )
    });
    let emulator = match buffer {
        Ok(buffer) => buffer.0,
        Err(error) => return text(format!("Could not open the terminal. {error}")).into_element(),
    };

    let renderer = if props.native_renderer.get_untracked() {
        Renderer::Native(element_ref(), Rc::new(grid::Surface::new()))
    } else {
        let handle = emulator.clone();
        provide_context(TerminalEmulatorFactory::new(move |_, _| {
            Box::new(RowsEmulator(handle.clone()))
        }));
        Renderer::Nsh(component_ref::<Terminal>())
    };
    let keyboard = element_ref();
    let api = GhosttyTerminalApi {
        emulator,
        renderer,
        keyboard,
        events: cx,
        read_only: props.read_only.get_untracked(),
        link_down: Rc::default(),
    };
    cx.methods(api.clone());

    let child = match &api.renderer {
        Renderer::Nsh(rows) => {
            let api = api.clone();
            terminal()
                .size_full()
                .component_ref(rows)
                .scrollback(props.scrollback)
                .font_family(props.font_family)
                .font_size(props.font_size)
                .line_height(props.line_height)
                .cursor_class(Some(SharedString::from("bg-foreground/60")))
                .on_resize(move |event: &TerminalEvent| {
                    if let TerminalEvent::Resize(cols, rows) = *event {
                        cx.emit(GhosttyTerminalEvent::Resize(cols, rows));
                        api.forward_events(true);
                    }
                })
                .into_element()
        }
        Renderer::Native(handle, surface) => {
            let (api, surface) = (api.clone(), surface.clone());
            native(grid::COMPONENT)
                .size_full()
                .element_ref(handle)
                .prop("transparent", move || {
                    JsonValue::from(props.transparent.get())
                })
                .prop("frame", JsonValue::from(surface.id))
                .prop("family", move || {
                    props
                        .font_family
                        .get()
                        .map(|name| JsonValue::from(name.to_string()))
                        .unwrap_or_default()
                })
                .prop("size", move || JsonValue::from(props.font_size.get().0))
                .prop("height", move || JsonValue::from(props.line_height.get().0))
                .prop("ligatures", move || JsonValue::from(props.ligatures.get()))
                .on_native_event(move |event: &NativeEvent| api.native_event(event))
                .into_element()
        }
    };

    let (down, up, focus, blur) = (api.clone(), api.clone(), api.clone(), api);
    view()
        .size_full()
        .element_ref(&keyboard)
        .focusable(true)
        .capture_keys(crate::keys::capture())
        .on_mouse_up(move |event: &MouseEvent| {
            if event.button == Some(MouseButton::Left) {
                // At once, for what is typed right behind the press.
                keyboard.focus();
                // The stock terminal focuses its text field on a click.
                // Restore hardware-key focus after the press, leaving
                // the stock view's hit testing and scroll intact.
                request_animation_frame(move |_| keyboard.focus());
            }
        })
        .on_key_down(move |event: &KeyEvent| {
            let key = event.key.as_str();
            if event.modifiers.cmd {
                if event.repeat {
                    return;
                }
                match key.to_ascii_lowercase().as_str() {
                    "v" if !down.read_only => {
                        let api = down.clone();
                        spawn(async move {
                            send_paste(&api, clipboard_text().await);
                        });
                    }
                    "c" => {
                        if let Some(text) = down.selected_text() {
                            drop(set_clipboard_text(text));
                        }
                    }
                    "a" if matches!(down.renderer, Renderer::Native(..))
                        && down.emulator.borrow_mut().select_all().is_ok() =>
                    {
                        down.redraw()
                    }
                    _ => {}
                }
                return;
            }
            if (event.modifiers.shift || down.read_only)
                && matches!(down.renderer, Renderer::Native(..))
            {
                let height = down.emulator.borrow().screen_height() as isize;
                let scroll = match key {
                    "PageUp" => ScrollViewport::Delta(-height),
                    "PageDown" => ScrollViewport::Delta(height),
                    "Home" => ScrollViewport::Top,
                    "End" => ScrollViewport::Bottom,
                    _ => ScrollViewport::Delta(0),
                };
                if scroll != ScrollViewport::Delta(0) {
                    down.emulator.borrow_mut().scroll(scroll);
                    down.redraw();
                    return;
                }
            }
            let action = if event.repeat {
                Action::Repeat
            } else {
                Action::Press
            };
            send_key(&down, event, action);
        })
        .on_key_up(move |event: &KeyEvent| {
            if !event.modifiers.cmd {
                send_key(&up, event, Action::Release);
            }
        })
        .on_focus(move || send_focus(&focus, focus::Event::Gained))
        .on_blur(move || send_focus(&blur, focus::Event::Lost))
        .child(child)
        .into_element()
}

fn send_key(api: &GhosttyTerminalApi, event: &KeyEvent, action: Action) {
    let bytes = {
        let emulator = &mut *api.emulator.borrow_mut();
        emulator.keys.encode(&emulator.terminal, event, action)
    };
    match bytes {
        Ok(bytes) => api.send(bytes),
        Err(error) => tracing::warn!(%error, "cannot encode terminal key"),
    }
}

fn send_paste(api: &GhosttyTerminalApi, text: String) {
    if text.is_empty() {
        return;
    }
    let bracketed = api.emulator.borrow().modes().bracketed_paste;
    let mut text = text.into_bytes();
    let mut encoded = vec![0; text.len() + 12];
    match paste::encode(&mut text, bracketed, &mut encoded) {
        Ok(len) => {
            encoded.truncate(len);
            api.send(encoded);
        }
        Err(error) => tracing::warn!(%error, "cannot encode terminal paste"),
    }
}

fn send_focus(api: &GhosttyTerminalApi, event: focus::Event) {
    use ghostty_vt::terminal::Mode;

    if !api.read_only && api.emulator.borrow().terminal.mode(Mode::FOCUS_EVENT) == Ok(true) {
        let mut bytes = [0; 3];
        if let Ok(len) = event.encode(&mut bytes) {
            api.events
                .emit(GhosttyTerminalEvent::Data(bytes[..len].to_vec()));
        }
    }
}

struct RowsEmulator(SharedEmulator);

impl TerminalEmulator for RowsEmulator {
    fn feed(&mut self, bytes: &[u8]) {
        if !bytes.is_empty() {
            self.0.borrow_mut().feed(bytes);
        }
    }

    fn resize(&mut self, size: TerminalSize) {
        self.0.borrow_mut().resize(size);
    }
    fn line_count(&self) -> usize {
        self.0.borrow().line_count()
    }
    fn line(&self, index: usize) -> TerminalLine {
        self.0.borrow().line(index)
    }
    fn cursor(&self) -> Option<TerminalCursor> {
        self.0.borrow().cursor()
    }
    fn cursor_position(&self) -> TerminalCursor {
        self.0.borrow().cursor_position()
    }
    fn modes(&self) -> TerminalModes {
        self.0.borrow().modes()
    }

    fn take_events(&mut self) -> Vec<TerminalEmulatorEvent> {
        // The wrapper forwards events directly, keeping binary replies out
        // of nsh 0.6.1's string-based Data event.
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::TerminalBuffer;

    /// Claude Code draws its command line 100 cells wide. A buffer made at
    /// that size reads its rule and input line whole before any view is
    /// shown; the 80-cell default read them jumbled (Claude Code's trial,
    /// 2026-12-16).
    #[test]
    fn a_buffer_made_at_its_programs_size_reads_its_screen_whole() {
        let rule = "─".repeat(100);
        let screen =
            format!("\x1b[2J\x1b[H{rule}\r\n❯ Say hello in one short sentence.\r\n{rule}\r\n");
        let whole = |buffer: &TerminalBuffer| {
            buffer
                .screen_text()
                .lines()
                .filter(|line| line.trim_end() == rule)
                .count()
        };
        let sized = TerminalBuffer::with_cells(100, 100, 30).unwrap();
        sized.feed(screen.as_bytes());
        assert_eq!(whole(&sized), 2, "{}", sized.screen_text());
        let default = TerminalBuffer::new(100).unwrap();
        default.feed(screen.as_bytes());
        assert_eq!(whole(&default), 0);
    }
}
