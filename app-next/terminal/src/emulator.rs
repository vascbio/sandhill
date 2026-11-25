//! Adapts Ghostty's screen and scrollback to nsh's styled terminal rows.
//!
//! The render-state iteration and cell conversion are adapted from
//! gpui-cn's terminal/core.rs (itself derived from Herdr, Apache-2.0).

use ghostty_vt::{
    Error, Terminal, TerminalOptions,
    render::{CellIteration, CellIterator, Dirty, RenderState, RowId, RowIterator},
    screen::{Cell, CellContentTag, CellWide, GridRef, Screen},
    style::{Palette, RgbColor, Style, StyleColor, Underline},
    terminal::{ClipboardWritePolicy, Event, Mode, Point, PointCoordinate},
};
use nsh_base::{
    TerminalColor, TerminalCursor, TerminalEmulator, TerminalEmulatorEvent, TerminalLine,
    TerminalModes, TerminalRun, TerminalSize, TerminalStyle,
};

use crate::{
    grid_input::{GridInput, Pointer},
    keys::KeyEncoder,
};

/// Ghostty supplies the rows, cursor, history, input modes, and query replies.
pub struct GhosttyEmulator {
    pub(crate) terminal: Terminal,
    pub(crate) keys: KeyEncoder,
    input: GridInput,
    size: TerminalSize,
    cell_pixels: (u32, u32),
    screen: ScreenRows,
}

impl GhosttyEmulator {
    /// Make an emulator with a bounded history. Cell dimensions in physical
    /// pixels are used for terminal size queries.
    pub fn new(
        size: TerminalSize,
        scrollback: usize,
        cell_pixels: (u32, u32),
    ) -> crate::VtResult<Self> {
        let mut terminal = Terminal::new(TerminalOptions {
            cols: size.cols,
            rows: size.rows,
            max_scrollback: if scrollback == 0 { 0 } else { 10_000_000 },
        })?;
        terminal.set_scrollback_max_lines(Some(scrollback))?;
        terminal.set_terminfo_name(Some("xterm-256color"))?;
        terminal.set_xtversion(Some("Sandhill".into()));
        terminal.set_size_reports(true);
        terminal.set_clipboard_write_policy(ClipboardWritePolicy::Deny);
        // Keep Ghostty's shell prompt redraw behaviour when the grid changes.
        terminal.vt_write(b"\x1b]133;A;redraw=1\x07\x1b]133;C\x07");
        let mut this = Self {
            terminal,
            keys: KeyEncoder::new()?,
            input: GridInput::new()?,
            size,
            cell_pixels: (cell_pixels.0.max(1), cell_pixels.1.max(1)),
            screen: ScreenRows::new()?,
        };
        this.resize_grid(size)?;
        Ok(this)
    }

    fn resize_grid(&mut self, size: TerminalSize) -> crate::VtResult<()> {
        self.terminal
            .resize(size.cols, size.rows, self.cell_pixels.0, self.cell_pixels.1)?;
        self.size = size;
        self.screen.refresh(&self.terminal, size.rows)
    }

    pub(crate) fn resize_pixels(&mut self, size: TerminalSize, pixels: (u32, u32)) {
        self.cell_pixels = pixels;
        self.resize(size);
    }

    pub(crate) fn viewport(&self) -> Vec<GridRow> {
        self.screen
            .lines
            .iter()
            .map(|(_, row)| row.clone())
            .collect()
    }

    pub(crate) fn scroll(&mut self, scroll: ghostty_vt::terminal::ScrollViewport) {
        self.terminal.scroll_viewport(scroll);
        self.refresh();
    }

    pub(crate) fn link_at(&self, pointer: Pointer) -> Option<crate::Link> {
        if pointer.x < 0.0
            || pointer.y < 0.0
            || pointer.x >= f64::from(self.size.cols)
            || pointer.y >= f64::from(self.size.rows)
        {
            return None;
        }
        crate::links::at(
            &self.terminal,
            pointer.x as u16,
            pointer.y as u32,
            self.size.cols,
        )
    }

    pub(crate) fn pointer(&mut self, pointer: Pointer) -> crate::VtResult<Vec<u8>> {
        let bytes = self
            .input
            .apply(&mut self.terminal, pointer, self.size, self.cell_pixels)?;
        self.refresh();
        Ok(bytes)
    }

