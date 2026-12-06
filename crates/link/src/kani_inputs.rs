//! Inputs for Kani's proofs (`docs/design/property-tests-plan.md`,
//! section 3.8): texts made of symbolic bytes, so that a proof covers every
//! text up to a size while Kani still knows each text's length. Kani
//! unrolls a loop over a text of unknown length to the proof's whole
//! unwind limit, the standard library's loops included; that is what made
//! the first proofs too big to finish. Only Kani's compiler builds this
//! module.
//!
//! The starts are cut with `get`, never `[..len]`: a cut that can fail
//! brings in the standard library's work for its panic message, which is
//! big for Kani and never needed here.

/// Every UTF-8 text of up to `N` bytes, one length at a time, so that each
/// `check` sees a text whose length Kani knows. Every shorter text is the
/// start of some valid `N`-byte text, so the starts of one symbolic text
/// cover them all.
pub(crate) fn every_text<const N: usize>(mut check: impl FnMut(&str)) {
    let bytes: [u8; N] = kani::any();
    if let Ok(text) = std::str::from_utf8(&bytes) {
        for len in 0..=N {
            if let Some(start) = text.get(..len) {
                check(start);
            }
        }
    }
}

/// Every ASCII text of up to `N` characters, one length at a time, as
/// `every_text` does for UTF-8.
pub(crate) fn every_ascii_text<const N: usize>(mut check: impl FnMut(&str)) {
    ascii_text::<N>(|text| {
        for len in 0..=N {
            if let Some(start) = text.get(..len) {
                check(start);
            }
        }
    });
}

/// Any ASCII text of exactly `N` characters: checking UTF-8 on dozens of
/// unknown bytes would cost more than the rules it feeds.
pub(crate) fn ascii_text<const N: usize>(check: impl FnOnce(&str)) {
    let bytes: [u8; N] = kani::any::<[u8; N]>().map(|byte| byte & 0x7f);
    // SAFETY: every byte is below 0x80, so the bytes are ASCII, which is
    // valid UTF-8.
    check(unsafe { std::str::from_utf8_unchecked(&bytes) });
}
