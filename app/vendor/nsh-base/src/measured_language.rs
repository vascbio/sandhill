//! Sandhill: the language of a text that the editor measures (`SANDHILL.md`).
//!
//! nsh-core's `measure_text` measures a text without a language. The Mac then
//! goes by the user's list of languages and, where Chinese is among them, puts
//! full-width marks closer together than it draws them in the editor's rows,
//! which are in the app's language. While the editor measures, the text engine
//! (Sandhill's copy of nsh-platform-macos) takes the language from here.

use std::cell::Cell;

use nsh_core::platform::Locale;

thread_local! {
    static LANGUAGE: Cell<Option<Locale>> = const { Cell::new(None) };
}

/// The language of a text that is measured now and names none itself.
#[doc(hidden)]
pub fn measured_language() -> Option<Locale> {
    LANGUAGE.get()
}

/// What `measure` gives, the texts it measures being in `language`.
#[cfg(feature = "editor")]
pub(crate) fn measured_in<T>(language: Locale, measure: impl FnOnce() -> T) -> T {
    struct Before(Option<Locale>);
    impl Drop for Before {
        fn drop(&mut self) {
            LANGUAGE.set(self.0);
        }
    }
    let _before = Before(LANGUAGE.replace(Some(language)));
    measure()
}
