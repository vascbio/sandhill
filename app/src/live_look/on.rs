//! Follows the copy of the look in `app/target/live-look/edit`. The code
//! compiled in place of `look.rs` is made from it by `tools/live-look`: a
//! number in a function asks [`value`], and a named value is [`set`] again.

use std::cell::RefCell;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use nsh_core::prelude::*;

use crate::look::{LIVE_LOOK_FILES, LIVE_LOOK_NUMBERS, LIVE_LOOK_STAMP, live_look_set};
use crate::shell::Shell;
use crate::workbench::Workbench;

const FOLDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/target/live-look");

/// A number as built: these bits are no number a file could hold.
const AS_BUILT: u64 = u64::MAX;

/// The look's numbers, by their place in its files.
static NUMBERS: [AtomicU64; LIVE_LOOK_NUMBERS] =
    [const { AtomicU64::new(AS_BUILT) }; LIVE_LOOK_NUMBERS];

thread_local! {
    /// Bumped at every change.
    static CHANGES: Signal<u64> = Owner::detached().run(|| signal(0));
    /// When each file was last written, as last read.
    static SEEN: RefCell<Vec<Option<SystemTime>>> = const { RefCell::new(Vec::new()) };
}

/// What a number in the look is used as.
pub(crate) trait Number {
    fn of(value: f64) -> Self;
}

impl Number for f32 {
    fn of(value: f64) -> Self {
        value as f32
    }
}

impl Number for f64 {
    fn of(value: f64) -> Self {
        value
    }
}

impl Number for u32 {
    fn of(value: f64) -> Self {
        value as u32
    }
}

/// The number at `place`: as in the copy, or as built.
pub(crate) fn value<T: Number>(place: usize, built: T) -> T {
    match NUMBERS[place].load(Ordering::Relaxed) {
        AS_BUILT => built,
        bits => T::of(f64::from_bits(bits)),
    }
}

/// Sets a named value of the look, which the code reads as the constant it
/// is in every other build.
///
/// Rust takes a `static` never to change, and an optimised build would keep
/// its first value here and there. This one is for development alone, where
/// Sandhill's own code isn't optimised and reads the memory each time. Only
/// the engine's thread, which draws, calls it, between two drawings.
pub(crate) fn set<T>(at: *const T, value: T) {
    // SAFETY: `at` is a `static` of the look, in a section of the program
    // that can be written to (`__DATA,__live_look`).
    unsafe { at.cast_mut().write_volatile(value) };
}

/// Follows the copy from now on, and takes what it says already. Before the
/// first window opens.
pub(crate) fn start() {
    eprintln!("live look: change the numbers in {FOLDER}/edit/look.rs and save");
    follow();
    set_interval(Duration::from_millis(100), follow);
}

/// Reads the copy when one of its files was written since.
fn follow() {
    let written = |name: &&str| {
        let file = std::fs::metadata(format!("{FOLDER}/edit/{name}"));
        file.and_then(|f| f.modified()).ok()
    };
    let now: Vec<_> = LIVE_LOOK_FILES.iter().map(written).collect();
    if SEEN.with(|seen| *seen.borrow() == now) {
        return;
    }
    SEEN.set(now);
    let from = std::time::Instant::now();
    match read() {
        Ok(numbers) if take(&numbers) => {
            draw_again();
            eprintln!(
                "live look: {} changed, drawn again in {} ms",
                numbers.len(),
                from.elapsed().as_millis()
            );
        }
        Ok(_) => {}
        // The window stays as it was.
        Err(why) => {
            eprintln!("live look: {why}");
            // A notice is narrow: the file's name there, not its whole path.
            let short = why.replace(&format!("{FOLDER}/edit/"), "");
            for wb in open_projects() {
                wb.notice.notice(short.clone());
            }
        }
    }
}

/// The numbers that differ from what was built, each with its place.
fn read() -> Result<Vec<(usize, f64)>, String> {
    let out = Command::new(format!("{FOLDER}/live-look"))
        .args(["read", FOLDER, LIVE_LOOK_STAMP])
        .output()
        .map_err(|err| format!("the tool that reads the copy didn't start: {err}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let said = String::from_utf8_lossy(&out.stdout);
    let number = |line: &str| {
        let (place, value) = line.split_once(' ')?;
        Some((place.parse().ok()?, value.parse().ok()?))
    };
    said.lines()
        .map(|line| number(line).ok_or_else(|| format!("unreadable: {line}")))
        .collect()
}

/// Puts the numbers in place. Whether any is new.
fn take(numbers: &[(usize, f64)]) -> bool {
    let mut now = [AS_BUILT; LIVE_LOOK_NUMBERS];
    for (place, value) in numbers {
        now[*place] = value.to_bits();
    }
    let mut new = false;
    for (number, now) in NUMBERS.iter().zip(now) {
        new |= number.swap(now, Ordering::Relaxed) != now;
    }
    if new {
        live_look_set();
    }
    new
}

/// What `make` makes, made again at every change, in the same place.
pub(crate) fn made<E: IntoElement>(make: impl Fn() -> E + 'static) -> impl IntoElement {
    view().size_full().child(dynamic(move || {
        CHANGES.with(|c| c.get());
        untracked(&make)
    }))
}

fn open_projects() -> Vec<Workbench> {
    let shell = Shell::current_shell();
    let open = shell.map(|s| s.projects()).unwrap_or_default();
    open.into_iter().map(|(_, wb)| wb).collect()
}

/// Makes the windows' contents again. What a project is at (its documents,
/// terminals, conversations) is not in its views and stays; the two things
/// that making them sets anew are put back.
fn draw_again() {
    let open = open_projects();
    let mut tabs = Vec::new();
    for wb in &open {
        wb.page_scroll.come_back(wb.page_scroll.leave());
        let tab = wb.layout.console_tab;
        tabs.push((tab, tab.get_untracked()));
    }
    CHANGES.with(|c| c.update(|n| *n += 1));
    for (tab, was) in tabs {
        tab.set(was);
    }
}
