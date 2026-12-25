//! Any file that opens can also be saved
//! (`docs/design/property-tests-plan.md`, section 3.2; phase 1 fixed names
//! near the 255-byte limit, #11, with an example). Kept in its own file:
//! other work changes the daemon's save paths.
use crate::common;

use std::cell::Cell;

use proptest::prelude::*;
use proptest::test_runner::TestRunner;
use sandhill_daemon::files::{read_text, write_text};

/// A file name of up to 255 bytes, the most macOS and Linux take: letters,
/// spaces, punctuation and characters of several bytes.
fn name() -> impl Strategy<Value = String> {
    (
        prop::collection::vec(
            prop_oneof![
                4 => prop::sample::select(vec!['T', 'P', '5', '3', 'g', 'a']),
                2 => prop::sample::select(vec![' ', '.', '-', '_', '(', ')', '\'', '&', '#', '%']),
                1 => prop::sample::select(vec!['é', 'µ', 'ß', '→', '🧬']),
            ],
            1..300,
        ),
        prop::sample::select(vec![".tsv", ".ipynb", ".qmd", ".R", ""]),
    )
        .prop_map(|(chars, ending)| {
            let mut name = String::new();
            for c in chars {
                if name.len() + c.len_utf8() + ending.len() > 255 {
                    break;
                }
                name.push(c);
            }
            name.push_str(ending);
            name
        })
        .prop_filter("a name, not the folder itself", |n| n != "." && n != "..")
}

/// One temporary folder for every case (removing one looks for kernels),
/// each case in its own folder.
#[test]
fn any_file_that_opens_can_be_saved() {
    let dir = common::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let case = Cell::new(0u32);
    let mut runner = TestRunner::new(ProptestConfig {
        source_file: Some(file!()),
        ..ProptestConfig::default()
    });
    runner
        .run(&(name(), "[A-Z0-9\t\n]{0,40}"), |(name, text)| {
            case.set(case.get() + 1);
            let folder = base.join(format!("case-{}", case.get()));
            std::fs::create_dir(&folder).unwrap();
            let path = folder.join(&name);
            // Only a file the disk lets exist can open.
            prop_assume!(std::fs::write(&path, "GAPDH\t1\n").is_ok());
            let path = path.to_string_lossy().into_owned();
            prop_assert_eq!(read_text(&path).unwrap().text, "GAPDH\t1\n");
            write_text(&path, &text, None).unwrap();
            prop_assert_eq!(read_text(&path).unwrap().text, text);
            // Nothing else is left beside it.
            prop_assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
            Ok(())
        })
        .unwrap();
}
