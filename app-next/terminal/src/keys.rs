//! The modifier, key and event conversion is adapted from gpui-cn's
//! terminal/core.rs (itself derived from Herdr, Apache-2.0).

use ghostty_vt::{
    Terminal,
    key::{self, Action, Key, Mods},
};
use nsh_core::KeyEvent;

pub(crate) struct KeyEncoder {
    encoder: key::Encoder,
    event: key::Event,
}

impl KeyEncoder {
    pub(crate) fn new() -> crate::VtResult<Self> {
        Ok(Self {
            encoder: key::Encoder::new()?,
            event: key::Event::new()?,
        })
    }

    pub(crate) fn encode(
        &mut self,
        terminal: &Terminal,
        input: &KeyEvent,
        action: Action,
    ) -> crate::VtResult<Vec<u8>> {
        let name = input.key.as_str();
        let code = input.code.as_str();
        let mut mods = Mods::empty();
        mods.set(Mods::SHIFT, input.modifiers.shift);
        mods.set(Mods::CTRL, input.modifiers.ctrl);
        mods.set(Mods::ALT, input.modifiers.alt);
        mods.set(Mods::SUPER, input.modifiers.cmd);

        let mapped = key_code(if code.is_empty() { name } else { code });
        let unshifted = name
            .chars()
            .next()
            .filter(|_| name.chars().count() == 1)
            .map(|ch| ch.to_lowercase().next().unwrap_or(ch))
            .map(|ch| unshift(ch, code));
        self.event
            .set_action(action)
            .set_key(mapped)
            .set_mods(mods)
            .set_unshifted_codepoint(unshifted.unwrap_or('\0'))
            .set_utf8(unshifted.map(|_| name));
        self.encoder.set_options_from_terminal(terminal);
        let mut out = Vec::new();
        self.encoder.encode_to_vec(&self.event, &mut out)?;
        Ok(out)
    }
}

// The layout's character normally supplies the base key. For shifted
// punctuation, recover the US base only when it matches the physical key.
fn unshift(ch: char, code: &str) -> char {
    let (base, physical_key) = match ch {
        '~' => ('`', "Backquote"),
        '!' => ('1', "Digit1"),
        '@' => ('2', "Digit2"),
        '#' => ('3', "Digit3"),
        '$' => ('4', "Digit4"),
        '%' => ('5', "Digit5"),
        '^' => ('6', "Digit6"),
        '&' => ('7', "Digit7"),
        '*' => ('8', "Digit8"),
        '(' => ('9', "Digit9"),
        ')' => ('0', "Digit0"),
        '_' => ('-', "Minus"),
        '+' => ('=', "Equal"),
        '{' => ('[', "BracketLeft"),
        '}' => (']', "BracketRight"),
        '|' => ('\\', "Backslash"),
        ':' => (';', "Semicolon"),
        '"' => ('\'', "Quote"),
        '<' => (',', "Comma"),
        '>' => ('.', "Period"),
        '?' => ('/', "Slash"),
        _ => return ch,
    };
    if code == physical_key { base } else { ch }
}

