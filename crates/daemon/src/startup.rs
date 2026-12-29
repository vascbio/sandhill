//! The code a new session runs, out of sight, before anything else:
//! Sandhill's `View` and `%view` (see `view`), in R every character whatever
//! language the computer sets and a viewer for web pages (see `viewer`),
//! keeping the plots IRkernel and Python show so they can be drawn again at
//! another size (see `redraw`), IRkernel's dropping of what waits behind an
//! error and its way with an interrupt, Ark's with one too, Python's debugger
//! and orderly ipykernel shutdown, and moving R from the project folder to the
//! session's working directory.

use std::path::Path;

use crate::{redraw, view, viewer};

pub fn code(language: &str, chdir: Option<&Path>) -> Option<String> {
    match crate::cells::normalize_language(language).as_str() {
        "r" => {
            let (view, viewer, keep) = (view::R, viewer::R, redraw::R_KEEP);
            let start =
                format!("{R_CHARACTERS}\n{view}\n{viewer}\n{keep}\n{R_DROP}\n{R_INTERRUPT}");
            // Last: nothing that comes after it is lost if it fails.
            Some(match chdir {
                Some(dir) => format!(
                    "{start}\nsetwd({})\n{R_STOP}",
                    r_ascii(&dir.to_string_lossy())
                ),
                None => format!("{start}\n{R_STOP}"),
            })
        }
        "python" => Some(format!(
            "{}\n{}\n{PYTHON_BREAKPOINT}\n{PYTHON_SHUTDOWN}",
            view::PYTHON,
            redraw::PYTHON_KEEP
        )),
        _ => None,
    }
}

/// `text` as an R string that R reads right whatever its characters are: it
/// reads all of the start's code before it runs [`R_CHARACTERS`].
fn r_ascii(text: &str) -> String {
    // A JSON string is also an R string literal.
    let json = serde_json::to_string(text).unwrap_or_default();
    let mut out = String::with_capacity(json.len());
    for c in json.chars() {
        match u32::from(c) {
            n if n < 0x80 => out.push(c),
            n if n < 0x1_0000 => out.push_str(&format!("\\u{n:04x}")),
            n => out.push_str(&format!("\\U{n:08x}")),
        }
    }
    out
}

/// On a server that sets no language R knows the English characters alone:
/// IRkernel took a curly quote for the end of a string, so none of the
/// Guides' code ran, and Ark wrote `<U+00F7>` for ÷. Only what a character
/// is changes: sorting and the rest stay as they were.
pub(crate) const R_CHARACTERS: &str = r#"tryCatch(local({
  if (isTRUE(l10n_info()[["UTF-8"]])) return(invisible())
  for (utf8 in c("C.UTF-8", "en_US.UTF-8")) {
    if (nzchar(suppressWarnings(Sys.setlocale("LC_CTYPE", utf8)))) break
  }
}), error = function(e) invisible())"#;

/// After any error IRkernel drops all that waits behind it, whatever the
/// request's `stop_on_error` says. With this it heeds it, as ipykernel does
/// (Ark drops nothing): an error in one of Sandhill's own reads, which are
/// sent with `stop_on_error` false, leaves the user's code and the other
/// reads waiting, and one in the user's code drops them as before.
const R_DROP: &str = r#"if (isNamespaceLoaded("IRkernel")) tryCatch(local({
  .kernel <- environment(getOption("jupyter.base_display_func"))
  .self <- get0(".self", envir = .kernel, inherits = FALSE)
  if (!inherits(.self, "Executor")) return(invisible())
  .drop <- .self$abort_queued_messages
  if (isTRUE(attr(.drop, "sandhill"))) return(invisible())
  drop <- function() if (!identical(.self$current_request$content$stop_on_error, FALSE)) .drop()
  attr(drop, "sandhill") <- TRUE
  assign("abort_queued_messages", drop, envir = .kernel)
  invisible()
}), error = function(e) invisible())"#;

/// IRkernel heeds an interrupt in the code it runs and while it waits for
/// some. Any other ended R itself: one that came before the code, or after
/// it, while the last figure was drawn. With this such an interrupt waits
/// for the code, which it then stops, and one that comes after the code is
/// dropped. The first `evaluate` of a run is IRkernel's own, without
/// `envir`; both have as many calls around them, as it counts them to leave
/// its own out of an error's traceback.
const R_INTERRUPT: &str = r#"if (isNamespaceLoaded("IRkernel")) tryCatch(local({
  .executor <- environment(getOption("jupyter.base_display_func"))
  .kernel <- environment(.executor$send_response)
  .shell <- .kernel$handle_shell
  .evaluate <- get("evaluate", envir = .executor)
  if (isTRUE(attr(.shell, "sandhill"))) return(invisible())
  suspendInterrupts(NULL)
  shell <- function() suspendInterrupts({
    .shell()
    tryCatch(allowInterrupts(Sys.sleep(0)), interrupt = function(e) NULL)
  })
  attr(shell, "sandhill") <- TRUE
  evaluate <- function(..., envir) {
    if (missing(envir)) suspendInterrupts(.evaluate(...))
    else allowInterrupts(.evaluate(..., envir = envir))
  }
  assign("evaluate", evaluate, envir = .executor)
  assign("handle_shell", shell, envir = .kernel)
  invisible()
}), error = function(e) invisible())"#;

