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
