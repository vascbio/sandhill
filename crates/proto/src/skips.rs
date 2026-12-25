//! How a test says that it was skipped, in the daemon, the app and the
//! link alike.
//!
//! A test that lacks what it needs (a package, a kernel, an agent...)
//! passes, or a computer without it could never be green. It says so here
//! and nowhere else: [`test`] when all of it was left out, [`part`] when
//! the rest ran, with one of the reasons below. A test that goes on after a
//! check that said [`test`] for it says [`went_on`]. Rust hides what a passing
//! test prints, so the line goes straight to the terminal, and to the file
//! `tools/test.sh` names, which says at the end of a run how many were
//! skipped, which and why. Only tests call this.

use std::cell::Cell;
use std::fmt::Display;
use std::io::Write;
use std::panic::Location;

/// The program that holds all big tests of a side (`tests/all.rs`), each named
/// by its file already: `plots::r_plots_show_up`. `tools/run_tests.py` leaves
/// this name out as well.
const JOINED: &str = "all";

/// The file that a run's skips are written to, a line each.
pub const FILE: &str = "SANDHILL_SKIPPED_TESTS";

thread_local! {
    /// Whether [`test`] was said and not yet taken back by [`went_on`].
    static LACKS: Cell<bool> = const { Cell::new(false) };
}

/// Says that the test running now checked nothing. The test then returns.
#[track_caller]
pub fn test(why: impl Display) {
    LACKS.set(true);
    say(None, &why.to_string(), Location::caller());
}

/// Says that the test running now left out `what` and checked the rest.
#[track_caller]
pub fn part(what: impl Display, why: impl Display) {
    say(Some(what.to_string()), &why.to_string(), Location::caller());
}

/// Says that the test running now went on after all, such as one that goes
/// through several Guides: what it said it lacks left out only a part. Says
/// nothing for a test that lacks nothing.
#[track_caller]
pub fn went_on() {
    // Each test has a thread of its own.
    if !LACKS.replace(false) {
        return;
    }
    let line = |name: &str| {
        (
            format!("{name} went on without it\n"),
            format!("ran\t{name}\t\t\n"),
        )
    };
    write(line(&running(Location::caller())));
}

/// No Jupyter kernel by this name or for this language, or by any of
/// "ark or ir".
pub fn kernel(name: impl Display) -> String {
    let names = name.to_string();
    let names: Vec<&str> = names.split(" or ").map(kernel_name).collect();
    format!("no {} kernel", names.join(" or "))
}

/// The one way to write a kernel or its language, so that a run's summary
/// has one line for it.
pub fn kernel_name(name: &str) -> &str {
    match name {
        "r" => "R",
        "python" => "Python",
        "Ark" => "ark",
        "IRkernel" => "ir",
        _ => name,
    }
}

/// No R at all.
pub fn r() -> String {
    "no R".into()
}

/// No R set aside for tests, which `SANDHILL_TEST_RSCRIPT` names.
pub fn test_r() -> String {
    "no test R (SANDHILL_TEST_RSCRIPT)".into()
}

/// R lacks these packages, or has them too old.
pub fn r_packages(names: impl Display) -> String {
    format!("R lacks {}", names.to_string().trim())
}

/// No Python for tests.
pub fn python() -> String {
    "no test Python (SANDHILL_TEST_PYTHON or tests/.venv)".into()
}

/// The test Python lacks these packages.
pub fn python_packages(names: impl Display) -> String {
    format!("the test Python lacks {}", names.to_string().trim())
}

/// A program that isn't installed, such as Quarto.
pub fn program(name: impl Display) -> String {
    format!("{name} is not installed")
}

/// The daemon that a screen test starts wasn't built first.
pub fn daemon() -> String {
    "sandhilld is not built (cargo build -p sandhill-daemon)".into()
}

/// A real agent, which a test starts only when `variable` names it.
pub fn agent(name: impl Display, variable: &str) -> String {
    format!("no {name} for tests ({variable})")
}

/// Files a test reads only from where `variable` says, such as PBMC3k.
pub fn data(name: impl Display, variable: &str) -> String {
    format!("no {name} here ({variable})")
}

/// What runs only when `variable` asks for it, such as a download.
pub fn asked(what: impl Display, variable: &str) -> String {
    format!("{what} only when asked ({variable})")
}

fn say(what: Option<String>, why: &str, at: &Location) {
    write(lines(&running(at), what.as_deref(), why));
}

