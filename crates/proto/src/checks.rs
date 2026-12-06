//! Rules the code relies on, checked while it runs: the runtime checks of
//! `docs/design/property-tests-plan.md` (phase 4).
//!
//! A check runs only in tests and debug builds. Release builds leave out
//! its condition altogether, so nothing a person runs changes.
//!
//! A broken rule stops the whole program at once. A panic would not do:
//! tokio catches one in a spawned task, so a broken rule in a session or
//! a request would only leave its caller waiting, and a test talking to a
//! daemon in another process would never hear of it.

use std::collections::BTreeMap;
use std::io::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// Checks a rule in tests and debug builds: `rule!("name", held)`, or with
/// details that say what broke it, `rule!("name", held, "{gene}")`. In a
/// release build neither the condition nor the details are evaluated.
#[macro_export]
macro_rules! rule {
    ($name:expr, $held:expr $(,)?) => {
        if cfg!(debug_assertions) && !$crate::checks::count($name, $held) {
            $crate::checks::broken($name, ::core::format_args!(""))
        }
    };
    ($name:expr, $held:expr, $($detail:tt)+) => {
        if cfg!(debug_assertions) && !$crate::checks::count($name, $held) {
            $crate::checks::broken($name, ::core::format_args!($($detail)+))
        }
    };
}

static CHECKED: Mutex<BTreeMap<&'static str, u64>> = Mutex::new(BTreeMap::new());

/// Counts a check of the rule `name`, so a test can see that it ran, and
/// says whether the rule held.
#[doc(hidden)]
pub fn count(name: &'static str, held: bool) -> bool {
    *CHECKED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .entry(name)
        .or_default() += 1;
    held
}

/// How many times this process has checked the rule `name`.
pub fn checked(name: &str) -> u64 {
    CHECKED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(name)
        .copied()
        .unwrap_or(0)
}

type Cleanup = Box<dyn Fn() + Send>;

static BEFORE_STOPPING: Mutex<Vec<(u64, Cleanup)>> = Mutex::new(Vec::new());
static NEXT_CLEANUP: AtomicU64 = AtomicU64::new(0);

/// Work to do before a broken rule stops the program, such as stopping
/// the kernels a test started: they outlive their daemon by design.
/// Dropping the returned value forgets it.
pub fn before_stopping(cleanup: impl Fn() + Send + 'static) -> BeforeStopping {
    let id = NEXT_CLEANUP.fetch_add(1, Ordering::Relaxed);
    BEFORE_STOPPING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push((id, Box::new(cleanup)));
    BeforeStopping(id)
}

/// See [`before_stopping`].
#[must_use = "dropping it forgets the cleanup"]
pub struct BeforeStopping(u64);

impl Drop for BeforeStopping {
    fn drop(&mut self) {
        BEFORE_STOPPING
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .retain(|(id, _)| *id != self.0);
    }
}

/// Says which rule broke, and where, then stops the program.
#[doc(hidden)]
#[cold]
#[track_caller]
pub fn broken(name: &str, detail: std::fmt::Arguments<'_>) -> ! {
    let place = std::panic::Location::caller();
    let detail = detail.to_string();
    let detail = if detail.is_empty() {
        String::new()
    } else {
        format!(": {detail}")
    };
    // Straight to stderr: a test's captured output is lost when it stops.
    let _ = writeln!(
        std::io::stderr(),
        "Sandhill rule broken at {place}: {name}{detail}"
    );
    // A rule broken inside a cleanup finds the list in use: stop at once.
    if let Ok(cleanups) = BEFORE_STOPPING.try_lock() {
        for (_, cleanup) in cleanups.iter() {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(cleanup));
        }
    }
    std::process::abort()
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::process::Command;

    const CHILD: &str = "SANDHILL_RULES_TEST_CHILD";

    #[test]
    fn a_rule_that_holds_is_counted() {
        let before = super::checked("a held rule counts");
        crate::rule!("a held rule counts", 1 + 1 == 2);
        assert_eq!(super::checked("a held rule counts"), before + 1);
    }

    #[test]
    fn a_broken_rule_stops_the_program_and_names_itself() {
        if std::env::var_os(CHILD).is_some() {
            let say = |text: &'static str| {
                move || {
                    let _ = writeln!(std::io::stderr(), "{text}");
                }
            };
            let _kept = super::before_stopping(say("cleaned up ACTB"));
            drop(super::before_stopping(say("forgotten GAPDH")));
            let gene = "TP53";
            crate::rule!("a broken rule stops", gene == "GAPDH", "{gene}");
            unreachable!("a broken rule returned");
        }
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "checks::tests::a_broken_rule_stops_the_program_and_names_itself",
                "--test-threads=1",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{said}");
        assert!(
            said.contains("Sandhill rule broken at")
                && said.contains("checks.rs")
                && said.contains("a broken rule stops: TP53"),
            "{said}"
        );
        assert!(said.contains("cleaned up ACTB"), "{said}");
        assert!(!said.contains("forgotten GAPDH"), "{said}");
        assert!(!said.contains("returned"), "{said}");
    }
}