fn key_code(name: &str) -> Key {
    let from = |base: Key, offset: u8| {
        Key::try_from(base as i32 + i32::from(offset)).unwrap_or(Key::Unidentified)
    };
    match name.as_bytes() {
        [b'K', b'e', b'y', byte @ b'A'..=b'Z'] => return from(Key::A, byte - b'A'),
        [b'D', b'i', b'g', b'i', b't', byte @ b'0'..=b'9'] => {
            return from(Key::Digit0, byte - b'0');
        }
        [b'N', b'u', b'm', b'p', b'a', b'd', byte @ b'0'..=b'9'] => {
            return from(Key::Numpad0, byte - b'0');
        }
        [byte] if byte.is_ascii_alphabetic() => {
            return from(Key::A, byte.to_ascii_lowercase() - b'a');
        }
        [byte @ b'0'..=b'9'] => return from(Key::Digit0, byte - b'0'),
        _ => {}
    }
    if let Some(number) = name
        .strip_prefix('F')
        .and_then(|n| n.parse::<u8>().ok())
        .filter(|n| (1..=25).contains(n))
    {
        return from(Key::F1, number - 1);
    }
    match name {
        "Enter" => Key::Enter,
        "Escape" => Key::Escape,
        "Backspace" => Key::Backspace,
        "Tab" => Key::Tab,
        "Space" | " " => Key::Space,
        "ArrowUp" => Key::ArrowUp,
        "ArrowDown" => Key::ArrowDown,
        "ArrowLeft" => Key::ArrowLeft,
        "ArrowRight" => Key::ArrowRight,
        "Home" => Key::Home,
        "End" => Key::End,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        "Delete" => Key::Delete,
        "Insert" | "Help" => Key::Insert,
        "Minus" | "-" => Key::Minus,
        "Equal" | "=" => Key::Equal,
        "BracketLeft" | "[" => Key::BracketLeft,
        "BracketRight" | "]" => Key::BracketRight,
        "Backslash" | "\\" => Key::Backslash,
        "Semicolon" | ";" => Key::Semicolon,
        "Quote" | "'" => Key::Quote,
        "Comma" | "," => Key::Comma,
        "Period" | "." => Key::Period,
        "Slash" | "/" => Key::Slash,
        "Backquote" | "`" => Key::Backquote,
        "NumpadAdd" => Key::NumpadAdd,
        "NumpadClear" => Key::NumpadClear,
        "NumpadDecimal" => Key::NumpadDecimal,
        "NumpadDivide" => Key::NumpadDivide,
        "NumpadEnter" => Key::NumpadEnter,
        "NumpadEqual" => Key::NumpadEqual,
        "NumpadMultiply" => Key::NumpadMultiply,
        "NumpadSubtract" => Key::NumpadSubtract,
        "ShiftLeft" => Key::ShiftLeft,
        "ShiftRight" => Key::ShiftRight,
        "ControlLeft" => Key::ControlLeft,
        "ControlRight" => Key::ControlRight,
        "AltLeft" => Key::AltLeft,
        "AltRight" => Key::AltRight,
        "MetaLeft" => Key::MetaLeft,
        "MetaRight" => Key::MetaRight,
        "CapsLock" => Key::CapsLock,
        _ => Key::Unidentified,
    }
}

/// Capture terminal keystrokes without swallowing the application's
/// Command shortcuts, including the system menu's quit and copy.
pub(crate) fn capture() -> nsh_core::KeyCapture {
    use nsh_core::keymap::{Key as Stroke, Keystroke, Modifiers};

    let named = [
        Stroke::Enter,
        Stroke::Escape,
        Stroke::Tab,
        Stroke::Backspace,
        Stroke::Delete,
        Stroke::Insert,
        Stroke::Up,
        Stroke::Down,
        Stroke::Left,
        Stroke::Right,
        Stroke::Home,
        Stroke::End,
        Stroke::PageUp,
        Stroke::PageDown,
    ];
    let printable = "abcdefghijklmnopqrstuvwxyz0123456789 `-=[]\\;',./";
    let keys = printable
        .chars()
        .map(Stroke::Char)
        .chain(named)
        .chain((1..=24).map(Stroke::F));
    let strokes = keys.flat_map(|key| {
        (0..8).map(move |mask| Keystroke {
            key,
            modifiers: Modifiers {
                shift: mask & 1 != 0,
                ctrl: mask & 2 != 0,
                alt: mask & 4 != 0,
                cmd: false,
                alt_graph: false,
            },
        })
    });
    let commands = ["cmd+a", "cmd+c", "cmd+v"]
        .map(|key| Keystroke::parse_with(key, true).expect("a terminal shortcut"));
    nsh_core::KeyCapture::keys(strokes.chain(commands))
}
