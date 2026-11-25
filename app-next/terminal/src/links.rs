//! Resolve a Ghostty cell before sending a Command-click to the app.
use ghostty_vt::{
    Terminal,
    screen::CellWide,
    terminal::{Point, PointCoordinate},
};

#[derive(Clone, Debug, PartialEq, nsh_core::prelude::JsObject)]
pub struct Link {
    /// The text or OSC 8 target under the pointer.
    pub target: String,
    /// The working directory reported by the terminal.
    pub cwd: Option<String>,
}

pub(crate) fn at(terminal: &Terminal, x: u16, y: u32, columns: u16) -> Option<Link> {
    let grid = terminal
        .grid_ref(Point::Viewport(PointCoordinate { x, y }))
        .ok()?;
    let cwd = || {
        terminal
            .pwd()
            .ok()
            .filter(|p| !p.is_empty())
            .map(str::to_owned)
    };
    if grid.cell().ok()?.has_hyperlink().ok()? {
        let mut buf = vec![0; 512];
        let length = match grid.hyperlink_uri(&mut buf) {
            Ok(n) => n,
            Err(ghostty_vt::Error::OutOfSpace { required }) if required <= 8192 => {
                buf.resize(required, 0);
                grid.hyperlink_uri(&mut buf).ok()?
            }
            _ => return None,
        };
        if length > 0 {
            buf.truncate(length);
            return Some(Link {
                target: String::from_utf8(buf).ok()?,
                cwd: cwd(),
            });
        }
    }
    let mut row = String::new();
    let mut byte = 0;
    for col in 0..columns {
        let g = terminal
            .grid_ref(Point::Viewport(PointCoordinate { x: col, y }))
            .ok()?;
        if col == x {
            byte = row.len();
        }
        let cell = g.cell().ok()?;
        if matches!(
            cell.wide().ok()?,
            CellWide::SpacerTail | CellWide::SpacerHead
        ) {
            if col == x {
                byte = row.char_indices().next_back().map_or(byte, |(i, _)| i);
            }
            continue;
        }
        let mut chars = [' '; 16];
        let n = g.graphemes(&mut chars).unwrap_or_default();
        if n == 0 {
            row.push(' ');
        } else {
            row.extend(&chars[..n]);
        }
    }
    let target = token(&row, byte)?;
    Some(Link {
        target: target.into(),
        cwd: cwd(),
    })
}

fn token(row: &str, byte: usize) -> Option<&str> {
    let split = |c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '<' | '>' | '|');
    let at = row.get(byte..)?.chars().next()?;
    if split(at) {
        return None;
    }
    let left = row[..byte]
        .rfind(split)
        .map_or(0, |i| i + row[i..].chars().next().unwrap().len_utf8());
    let right = row[byte..].find(split).map_or(row.len(), |i| byte + i);
    let raw = &row[left..right];
    let start = raw.trim_start_matches(['(', '[', '{']);
    let clean = start.trim_end_matches(['.', ',', ';', '!', ')', ']', '}']);
    let found = left + raw.len() - start.len();
    if !(found..found + clean.len()).contains(&byte) {
        return None;
    }
    likely(clean).then_some(clean)
}

fn likely(s: &str) -> bool {
    ["http://", "https://", "file://"]
        .iter()
        .any(|scheme| s.starts_with(scheme))
        || s.contains('/')
        || s.contains('.')
        || s.contains(':')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_printed_urls_and_paths_at_the_pointer() {
        let line = "open (https://example.test/a), or src/file.R:12:4.";
        assert_eq!(token(line, 12), Some("https://example.test/a"));
        assert_eq!(token(line, 40), Some("src/file.R:12:4"));
        assert_eq!(token(line, 1), None);
    }

    #[test]
    fn resolves_an_osc8_link_and_uses_ghosttys_working_directory() {
        let mut emulator =
            crate::GhosttyEmulator::new(nsh_base::TerminalSize::new(80, 24), 20, (9, 18)).unwrap();
        emulator.terminal.vt_write(b"\x1b]7;file:///tmp/project\x07\x1b]8;;https://example.test/path\x07click here\x1b]8;;\x07");
        let link = at(&emulator.terminal, 3, 0, 80).unwrap();
        assert_eq!(link.target, "https://example.test/path");
        assert!(
            link.cwd
                .as_deref()
                .is_some_and(|cwd| cwd.ends_with("/tmp/project"))
        );
    }
}
