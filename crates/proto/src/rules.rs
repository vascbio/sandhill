//! Rules Kani proves for every short input, and the property tests try for
//! longer ones (`docs/design/property-tests-plan.md`, section 3.8). Each
//! rule is one function that asserts it, so both check the same thing:
//! - checksum hex (section 3.1): [`hex_reads_back`];
//! - shell quoting (section 3.5): [`quoted_word_reads_back`].
//!
//! Kani runs only in GitHub's Deep checks; normal builds leave out the
//! `proofs` module, and `cargo test` runs the property tests.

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
    assert_eq!(read_as_sh(&shell_quote(word)).as_deref(), Some(word));
}

/// The one word a POSIX shell reads from `text`, if it is made only of
/// single-quoted parts (everything kept up to the next quote) and
/// backslashes outside them (the next character kept); otherwise `None`.
/// The property test checks this against a real `/bin/sh`.
fn read_as_sh(text: &str) -> Option<String> {
    let mut word = String::new();
    let mut quoted = false;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match (quoted, c) {
            (_, '\'') => quoted = !quoted,
            (true, c) => word.push(c),
            // A backslash before a line break joins lines instead.
            (false, '\\') => match chars.next()? {
                '\n' => return None,
                c => word.push(c),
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
        }

        /// The word reads back through the reader Kani's proof uses, and
        /// through a real `/bin/sh`, which checks that reader too.
        #[test]
        fn a_word_quoted_for_the_shell_reads_back_as_that_word(word in word()) {
            quoted_word_reads_back(&word);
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

/// Kani's proofs: every input up to the size in each one's comment.
#[cfg(kani)]
mod proofs {
    use super::*;

    /// Every run of up to 8 bytes.
    #[kani::proof]
    #[kani::unwind(10)]
    fn a_checksums_hex_has_two_lowercase_digits_per_byte_and_reads_back() {
        let bytes: Vec<u8> = kani::bounded_any::<Vec<u8>, 8>();
        hex_reads_back(&bytes);
    }

    /// Every word of up to 6 bytes of UTF-8; quoted, it is at most 26.
    #[kani::proof]
    #[kani::unwind(28)]
    fn a_word_quoted_for_the_shell_reads_back_as_that_word() {
        let word: String = kani::bounded_any::<String, 6>();
        quoted_word_reads_back(&word);
    }
}
