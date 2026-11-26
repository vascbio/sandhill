//! Pointer input for the native grid. Ghostty owns the viewport, selection
//! anchors and the mouse protocol of the program running in the terminal.

use std::time::Duration;

use ghostty_vt::{
    Terminal,
    key::Mods,
    mouse,
    selection::{
        FormatOptions,
        gesture::{DragEvent, Geometry, Gesture, PressEvent, ReleaseEvent},
    },
    terminal::{Point, PointCoordinate, ScrollViewport},
};
use nsh_base::TerminalSize;
use nsh_core::JsonValue;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Action {
    Press,
    Release,
    Motion,
    Wheel,
}

/// Coordinates are measured in cells, relative to the grid's top left.
#[derive(Clone, Copy)]
pub(crate) struct Pointer {
    pub action: Action,
    pub button: Option<mouse::Button>,
    pub x: f64,
    pub y: f64,
    pub time: f64,
    pub mods: Mods,
    pub delta: f64,
    pub held: bool,
}

impl Pointer {
    pub fn parse(value: &JsonValue) -> Option<Self> {
        let v: &[JsonValue; 8] = value.as_array()?.as_slice().try_into().ok()?;
        Some(Self {
            action: match v[0].as_str()? {
                "press" => Action::Press,
                "release" => Action::Release,
                "motion" => Action::Motion,
                "wheel" => Action::Wheel,
                _ => return None,
            },
            button: match v[1].as_u64()? {
                1 => Some(mouse::Button::Left),
                2 => Some(mouse::Button::Right),
                3 => Some(mouse::Button::Middle),
                _ => None,
            },
            x: v[2].as_f64()?,
            y: v[3].as_f64()?,
            time: v[4].as_f64()?,
            mods: Mods::from_bits_truncate(v[5].as_u64()? as _),
            delta: v[6].as_f64()?,
            held: v[7].as_bool()?,
        })
    }
}

pub(crate) struct GridInput {
    encoder: mouse::Encoder,
    mouse: mouse::Event,
    gesture: Gesture,
    selecting: bool,
    reporting: bool,
    fraction: f64,
}

impl GridInput {
    pub fn new() -> crate::VtResult<Self> {
        let mut encoder = mouse::Encoder::new()?;
        encoder.set_track_last_cell(true);
        Ok(Self {
            encoder,
            mouse: mouse::Event::new()?,
            gesture: Gesture::new()?,
            selecting: false,
            reporting: false,
            fraction: 0.0,
        })
    }

    pub fn apply(
        &mut self,
        terminal: &mut Terminal,
        pointer: Pointer,
        size: TerminalSize,
        cell: (u32, u32),
    ) -> crate::VtResult<Vec<u8>> {
        let reports = terminal.is_viewport_active()?
            && terminal.is_mouse_tracking()?
            && !pointer.mods.contains(Mods::SHIFT);
        if pointer.action == Action::Wheel {
            let delta = self.fraction + pointer.delta;
            let step = delta.trunc() as isize;
            self.fraction = delta.fract();
            if !reports {
                terminal.scroll_viewport(ScrollViewport::Delta(-step));
                return Ok(Vec::new());
            }
            let button = if step > 0 {
                mouse::Button::Four
            } else {
                mouse::Button::Five
            };
            let mut bytes = Vec::new();
            for _ in 0..step.unsigned_abs().min(100) {
                self.report(terminal, pointer, size, cell, Some(button), &mut bytes)?;
            }
            return Ok(bytes);
        }

        if pointer.action == Action::Press {
            self.reporting = reports;
        }
        if !self.selecting && (self.reporting || reports && !pointer.held) {
            let mut bytes = Vec::new();
            self.report(terminal, pointer, size, cell, pointer.button, &mut bytes)?;
            if pointer.action == Action::Release {
                self.reporting = false;
            }
            return Ok(bytes);
        }

        let coordinates = PointCoordinate {
            x: (pointer.x.floor() as u16).min(size.cols - 1),
            y: (pointer.y.floor() as u32).min(u32::from(size.rows) - 1),
        };
        let grid = terminal.grid_ref(Point::Viewport(coordinates))?;
        let x = pointer.x * f64::from(cell.0);
        let y = pointer.y * f64::from(cell.1);
        match pointer.action {
            Action::Press if pointer.button == Some(mouse::Button::Left) => {
                self.selecting = true;
                let selection = PressEvent::new()?
                    .set_position(x, y)?
                    .set_time(Duration::from_secs_f64(pointer.time.max(0.0)))?
                    .set_repeat_interval(Duration::from_millis(500))?
                    .set_repeat_distance(f64::from(cell.0))?
                    .apply(&mut self.gesture, terminal, grid)?;
                terminal.set_selection(selection.as_ref())?;
            }
            Action::Motion if self.selecting => {
                let selection = DragEvent::new()?
                    .set_position(x, y)?
                    .set_rectangle(pointer.mods.contains(Mods::ALT))?
                    .apply(
                        &mut self.gesture,
                        terminal,
                        grid,
                        Geometry {
                            columns: size.cols.into(),
                            cell_width: cell.0,
                            padding_left: 0,
                            screen_height: cell.1 * u32::from(size.rows),
                        },
                    )?;
                terminal.set_selection(selection.as_ref())?;
            }
            Action::Release if self.selecting => {
                self.selecting = false;
                ReleaseEvent::new()?.apply(&mut self.gesture, terminal, Some(grid))?;
            }
            _ => {}
        }

        Ok(Vec::new())
    }

    fn report(
        &mut self,
        terminal: &Terminal,
        pointer: Pointer,
        size: TerminalSize,
        cell: (u32, u32),
        button: Option<mouse::Button>,
        bytes: &mut Vec<u8>,
    ) -> crate::VtResult<()> {
        self.encoder
            .set_options_from_terminal(terminal)
            .set_any_button_pressed(pointer.held)
            .set_size(mouse::EncoderSize {
                screen_width: u32::from(size.cols) * cell.0,
                screen_height: u32::from(size.rows) * cell.1,
                cell_width: cell.0,
                cell_height: cell.1,
                padding_top: 0,
                padding_bottom: 0,
                padding_right: 0,
                padding_left: 0,
            });
        self.mouse
            .set_action(match pointer.action {
                Action::Press | Action::Wheel => mouse::Action::Press,
                Action::Release => mouse::Action::Release,
                Action::Motion => mouse::Action::Motion,
            })
            .set_button(button)
            .set_mods(pointer.mods)
            .set_position(mouse::Position {
                x: pointer.x as f32 * cell.0 as f32,
                y: pointer.y as f32 * cell.1 as f32,
            });
        self.encoder.encode_to_vec(&self.mouse, bytes)
    }
}

pub(crate) fn selected_text(terminal: &Terminal) -> Option<String> {
    let bytes = terminal
        .format_selection_alloc(FormatOptions::new().with_unwrap(true).with_trim(true))
        .ok()??;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}