/// The test running now.
fn running(at: &Location) -> String {
    name(
        std::env::current_exe().ok().as_deref(),
        std::thread::current().name(),
        at,
    )
}

/// Shows a line, and adds the other to the run's file.
fn write((shown, line): (String, String)) {
    // `eprintln!` would be hidden with a passing test's output.
    let _ = std::io::stderr().write_all(shown.as_bytes());
    if let Some(file) = std::env::var_os(FILE) {
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(file);
        // One write, so that lines of tests running together stay whole.
        let _ = file.and_then(|mut file| file.write_all(line.as_bytes()));
    }
}

/// `cell_map::figures::a_figure_from_seurat`: the test program without
/// cargo's hash, unless it is [`JOINED`], and the test, whose thread has its
/// name. Elsewhere, such as on a runtime's own thread, the line that called.
fn name(program: Option<&std::path::Path>, thread: Option<&str>, at: &Location) -> String {
    let stem = program
        .and_then(|p| p.file_stem()?.to_str())
        .unwrap_or("test");
    let program = match stem.rsplit_once('-') {
        Some((name, hash)) if hash.len() == 16 => name,
        _ => stem,
    };
    let test = thread.filter(|test| *test != "main" && !test.contains(['-', ' ']));
    let file = at.file().rsplit(['/', '\\']).next().unwrap_or_default();
    match test {
        Some(test) if program == JOINED => test.into(),
        Some(test) => format!("{program}::{test}"),
        None => format!("{program} ({file}:{})", at.line()),
    }
}

/// What a skip shows, and its line in the run's file: `all` or `part`, the
/// test, what was left out and why, with tabs between.
fn lines(name: &str, what: Option<&str>, why: &str) -> (String, String) {
    let one = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let (name, why) = (one(name), one(why));
    match what.map(one) {
        None => (
            format!("SKIPPED {name}: {why}\n"),
            format!("all\t{name}\t\t{why}\n"),
        ),
        Some(what) => (
            format!("SKIPPED in part {name}: {what}: {why}\n"),
            format!("part\t{name}\t{what}\t{why}\n"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn a_skip_names_its_program_and_test() {
        let at = Location::caller();
        let exe = std::path::Path::new("/t/deps/cell_map-d61747162cd3688c");
        let named = |thread| name(Some(exe), thread, at);
        assert_eq!(named(Some("figures::seurat")), "cell_map::figures::seurat");
        for elsewhere in [None, Some("main"), Some("tokio-rt-worker")] {
            let said = named(elsewhere);
            assert!(said.starts_with("cell_map (skips.rs:"), "{said}");
        }
        // The joined program's tests are named by their files.
        let all = std::path::Path::new("/t/deps/all-d61747162cd3688c");
        let named = |thread| name(Some(all), thread, at);
        assert_eq!(named(Some("cell_map::seurat")), "cell_map::seurat");
        assert!(named(None).starts_with("all (skips.rs:"));
        // A program of this name, not a hash.
        let own = std::path::Path::new("/t/my-tests");
        assert_eq!(name(Some(own), Some("a"), at), "my-tests::a");
    }

    #[test]
    fn a_kernel_is_written_one_way() {
        assert_eq!(kernel("r"), kernel("R"));
        assert_eq!(kernel("Ark or IRkernel"), "no ark or ir kernel");
        assert_eq!(kernel("python3"), "no python3 kernel");
    }

    proptest! {
        /// Whatever a kernel or R said, a skip is one line of four fields.
        #[test]
        fn a_skip_is_one_line_of_four_fields(
            name in "\\PC{0,12}[\t\n]?\\PC{0,12}",
            what in prop::option::of("[\\PC\t\r\n]{0,30}"),
            why in "[\\PC\t\r\n]{0,60}",
        ) {
            let (shown, line) = lines(&name, what.as_deref(), &why);
            prop_assert_eq!(shown.matches('\n').count(), 1);
            prop_assert!(shown.starts_with("SKIPPED ") && shown.ends_with('\n'));
            let fields: Vec<&str> = line.trim_end_matches('\n').split('\t').collect();
            prop_assert_eq!(fields.len(), 4);
            prop_assert_eq!(fields[0], if what.is_some() { "part" } else { "all" });
            prop_assert_eq!(line.matches('\n').count(), 1);
            let words = |text: &str| text.split_whitespace().map(String::from).collect::<Vec<_>>();
            prop_assert_eq!(words(fields[3]), words(&why));
            prop_assert_eq!(words(fields[2]), words(what.as_deref().unwrap_or("")));
        }
    }
}
