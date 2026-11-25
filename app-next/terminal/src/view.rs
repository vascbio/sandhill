use std::{cell::RefCell, rc::Rc};

use ghostty_vt::{focus, key::Action, paste};
use nsh_base::{
    Terminal, TerminalApi, TerminalCursor, TerminalEmulator, TerminalEmulatorEvent,
    TerminalEmulatorFactory, TerminalEvent, TerminalLine, TerminalModes, TerminalSize, terminal,
};
use nsh_core::{JsonValue, KeyEvent, MouseButton, prelude::*};

use crate::{GhosttyEmulator, native as grid};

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
}

type SharedEmulator = Rc<RefCell<GhosttyEmulator>>;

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
}

impl GhosttyTerminalApi {
    /// Feed an arbitrary output chunk, including partial UTF-8 characters.
    /// No decoding or reassembly is needed in the transport.
    pub fn write(&self, bytes: &[u8]) {
        self.emulator.borrow_mut().feed(bytes);
        self.forward_events();
        self.redraw();
    }

    /// The visible grid as plain text.
    pub fn screen_text(&self) -> String {
        let emulator = self.emulator.borrow();
        let end = emulator.line_count();
        let start = end.saturating_sub(emulator.screen_height());
        (start..end)
            .map(|row| emulator.line(row).text())
            .collect::<Vec<_>>()
            .join("\n")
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
                let end = emulator.line_count();
                let height = emulator.screen_height();
                let offset = surface.scroll.get().min(end.saturating_sub(height));
                let end = end - offset;
                let rows = (end.saturating_sub(height)..end)
                    .map(|row| emulator.line(row))
                    .collect();
                let cursor = if offset == 0 { emulator.cursor() } else { None };
                surface.publish(rows, cursor);
                view.command("redraw", JsonValue::Null);
            }
        }
    }

    fn forward_events(&self) {
        let events = self.emulator.borrow_mut().take_events();
        for event in events {
            match event {
                TerminalEmulatorEvent::Reply(bytes) => {
                    self.events.emit(GhosttyTerminalEvent::Data(bytes))
                }
                TerminalEmulatorEvent::Title(title) => self
                    .events
                    .emit(GhosttyTerminalEvent::TitleChange(title.into())),
                TerminalEmulatorEvent::Bell => self.events.emit(GhosttyTerminalEvent::Bell),
                _ => {}
            }
        }
    }

    fn native_event(&self, surface: &grid::Surface, event: &NativeEvent) {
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
                self.forward_events();
                self.redraw();
            }
            "scroll" => {
                let step = event.data.as_f64().unwrap_or_default();
                let delta = surface.scroll_fraction.get() + step;
                let whole = delta.trunc() as isize;
                surface.scroll_fraction.set(delta.fract());
                if whole != 0 {
                    let emulator = self.emulator.borrow();
                    let max = emulator
                        .line_count()
                        .saturating_sub(emulator.screen_height());
                    let scroll = surface.scroll.get().saturating_add_signed(whole).min(max);
                    surface.scroll.set(scroll);
                    drop(emulator);
                    self.redraw();
                }
            }
            _ => {}
        }
    }

    fn send(&self, bytes: Vec<u8>) {
        if bytes.is_empty() {
            return;
        }
        if let Renderer::Native(_, surface) = &self.renderer
            && surface.scroll.replace(0) != 0
        {
            self.redraw();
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
    let emulator = match GhosttyEmulator::new(
        TerminalSize::default(),
        props.scrollback.get_untracked() as usize,
        (
            (props.font_size.get_untracked().0 * 1.2).round() as u32,
            (props.line_height.get_untracked().0 * 2.0).round() as u32,
        ),
    ) {
        Ok(emulator) => Rc::new(RefCell::new(emulator)),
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
                        api.forward_events();
                    }
                })
                .into_element()
        }
        Renderer::Native(handle, surface) => {
            let (api, surface) = (api.clone(), surface.clone());
            native(grid::COMPONENT)
                .size_full()
                .element_ref(handle)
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
                .on_native_event(move |event: &NativeEvent| api.native_event(&surface, event))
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
                // The stock terminal focuses its text field on a click.
                // Restore hardware-key focus after the press, leaving
                // the stock view's hit testing and scroll intact.
                request_animation_frame(move |_| keyboard.focus());
            }
        })
        .on_key_down(move |event: &KeyEvent| {
            if event.modifiers.cmd {
                if event.key.as_str().eq_ignore_ascii_case("v") && !event.repeat {
                    let api = down.clone();
                    spawn(async move {
                        send_paste(&api, clipboard_string().await);
                    });
                }
                return;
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

    if api.emulator.borrow().terminal.mode(Mode::FOCUS_EVENT) == Ok(true) {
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
