//! Rules the property tests try (`docs/design/property-tests-plan.md`,
//! section 3.8), each one function that asserts it:
//! - checksum hex (section 3.1): [`hex_reads_back`];
//! - shell quoting (section 3.5): [`quoted_word_reads_back`].
//!
//! Kani's proofs of them, for short inputs, were removed on 2026-12-06:
//! even runs of up to 4 bytes and words of up to 3 ran out of memory.

use crate::{hex, shell_quote};

/// A checksum's hex has two lowercase digits per byte, and reads back.
pub(crate) fn hex_reads_back(bytes: &[u8]) {
    let text = hex(bytes);
    assert_eq!(text.len(), bytes.len() * 2);
    for (pair, &byte) in text.as_bytes().chunks(2).zip(bytes) {
        assert!(pair.iter().all(|d| matches!(d, b'0'..=b'9' | b'a'..=b'f')));
        let digits = std::str::from_utf8(pair).unwrap();
        assert_eq!(u8::from_str_radix(digits, 16), Ok(byte));
    }
}

/// A word quoted for the shell reads back as exactly that word.
pub(crate) fn quoted_word_reads_back(word: &str) {
    assert_eq!(
        read_as_sh(&shell_quote(word)).as_deref(),
        Some(word.as_bytes())
    );
}

/// The one word a POSIX shell reads from `text`, if it is made only of
/// single-quoted parts (everything kept up to the next quote) and
/// backslashes outside them (the next byte kept); otherwise `None`. It
/// reads bytes: quotes, backslashes and line breaks are single bytes that
/// are never part of a longer UTF-8 character. The property test checks
/// this against a real `/bin/sh`.
fn read_as_sh(text: &str) -> Option<Vec<u8>> {
    let mut word = Vec::new();
    let mut quoted = false;
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        match (quoted, byte) {
            (_, b'\'') => quoted = !quoted,
            (true, byte) => word.push(byte),
            // A backslash before a line break joins lines instead.
            (false, b'\\') => match bytes.next()? {
                b'\n' => return None,
                byte => word.push(byte),
            },
            (false, _) => return None,
        }
    }
    (!quoted).then_some(word)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// Characters a word can hold, those shells treat specially among them.
    fn word() -> impl Strategy<Value = String> {
        prop::collection::vec(
            prop_oneof![
                3 => prop::sample::select(vec!['a', 'T', 'P', '5', '3', '_', '-', '.', '/']),
                2 => prop::sample::select(vec![
                    ' ', ';', '&', '|', '*', '?', '#', '~', '%', '(', ')', '<', '>', '{', '}',
                    '[', ']', '=', ':', ',', '^', '@', 'µ', 'é', '🧬',
                ]),
                2 => prop::sample::select(vec!['\'', '"', '$', '`', '\\', '!', '\n', '\t']),
            ],
            0..24,
        )
        .prop_map(|chars| chars.into_iter().collect())
    }

    proptest! {
        #[test]
        fn a_checksums_hex_has_two_lowercase_digits_per_byte_and_reads_back(
            bytes in prop::collection::vec(any::<u8>(), 0..80),
        ) {
            hex_reads_back(&bytes);
            // As Rust's formatting writes it, which `hex` used before.
            let formatted: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
            prop_assert_eq!(hex(&bytes), formatted);
        }

        /// The word reads back through the rule's reader, and through a
        /// real `/bin/sh`, which checks that reader too.
        #[test]
        fn a_word_quoted_for_the_shell_reads_back_as_that_word(word in word()) {
            quoted_word_reads_back(&word);
            // As `format!` and `replace` wrote it before.
            prop_assert_eq!(shell_quote(&word), format!("'{}'", word.replace('\'', r"'\''")));
            let output = std::process::Command::new("/bin/sh")
                .arg("-c")
                .arg(format!("printf %s {}", shell_quote(&word)))
                .output()
                .unwrap();
            prop_assert!(output.status.success(), "{:?}", output);
            prop_assert_eq!(String::from_utf8_lossy(&output.stdout), word);
        }
    }
}
