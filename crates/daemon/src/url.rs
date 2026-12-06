//! URL encoding rules shared by the daemon and app.

use std::borrow::Cow;
use std::path::Path;

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, percent_encode};

pub(crate) const URL_COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');
/// Leave slashes and unreserved characters in URL paths.
pub const URL_PATH: &AsciiSet = &URL_COMPONENT.remove(b'/');

pub(crate) fn encode_path(path: &Path) -> String {
    percent_encode(path.as_os_str().as_encoded_bytes(), URL_PATH).to_string()
}

pub(crate) fn file_url(path: &Path) -> String {
    format!("file://{}", encode_path(path))
}

/// Some callers reject stray percent signs before decoding.
pub fn valid_escapes(text: &str) -> bool {
    text.as_bytes()
        .split(|&byte| byte == b'%')
        .skip(1)
        .all(|part| {
            part.first_chunk::<2>()
                .is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit))
        })
}

/// The old hex parser accepts a leading plus, so "%+A" means "%0A".
pub fn legacy_escapes(text: &str) -> Cow<'_, str> {
    let mut escapes = Cow::Borrowed(text);
    for (at, _) in text.match_indices("%+") {
        if text
            .as_bytes()
            .get(at + 2)
            .is_some_and(u8::is_ascii_hexdigit)
        {
            escapes.to_mut().replace_range(at + 1..at + 2, "0");
        }
    }
    escapes
}

/// Reject broken escapes and invalid UTF-8, while accepting the old plus form.
pub fn decode_legacy_strict(text: &str) -> Option<String> {
    let text = legacy_escapes(text);
    if !valid_escapes(&text) {
        return None;
    }
    Some(percent_decode_str(&text).decode_utf8().ok()?.into_owned())
}

/// Keep broken escapes and replace invalid decoded UTF-8.
pub fn decode_legacy_lossy(text: &str) -> String {
    percent_decode_str(&legacy_escapes(text))
        .decode_utf8_lossy()
        .into_owned()
}

/// Rules the property tests try (`docs/design/property-tests-plan.md`,
/// sections 3.1 and 3.8), each one function that asserts it. Kani proved
/// them for short texts until 2026-12-06, when its proofs were removed:
/// even texts of 2 to 5 bytes ran out of time, because the rules are the
/// heavy parts themselves (percent-encoding's formatting, UTF-8 decoding
/// with replacement, searching for "%+").
#[cfg(test)]
mod rules {
    use super::*;

    /// Checking and decoding any text never crashes, and when strict
    /// decoding succeeds, the lenient one reads the same.
    pub(super) fn decoding_never_crashes(text: &str) {
        let _ = valid_escapes(text);
        let strict = decode_legacy_strict(text);
        let lossy = decode_legacy_lossy(text);
        if let Some(strict) = strict {
            assert_eq!(lossy, strict);
        }
    }

    /// The old hex reader took a plus sign, so `%+A` still reads as `%0A`,
    /// whatever surrounds it. `digit` is a hex digit.
    pub(super) fn plus_form_still_reads(before: &str, digit: u8, after: &str) {
        let with = |sign: &str| {
            let mut text = String::from(before);
            text.push('%');
            text.push_str(sign);
            text.push(char::from(digit));
            text.push_str(after);
            text
        };
        let (plus, zero) = (with("+"), with("0"));
        assert_eq!(decode_legacy_strict(&plus), decode_legacy_strict(&zero));
        assert_eq!(decode_legacy_lossy(&plus), decode_legacy_lossy(&zero));
    }

    /// Encoding a path for a URL and decoding it strictly gives the path
    /// back. The paths here are UTF-8 text; strict decoding refuses other
    /// bytes, which a path on Linux can hold.
    pub(super) fn encoded_path_reads_back(path: &str) {
        let encoded = encode_path(Path::new(path));
        assert!(valid_escapes(&encoded));
        assert_eq!(decode_legacy_strict(&encoded).as_deref(), Some(path));
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use proptest::prelude::*;

        /// Text with many percent signs, plus signs and hex digits.
        fn text() -> impl Strategy<Value = String> {
            prop::collection::vec(
                prop_oneof![
                    3 => prop::sample::select(vec!['%', '+', '0', 'a', 'F', 'g', '/']),
                    1 => prop::sample::select(vec![' ', 'é', '🧬', '\u{0}', 'T', 'P', '5', '3']),
                ],
                0..24,
            )
            .prop_map(|c| c.into_iter().collect())
        }

        proptest! {
            #[test]
            fn checking_and_decoding_never_crash(text in text()) {
                decoding_never_crashes(&text);
            }

            #[test]
            fn the_old_plus_form_still_reads(
                before in text(),
                digit in prop::sample::select(b"0123456789abcdefABCDEF".to_vec()),
                after in text(),
            ) {
                plus_form_still_reads(&before, digit, &after);
            }

            #[test]
            fn strict_decoding_of_an_encoded_path_gives_it_back(
                path in prop_oneof![text(), any::<String>()],
            ) {
                encoded_path_reads_back(&path);
            }
        }
    }
}