    pub(crate) fn select_all(&mut self) -> crate::VtResult<()> {
        self.terminal
            .set_selection(self.terminal.select_all()?.as_ref())?;
        self.refresh();
        Ok(())
    }

    fn refresh(&mut self) {
        if let Err(error) = self.screen.refresh(&self.terminal, self.size.rows) {
            tracing::warn!(%error, "cannot read Ghostty's screen");
        }
    }

    pub(crate) fn screen_height(&self) -> usize {
        usize::from(self.size.rows)
    }

    fn history_len(&self) -> usize {
        if self.terminal.active_screen() == Ok(Screen::Alternate) {
            return 0;
        }
        self.terminal.scrollback_rows().unwrap_or_default()
    }

    fn history_line(&self, row: usize) -> crate::VtResult<TerminalLine> {
        let palette = self.terminal.color_palette()?;
        let mut line = LineBuilder::new(
            &palette,
            self.terminal.fg_color()?,
            self.terminal.bg_color()?,
            self.terminal.mode(Mode::REVERSE_COLORS)?,
        );
        let mut scratch = String::new();
        let y = row as u32;
        for x in 0..self.size.cols {
            let grid = self
                .terminal
                .grid_ref(Point::History(PointCoordinate { x, y }))?;
            let cell = grid.cell()?;
            if cell.wide()? == CellWide::SpacerTail {
                continue;
            }
            scratch.clear();
            history_text(&grid, cell, &mut scratch)?;
            line.push(cell, grid.style()?, &scratch)?;
        }
        Ok(line.finish())
    }
}

impl TerminalEmulator for GhosttyEmulator {
    fn feed(&mut self, bytes: &[u8]) {
        self.terminal.vt_write(bytes);
        self.refresh();
    }

    fn resize(&mut self, size: TerminalSize) {
        if let Err(error) = self.resize_grid(size) {
            tracing::warn!(%error, "cannot resize Ghostty's screen");
        }
    }

    fn line_count(&self) -> usize {
        self.history_len() + usize::from(self.size.rows)
    }

    fn line(&self, index: usize) -> TerminalLine {
        match index.checked_sub(self.history_len()) {
            Some(row) => self
                .screen
                .lines
                .get(row)
                .map(|(_, row)| row.line.clone())
                .unwrap_or_default(),
            None => self.history_line(index).unwrap_or_default(),
        }
    }

    fn cursor(&self) -> Option<TerminalCursor> {
        self.terminal
            .is_cursor_visible()
            .unwrap_or(false)
            .then(|| self.cursor_position())
    }

    fn cursor_position(&self) -> TerminalCursor {
        let mut cursor = TerminalCursor::default();
        cursor.col = self.terminal.cursor_x().unwrap_or_default();
        cursor.row = self.terminal.cursor_y().unwrap_or_default();
        cursor
    }

    fn take_events(&mut self) -> Vec<TerminalEmulatorEvent> {
        self.terminal
            .events()
            .filter_map(|event| match event {
                Event::PtyWrite(bytes) => Some(TerminalEmulatorEvent::Reply(bytes)),
                Event::TitleChanged(title) => Some(TerminalEmulatorEvent::Title(title)),
                Event::Bell => Some(TerminalEmulatorEvent::Bell),
                _ => None,
            })
            .collect()
    }

    fn modes(&self) -> TerminalModes {
        let mut modes = TerminalModes::default();
        modes.application_cursor = self.terminal.mode(Mode::DECCKM).unwrap_or_default();
        modes.bracketed_paste = self
            .terminal
            .mode(Mode::BRACKETED_PASTE)
            .unwrap_or_default();
        modes
    }
}

/// Keep the live rows in Ghostty's render-state order. The scrollback is
/// looked up only when nsh's virtual list asks for it.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct GridRow {
    pub line: TerminalLine,
    pub selection: Option<(u16, u16)>,
}

struct ScreenRows {
    state: RenderState,
    rows: RowIterator,
    cells: CellIterator,
    lines: Vec<(RowId, GridRow)>,
}

impl ScreenRows {
    fn new() -> crate::VtResult<Self> {
        Ok(Self {
            state: RenderState::new()?,
            rows: RowIterator::new()?,
            cells: CellIterator::new()?,
            lines: Vec::new(),
        })
    }

