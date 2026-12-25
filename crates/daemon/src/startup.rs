//! The code a new session runs, out of sight, before anything else:
//! Sandhill's `View` and `%view` (see `view`), in R a viewer for web pages
//! (see `viewer`), keeping the plots IRkernel and Python show so they can be
//! drawn again at another size (see `redraw`), IRkernel's dropping of what
//! waits behind an error, Python's debugger and orderly ipykernel shutdown,
//! and moving R from the project folder to the session's working directory.

use std::path::Path;

use crate::{redraw, view, viewer};

pub fn code(language: &str, chdir: Option<&Path>) -> Option<String> {
    match crate::cells::normalize_language(language).as_str() {
        "r" => Some(match chdir {
            // A JSON string is also an R string literal.
            Some(dir) => format!(
                "{}\n{}\n{}\n{R_DROP}\nsetwd({})",
                view::R,
                viewer::R,
                redraw::R_KEEP,
                serde_json::to_string(&dir.to_string_lossy()).unwrap_or_default()
            ),
            None => format!("{}\n{}\n{}\n{R_DROP}", view::R, viewer::R, redraw::R_KEEP),
        }),
        "python" => Some(format!(
            "{}\n{}\n{PYTHON_BREAKPOINT}\n{PYTHON_SHUTDOWN}",
            view::PYTHON,
            redraw::PYTHON_KEEP
        )),
        _ => None,
    }
}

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
        let python = super::code("python3", None).unwrap();
        assert!(python.contains("%view") && python.contains("_sandhill_figures"));
        assert!(super::code("julia", None).is_none());
    }

    #[test]
    fn r_started_in_the_project_moves_to_the_session_folder() {
        let dir = std::path::Path::new("/data/my \"lab\"/analysis");
        let code = super::code("R", Some(dir)).unwrap();
        assert!(
            code.ends_with(r#"setwd("/data/my \"lab\"/analysis")"#),
            "{code}"
        );
    }
}