/// Ark runs its code line by line, and an interrupt ended only the line that
/// ran: it went on with the next ones and said "ok" of the run. After an error
/// that it has noted it leaves the rest out, so an interrupt that nothing in
/// the code takes is noted as one. A line that never looks for an interrupt
/// (`solve()`) left it to the next lines, which ran, or lost it: R now looks
/// after each line. R sets such a handler only where no other is on, so there
/// is no `tryCatch` around it.
///
/// R runs a task callback without global handlers (R_tryEval). It can take
/// a pending interrupt even on entry to `look`, before suspendInterrupts.
/// The interrupt option still runs there. Tell Ark now, then check once
/// after R has removed the interrupted callback and put it back if lost.
const R_STOP: &str = r#"if (exists(".ps.errors.globalErrorHandler")) local({
  .note <- get0(".ps.Call", environment(.ps.errors.globalErrorHandler), mode = "function")
  if (is.null(.note) || !exists("globalCallingHandlers", baseenv())) return(invisible())
  stopped <- function(e) .note("ps_record_error", "Stopped", character())
  globalCallingHandlers(interrupt = stopped)
  look <- function(...) suspendInterrupts({
    tryCatch(allowInterrupts(Sys.sleep(0)), interrupt = stopped)
    TRUE
  })
  previous <- getOption("interrupt")
  options(interrupt = function() {
    stopped(NULL)
    addTaskCallback(function(...) {
      if (!"sandhill" %in% getTaskCallbackNames())
        addTaskCallback(look, name = "sandhill")
      FALSE
    })
    if (is.function(previous)) previous()
  })
  invisible(addTaskCallback(look, name = "sandhill"))
})"#;

/// ipykernel 6+ hands `breakpoint()` to debugpy, which does nothing unless a
/// visual debugger is attached, and Sandhill has none: Python's own hook
/// stops in pdb, answered in the Console (and still follows
/// `PYTHONBREAKPOINT`).
const PYTHON_BREAKPOINT: &str =
    "__import__('sys').breakpointhook = __import__('sys').__breakpointhook__";

const PYTHON_SHUTDOWN: &str = include_str!("../assets/python_shutdown.py");

#[cfg(test)]
mod tests {
    #[test]
    fn r_and_python_sessions_get_code_at_start() {
        let r = super::code("R", None).unwrap();
        assert!(r.contains("tools:sandhill") && r.contains("shiny.launch.browser"));
        assert!(r.contains(".sandhill_plots") && r.contains("abort_queued_messages"));
        assert!(r.contains("handle_shell") && r.contains("ps_record_error"));
        let python = super::code("python3", None).unwrap();
        assert!(python.contains("%view") && python.contains("_sandhill_figures"));
        assert!(super::code("julia", None).is_none());
    }

    #[test]
    fn r_started_in_the_project_moves_to_the_session_folder() {
        let dir = std::path::Path::new("/data/my \"lab\"/analysis");
        let code = super::code("R", Some(dir)).unwrap();
        let moves = format!("\nsetwd({})\n", r#""/data/my \"lab\"/analysis""#);
        assert!(code.contains(&moves), "{code}");
    }

    proptest::proptest! {
        /// R's own reading of the string gives the text back.
        #[test]
        fn any_folder_is_named_in_ascii(text in "[ -~“”÷对照😀é\n]{0,40}|\\PC{0,40}") {
            let written = super::r_ascii(&text);
            proptest::prop_assert!(written.is_ascii(), "{}", written);
            let mut read = String::new();
            let mut left = written[1..written.len() - 1].chars();
            while let Some(c) = left.next() {
                proptest::prop_assert!(c != '"', "an unescaped quote in {}", written);
                let digits = match (c, (c == '\\').then(|| left.next().unwrap())) {
                    (_, Some('u')) => 4,
                    (_, Some('U')) => 8,
                    (_, Some('n')) => {
                        read.push('\n');
                        continue;
                    }
                    (c, escaped) => {
                        read.push(escaped.unwrap_or(c));
                        continue;
                    }
                };
                let code: String = left.by_ref().take(digits).collect();
                let code = u32::from_str_radix(&code, 16).unwrap();
                read.push(char::from_u32(code).unwrap());
            }
            proptest::prop_assert_eq!(read, text);
        }
    }
}