    fn refresh(&mut self, terminal: &Terminal, height: u16) -> crate::VtResult<()> {
        let snapshot = self.state.update(terminal)?;
        let rebuild = snapshot.dirty()? == Dirty::Full || self.lines.len() != usize::from(height);
        self.lines
            .resize_with(height.into(), || (RowId([0; 2]), GridRow::default()));
        let colors = snapshot.colors()?;
        let palette = Palette(colors.palette);
        let fg = terminal.fg_color()?;
        let bg = terminal.bg_color()?;
        let inverse = terminal.mode(Mode::REVERSE_COLORS)?;
        let mut rows = self.rows.update(&snapshot)?;
        let mut scratch = String::new();
        for (last_id, line) in &mut self.lines {
            let Some(row) = rows.next() else { break };
            let id = row.id()?;
            line.selection = row
                .selection()?
                .map(|selected| (selected.start_x, selected.end_x));
            if !rebuild && !row.dirty()? && *last_id == id {
                continue;
            }
            let mut cells = self.cells.update(row)?;
            let mut builder = LineBuilder::new(&palette, fg, bg, inverse);
            while let Some(cell) = cells.next() {
                live_cell(cell, &mut scratch, &mut builder)?;
            }
            line.line = builder.finish();
            *last_id = id;
        }
        snapshot.clean()
    }
}

fn live_cell(
    cell: &CellIteration<'_>,
    scratch: &mut String,
    line: &mut LineBuilder<'_>,
) -> crate::VtResult<()> {
    let raw = cell.raw_cell()?;
    if raw.wide()? == CellWide::SpacerTail {
        return Ok(());
    }
    scratch.clear();
    cell.graphemes_utf8(scratch)?;
    line.push(raw, cell.style()?, scratch)
}

fn history_text(grid: &GridRef<'_>, cell: Cell, out: &mut String) -> crate::VtResult<()> {
    if cell.content_tag()? != CellContentTag::CodepointGrapheme {
        if let Some(ch) = char::from_u32(cell.codepoint()?).filter(|ch| *ch != '\0') {
            out.push(ch);
        }
        return Ok(());
    }
    let mut stack = ['\0'; 8];
    match grid.graphemes(&mut stack) {
        Ok(len) => out.extend(&stack[..len]),
        Err(Error::OutOfSpace { required }) => {
            let mut codes = vec!['\0'; required];
            let len = grid.graphemes(&mut codes)?;
            out.extend(&codes[..len]);
        }
        Err(error) => return Err(error),
    }
    Ok(())
}

struct LineBuilder<'a> {
    runs: Vec<TerminalRun>,
    palette: &'a Palette,
    fg: Option<RgbColor>,
    bg: Option<RgbColor>,
    inverse: bool,
    pending_spaces: usize,
}

impl<'a> LineBuilder<'a> {
    fn new(
        palette: &'a Palette,
        fg: Option<RgbColor>,
        bg: Option<RgbColor>,
        inverse: bool,
    ) -> Self {
        Self {
            runs: Vec::new(),
            palette,
            fg,
            bg,
            inverse,
            pending_spaces: 0,
        }
    }

    fn push(&mut self, cell: Cell, style: Style, text: &str) -> crate::VtResult<()> {
        let mut out = TerminalStyle::default();
        out.fg = self.color(style.fg_color).or(self.fg.map(rgb));
        out.bg = match cell.content_tag()? {
            CellContentTag::BgColorPalette => Some(rgb(self.palette.get(cell.bg_color_palette()?))),
            CellContentTag::BgColorRgb => Some(rgb(cell.bg_color_rgb()?)),
            _ => self.color(style.bg_color),
        }
        .or(self.bg.map(rgb));
        out.bold = style.bold;
        out.dim = style.faint;
        out.italic = style.italic;
        out.underline = style.underline != Underline::None;
        out.strikethrough = style.strikethrough;
        out.inverse = style.inverse ^ self.inverse;
        out.hidden = style.invisible;
        // Omit unpainted trailing cells. Keep gaps before later text and
        // blank cells with a style (e.g. a full-width Vim status line).
        if text.is_empty() && out == TerminalStyle::default() {
            self.pending_spaces += 1;
        } else {
            let spaces = std::mem::take(&mut self.pending_spaces);
            if spaces > 0 {
                self.run(TerminalStyle::default())
                    .extend(std::iter::repeat_n(' ', spaces));
            }
            self.run(out)
                .push_str(if text.is_empty() { " " } else { text });
        }
        Ok(())
    }

