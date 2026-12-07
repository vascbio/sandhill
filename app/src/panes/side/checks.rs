//! Scripted project-pane actions for SANDHILL_CHECKS.

use crate::workbench::Workbench;

pub(crate) fn run(
    wb: &Workbench,
    command: &str,
    value: &str,
) -> Option<Result<Option<String>, String>> {
    Some((|| {
        let side = &wb.side;
        match command {
            // The newest plot of the Console's kernel, in the plot window.
            "plot-open" => {
                let (session, _) = wb.bottom.console.kernel().ok_or("No active kernel.")?;
                wb.plot_window.open_newest(wb, &session);
            }
            "plot-write" => wb.plot_window.check_save(wb),
            // The Save's format and size, as typed: `pdf 3.5 2.6 300`
            // (inches and dpi; a Guide figure's copy for a paper).
            "plot-export" => {
                let parts: Vec<&str> = value.split_whitespace().collect();
                let [format, width, height, dpi] = parts[..] else {
                    return Err("plot-export FORMAT WIDTH HEIGHT DPI".into());
                };
                wb.plot_window.check_export(wb, format, width, height, dpi);
            }
            // The plot window's Previous or Next.
            "plot-step" => wb.plot_window.check_step(wb, value == "next"),
            "plot-close" => wb.plot_window.close(),
            // Where the plot window's plot is among its session's: "3 of 12".
            "plot-place" => return Ok(Some(wb.plot_window.check_place())),
            "data-open" => {
                let (session, language) = wb.bottom.console.kernel().ok_or("No active kernel.")?;
                super::data::open_from_code(wb, &session, &language, value);
            }
            "data-row" => side
                .data
                .check_row(value.parse().map_err(|_| "Expected a row number.")?),
            "data-pin" => side
                .data
                .check_pin(wb, value.parse().map_err(|_| "Expected a column number.")?),
            "data-pop-out" => side.data.check_pop_out(wb)?,
            "data-select" => side.data.check_select(value)?,
            "data-copy" => return side.data.check_copy(wb, value == "names").map(Some),
            "data-fold" => side
                .data
                .check_fold(wb, value.parse().map_err(|_| "Expected a column number.")?)?,
            "data-summary" => {
                let column = value.parse().map_err(|_| "Expected a column number.")?;
                return side.data.check_summary(column).map(Some);
            }
            // A Help page, as F1 or a search result opens it.
            "help-topic" => side.help.ask(
                wb,
                super::help::HelpRequest {
                    topic: value.to_string(),
                    package: None,
                    search: false,
                },
            ),
            "data-close" => {
                side.data.close_active();
            }
            _ => return Err(String::new()),
        }
        Ok(None)
    })())
    .filter(|result| !matches!(result, Err(err) if err.is_empty()))
}
