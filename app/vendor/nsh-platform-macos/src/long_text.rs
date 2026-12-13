//! Sandhill's addition (see `SANDHILL.md`): the whole text of a long
//! output that is drawn as a virtual list of pieces.
//!
//! A selection across a selectable view copies the texts that have views
//! ([`crate::selectable_view`]). A virtual list makes views only for the
//! rows near the screen and keeps those at the selection's ends, so a
//! selection reaching past them copied its two ends and whatever lay
//! between them on screen, and Select All copied the rows on screen.
//!
//! The app registers the whole text here with where each piece starts
//! ([`register`]) and gives each piece's text the test id [`piece_id`]. A
//! copy whose two ends are pieces of the same text then takes everything
//! between them from the registered text, with or without views.
//!
//! Its tests are Sandhill's (`app/src/long_output.rs`): this copy's own
//! tests are not run.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

struct LongText {
    text: Arc<str>,
    /// Each piece's first byte, and the text's length last. The line end
    /// between two pieces belongs to neither.
    starts: Vec<usize>,
}

/// The registered texts. A panic elsewhere while they were held must not
/// end copying for good, so a poisoned lock is used as it is.
fn texts() -> std::sync::MutexGuard<'static, HashMap<u64, LongText>> {
    static TEXTS: OnceLock<Mutex<HashMap<u64, LongText>>> = OnceLock::new();
    TEXTS
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Keeps `text` for copies until [`forget`]: `starts` holds each piece's
/// first byte and the text's length last. Returns its number.
pub fn register(text: Arc<str>, starts: Vec<usize>) -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    texts().insert(id, LongText { text, starts });
    id
}

/// Lets go of text `id` (its views are gone).
pub fn forget(id: u64) {
    texts().remove(&id);
}

const PREFIX: &str = "long-text:";

/// The test id of the view showing piece `piece` of text `id`.
pub fn piece_id(id: u64, piece: usize) -> String {
    format!("{PREFIX}{id}:{piece}")
}

/// The text and the piece a view with test id `test_id` shows.
pub(crate) fn piece_of(test_id: &str) -> Option<(u64, usize)> {
    let (id, piece) = test_id.strip_prefix(PREFIX)?.split_once(':')?;
    Some((id.parse().ok()?, piece.parse().ok()?))
}

/// Byte `offset` (UTF-16 units into piece `piece`) of the text; a piece
/// past the last is the text's end.
fn byte_at(long: &LongText, piece: usize, offset: u32) -> Option<usize> {
    if piece >= long.starts.len().saturating_sub(1) {
        return Some(long.text.len());
    }
    let start = *long.starts.get(piece)?;
    let end = *long.starts.get(piece + 1)?;
    let mut units = 0u32;
    for (at, c) in long.text[start..end].char_indices() {
        if units >= offset {
            return Some(start + at);
        }
        units += c.len_utf16() as u32;
    }
    // Past the piece's last character: before the line end that parts it
    // from the next piece.
    let text = &long.text[start..end];
    Some(start + text.strip_suffix('\n').unwrap_or(text).len())
}

/// The text between two places in text `id`, each a piece and a UTF-16
/// offset in it, in either order. `None` if the text was forgotten.
pub fn between(id: u64, a: (usize, u32), b: (usize, u32)) -> Option<String> {
    let texts = texts();
    let long = texts.get(&id)?;
    let (a, b) = (byte_at(long, a.0, a.1)?, byte_at(long, b.0, b.1)?);
    Some(long.text[a.min(b)..a.max(b)].to_string())
}

/// All of text `id`.
pub fn whole(id: u64) -> Option<String> {
    Some(texts().get(&id)?.text.to_string())
}