    fn run(&mut self, style: TerminalStyle) -> &mut String {
        if self.runs.last().is_none_or(|r| r.style != style) {
            self.runs.push(TerminalRun::new(String::new(), style));
        }
        &mut self.runs.last_mut().expect("run just created").text
    }

    fn color(&self, color: StyleColor) -> Option<TerminalColor> {
        match color {
            StyleColor::None => None,
            StyleColor::Palette(index) => Some(rgb(self.palette.get(index))),
            StyleColor::Rgb(value) => Some(rgb(value)),
        }
    }

    fn finish(self) -> TerminalLine {
        TerminalLine::new(self.runs)
    }
}

fn rgb(color: RgbColor) -> TerminalColor {
    TerminalColor::Rgb(color.r, color.g, color.b)
}

#[cfg(test)]
mod tests {
    use ghostty_vt::{key::Mods, mouse::Button, terminal::ScrollViewport};

    use super::*;
    use crate::grid_input::{self, Action, Pointer};

    fn click(action: Action, x: f64, y: f64) -> Pointer {
        Pointer {
            action,
            button: Some(Button::Left),
            x,
            y,
            time: 1.0,
            mods: Mods::empty(),
            delta: 0.0,
            held: action != Action::Release,
        }
    }

    #[test]
    fn scrolled_rows_keep_their_place_and_copy_without_soft_wraps() {
        let mut emulator = GhosttyEmulator::new(TerminalSize::new(8, 3), 100, (10, 20)).unwrap();
        emulator.feed(b"old line continues\r\nnext\r\nnewer\r\nlast");
        emulator.scroll(ScrollViewport::Top);
        assert_eq!(emulator.viewport()[0].line.text(), "old line");
        emulator.feed(b"\r\nlatest");
        assert_eq!(emulator.viewport()[0].line.text(), "old line");

        emulator.pointer(click(Action::Press, 0.1, 0.1)).unwrap();
        emulator.pointer(click(Action::Motion, 1.9, 1.1)).unwrap();
        assert_eq!(emulator.viewport()[0].selection, Some((0, 7)));
        emulator.pointer(click(Action::Motion, 2.9, 2.1)).unwrap();
        emulator.pointer(click(Action::Release, 2.9, 2.1)).unwrap();
        assert_eq!(
            grid_input::selected_text(&emulator.terminal).as_deref(),
            Some("old line continues")
        );
        emulator.scroll(ScrollViewport::Bottom);
        assert!(
            emulator
                .viewport()
                .iter()
                .any(|row| row.line.text().contains("latest"))
        );
    }

    #[test]
    fn full_screen_mouse_reporting_uses_ghosttys_protocol_and_shift_selects() {
        let mut emulator = GhosttyEmulator::new(TerminalSize::new(20, 5), 100, (10, 20)).unwrap();
        emulator.feed(b"\x1b[?1049h\x1b[?1002h\x1b[?1006hfull screen");
        assert_eq!(
            emulator.pointer(click(Action::Press, 1.5, 2.5)).unwrap(),
            b"\x1b[<0;2;3M"
        );
        assert_eq!(
            emulator.pointer(click(Action::Motion, 2.5, 2.5)).unwrap(),
            b"\x1b[<32;3;3M"
        );
        assert_eq!(
            emulator.pointer(click(Action::Release, 2.5, 2.5)).unwrap(),
            b"\x1b[<0;3;3m"
        );
        let wheel = Pointer {
            action: Action::Wheel,
            delta: 1.0,
            button: None,
            held: false,
            ..click(Action::Press, 2.5, 2.5)
        };
        assert_eq!(emulator.pointer(wheel).unwrap(), b"\x1b[<64;3;3M");

        for (action, x) in [
            (Action::Press, 0.1),
            (Action::Motion, 3.9),
            (Action::Release, 3.9),
        ] {
            let pointer = Pointer {
                mods: Mods::SHIFT,
                ..click(action, x, 0.1)
            };
            assert!(emulator.pointer(pointer).unwrap().is_empty());
        }
        assert_eq!(
            grid_input::selected_text(&emulator.terminal).as_deref(),
            Some("full")
        );
    }
}
