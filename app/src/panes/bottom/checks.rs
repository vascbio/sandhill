//! Commands for the app-owned window checks. They use the same pane actions
//! as clicks and never send input to another app.

use super::Tab;
use crate::workbench::Workbench;

pub(crate) fn run(
    wb: &Workbench,
    command: &str,
    arg: &str,
) -> Option<Result<Option<String>, String>> {
    let bottom = &wb.bottom;
    let console = &bottom.console;
    let terminals = &bottom.terminals;
    let jobs = &bottom.jobs;
    let grid = || {
        match bottom.tab.get_untracked() {
            Tab::Terminal => terminals.active_api(),
            Tab::Jobs => jobs.active_api(),
            Tab::Console => None,
        }
        .ok_or_else(|| "No terminal grid is showing.".to_string())
    };
    Some((|| {
        match command {
            "bottom" => bottom.choose(
                wb,
                match arg {
                    "console" => Tab::Console,
                    "terminal" => Tab::Terminal,
                    "jobs" => Tab::Jobs,
                    _ => return Err(format!("Unknown bottom pane {arg:?}.")),
                },
            ),
            "console-start" => console.start(wb, arg.to_string()),
            "console-run" => console.submit(wb, arg.to_string()),
            // Enter at the prompt, as the key: finished code runs, unfinished
            // code gets a `+` line.
            "console-enter" => console.enter(wb),
            "console-history" => console.recall(arg != "newer"),
            // Text put in at the input's caret (`\n` a new line), and Tab
            // there (the completion list and its documentation at once).
            "console-type" => super::console::check_type(wb, arg)?,
            "console-tab" => super::console::tab_key(wb),
            "console-stop" => console.stop(wb, false),
            // The transcript scrolled to Y points from its top.
            "console-scroll" => {
                console.check_scroll(arg.parse().map_err(|_| "Expected a number of points.")?)
            }
            // The draft, and whether the prompt has the keyboard.
            "console-draft" => return Ok(Some(console.check_draft())),
            // The kernel picker's list, opened or closed.
            "console-picker" => console.popup.update(|o| *o = !*o),
            "terminal-new" => terminals.start(wb),
            "terminal-pick" => terminals.pick(arg.parse().map_err(|_| "Expected a tab number.")?),
            // The shown terminal closed, as its × does; the folded tabs'
            // list opened or closed; and what the bar shows of them.
            "terminal-close" => {
                let id = terminals.active_id().ok_or("No terminal is showing.")?;
                terminals.close(wb, id);
            }
            "terminal-list" => terminals.toggle_list(),
            "terminal-bar" => return Ok(Some(terminals.check_bar())),
            "terminal-run" => grid()?.send_keys(format!("{arg}\r")),
            "terminal-keys" => grid()?.send_keys(arg.replace(r"\e", "\x1b")),
            "terminal-scroll" => {
                grid()?.scroll_lines(arg.parse().map_err(|_| "Expected a number of lines.")?)
            }
            "terminal-select" => {
                let coords = arg
                    .split_whitespace()
                    .map(str::parse)
                    .collect::<Result<Vec<f64>, _>>()
                    .map_err(|_| "Expected start and end coordinates.")?;
                let [x1, y1, x2, y2]: [f64; 4] = coords
                    .try_into()
                    .map_err(|_| "Expected start and end coordinates.")?;
                grid()?.check_drag((x1, y1), (x2, y2));
            }
            "terminal-link" => {
                let (x, y) = arg.split_once(' ').ok_or("Expected grid coordinates.")?;
                grid()?.check_link(
                    x.parse().map_err(|_| "Expected a column.")?,
                    y.parse().map_err(|_| "Expected a row.")?,
                );
            }
            "terminal-selection" => {
                return Ok(Some(format!("selection: {:?}", grid()?.selected_text())));
            }
            "terminal-screen" => return Ok(Some(format!("screen: {:?}", grid()?.viewport_text()))),
            "job-start" => jobs.start_command(wb, arg),
            "job-latest" => jobs.pick_latest(wb),
            _ => return Err(String::new()),
        }
        Ok(None)
    })())
    .filter(|result| !matches!(result, Err(err) if err.is_empty()))
}
