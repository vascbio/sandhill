//! The part of `tools/live-look.sh` that reads and writes `app/src/look.rs`
//! and the files beside it. Development only: nothing here is in Sandhill.
//!
//! In the work folder (`app/target/live-look`): `base/` is the look as last
//! built, `edit/` the copy to change, `built/` what the live build compiles.

mod make;
mod numbers;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use anyhow::{Context, Result, bail};
use make::Look;
#[cfg(test)]
use numbers::File;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args[..] {
        ["prepare", source, work] => prepare(Path::new(source), Path::new(work)),
        ["read", work, stamp] => read(Path::new(work), stamp),
        ["diff", source, work] => diff(Path::new(source), Path::new(work)),
        ["keep", source, work] => keep(Path::new(source), Path::new(work)),
        ["drop", work] => drop_edits(Path::new(work)),
        _ => Err(anyhow::anyhow!("run tools/live-look.sh instead")),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{err:#}");
            ExitCode::FAILURE
        }
    }
}

/// Reads the look in `folder`, or says which line of which file is wrong.
fn look(folder: &Path) -> Result<Look> {
    Look::read(&text_in(folder)).map_err(|(name, wrong)| said(folder, &name, &wrong))
}

fn said(folder: &Path, name: &str, wrong: &numbers::Wrong) -> anyhow::Error {
    anyhow::anyhow!(
        "{}:{}: {}",
        folder.join(name).display(),
        wrong.line,
        wrong.why
    )
}

fn text_in(folder: &Path) -> impl Fn(&str) -> String + use<> {
    let folder = folder.to_path_buf();
    move |name| fs::read_to_string(folder.join(name)).unwrap_or_default()
}

/// Writes `text` unless it is there already: an unchanged file is not built
/// again.
fn write(path: &Path, text: &str) -> Result<()> {
    if fs::read_to_string(path).is_ok_and(|is| is == text) {
        return Ok(());
    }
    fs::create_dir_all(path.parent().context("no folder")?)?;
    fs::write(path, text).with_context(|| path.display().to_string())
}

/// `text` as `cargo fmt` would leave it: it looks at these files too once
/// they are there, and would otherwise say that they need it. Where there is
/// no rustfmt, as it is.
fn tidy(text: &str) -> String {
    formatted(text).unwrap_or_else(|| text.into())
}

fn formatted(text: &str) -> Option<String> {
    let mut rustfmt = Command::new("rustfmt")
        .args(["--edition", "2024"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // One that isn't installed ends before it has read.
    let sent = rustfmt.stdin.take()?.write_all(text.as_bytes());
    let out = rustfmt.wait_with_output().ok()?;
    sent.ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    (out.status.success() && !text.is_empty()).then_some(text)
}

/// Which look a program was built from.
fn stamp(look: &Look, text_of: &dyn Fn(&str) -> String) -> String {
    let mut sum: u64 = 0xcbf29ce484222325;
    for (name, _) in &look.files {
        for byte in text_of(name).bytes() {
            sum = (sum ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
    }
    format!("{sum:016x}")
}

/// `mine` with what changed from `base` to `theirs`, or nothing where both
/// changed the same lines.
fn merged(mine: &str, base: &str, theirs: &str) -> Result<Option<String>> {
    if mine == theirs || theirs == base {
        return Ok(Some(mine.into()));
    }
    if mine == base {
        return Ok(Some(theirs.into()));
    }
    let folder = tempfile::tempdir()?;
    let at = |name: &str| folder.path().join(name);
    for (name, text) in [("mine", mine), ("base", base), ("theirs", theirs)] {
        fs::write(at(name), text)?;
    }
    let out = Command::new("git")
        .args(["merge-file", "-p"])
        .args([at("mine"), at("base"), at("theirs")])
        .output()?;
    Ok(out
        .status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned()))
}

/// Makes the three folders from `source` (`app/src`). Numbers changed in
/// `edit/` and not kept yet stay, over what else changed in the source.
fn prepare(source: &Path, work: &Path) -> Result<()> {
    let now = look(source)?;
    let (new, base, edit) = (
        text_in(source),
        text_in(&work.join("base")),
        text_in(&work.join("edit")),
    );
    let mut edits = Vec::new();
    for (name, _) in &now.files {
        let mine = edit(name);
        let text = if mine.is_empty() {
            Some(new(name))
        } else {
            merged(&mine, &base(name), &new(name))?
        };
        let Some(text) = text else {
            bail!(
                "app/src/{name} changed where your copy did too. Run `tools/live-look.sh diff` and change the source by hand, then `drop`."
            );
        };
        edits.push((name, text));
    }
    for (name, text) in edits {
        write(&work.join("base").join(name), &new(name))?;
        write(&work.join("edit").join(name), &text)?;
    }
    for (name, text) in now.made(&new, &stamp(&now, &new)) {
        write(&work.join("built").join(name), &tidy(&text))?;
    }
    let (live, built) = now.count();
    println!(
        "{live} numbers can change while Sandhill runs; {built} stay as built (tests, counts and lengths)."
    );
    Ok(())
}

/// Prints the numbers that differ from the look the program was built from,
/// one `place value` a line.
fn read(work: &Path, built_from: &str) -> Result<()> {
    let base = look(&work.join("base"))?;
    if stamp(&base, &text_in(&work.join("base"))) != built_from {
        bail!("this window is from an earlier build: close it and open the new one");
    }
    let edit = look(&work.join("edit"))?;
    let changed =
        (base.changed(&edit)).map_err(|(name, wrong)| said(&work.join("edit"), &name, &wrong))?;
    for (at, value) in changed {
        println!("{at} {value}");
    }
    Ok(())
}

/// The files of the copy that differ from the source, and both paths.
fn differing(source: &Path, work: &Path) -> Result<Vec<(String, PathBuf, PathBuf)>> {
    let files = look(&work.join("base"))
        .context("nothing was built yet: run tools/live-look.sh build")?
        .files;
    let pairs = files.into_iter().map(|(name, _)| {
        let (is, copy) = (source.join(&name), work.join("edit").join(&name));
        (name, is, copy)
    });
    Ok(pairs
        .filter(|(_, is, copy)| fs::read(is).ok() != fs::read(copy).ok())
        .collect())
}

fn show(from: &Path, to: &Path) -> Result<()> {
    Command::new("git")
        .args(["--no-pager", "diff", "--no-index", "-U0", "--"])
        .args([from, to])
        .status()?;
    Ok(())
}

fn diff(source: &Path, work: &Path) -> Result<()> {
    let differing = differing(source, work)?;
    if differing.is_empty() {
        println!("Your copy is as the source.");
    }
    for (_, is, copy) in differing {
        show(&is, &copy)?;
    }
    Ok(())
}

/// Writes the copy's changes into the source, all of them or none.
fn keep(source: &Path, work: &Path) -> Result<()> {
    // What doesn't read as a look is not written.
    look(&work.join("edit"))?;
    let base = text_in(&work.join("base"));
    let mut kept = Vec::new();
    for (name, is, copy) in differing(source, work)? {
        let (now, mine) = (fs::read_to_string(&is)?, fs::read_to_string(&copy)?);
        if mine == base(&name) {
            continue;
        }
        let Some(text) = merged(&mine, &base(&name), &now)? else {
            bail!(
                "app/src/{name} changed where your copy did too: nothing was written. Run `tools/live-look.sh diff` and change the source by hand."
            );
        };
        kept.push((is, copy, text));
    }
    if kept.is_empty() {
        println!("Nothing to keep: no number differs from the source.");
    }
    for (is, copy, text) in kept {
        show(&is, &copy)?;
        fs::write(&is, text)?;
    }
    Ok(())
}

/// Puts the copy back as it was built.
fn drop_edits(work: &Path) -> Result<()> {
    for (name, _) in look(&work.join("base"))?.files {
        write(
            &work.join("edit").join(&name),
            &text_in(&work.join("base"))(&name),
        )?;
    }
    println!("Your copy is as it was built.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A source with a small look, and an empty work folder.
    fn folders() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let all = tempfile::tempdir().unwrap();
        let (source, work) = (all.path().join("src"), all.path().join("work"));
        write(
            &source.join("look.rs"),
            "pub mod glass;\n\npub const GAP: f32 = 8.0;\n\npub const WIDE: f32 = 2.0 * GAP;\n\n\
             fn ink() -> u32 {\n    0x101010\n}\n",
        )
        .unwrap();
        write(
            &source.join("look/glass.rs"),
            "fn tint() -> f32 {\n    0.5\n}\n",
        )
        .unwrap();
        prepare(&source, &work).unwrap();
        (all, source, work)
    }

    fn change(file: &Path, from: &str, to: &str) {
        let text = fs::read_to_string(file).unwrap();
        assert!(text.contains(from), "{from} in {text}");
        fs::write(file, text.replacen(from, to, 1)).unwrap();
    }

    fn has(file: &Path, words: &str) -> bool {
        fs::read_to_string(file).unwrap().contains(words)
    }

    #[test]
    fn the_live_look_asks_for_its_numbers_and_sets_the_named_ones() {
        let (_all, _, work) = folders();
        let root = work.join("built/mod.rs");
        for words in [
            "pub static GAP: f32 = 8.0;",
            "pub static WIDE: f32 = 2.0 * GAP;",
            "crate::live_look::set(&raw const GAP, crate::live_look::value(0, 8.0));",
            "crate::live_look::set(&raw const WIDE, crate::live_look::value(1, 2.0) * GAP);",
            "crate::live_look::value(2, 0x101010)",
            "glass::live_look_set();",
            "LIVE_LOOK_NUMBERS: usize = 4;",
        ] {
            assert!(has(&root, words), "{words}");
        }
        assert!(has(
            &work.join("built/glass.rs"),
            "crate::live_look::value(3, 0.5)"
        ));
    }

    #[test]
    fn keep_writes_the_changed_numbers_into_the_source() {
        let (_all, source, work) = folders();
        change(&work.join("edit/look.rs"), "= 8.0", "= 9.5");
        change(&work.join("edit/look/glass.rs"), "0.5", "0.25");
        keep(&source, &work).unwrap();
        assert!(has(&source.join("look.rs"), "GAP: f32 = 9.5;"));
        assert!(has(&source.join("look/glass.rs"), "0.25"));
        // Built again from there, nothing differs.
        prepare(&source, &work).unwrap();
        assert!(differing(&source, &work).unwrap().is_empty());
    }

    #[test]
    fn a_mistake_is_never_kept_and_drop_puts_the_copy_back() {
        let (_all, source, work) = folders();
        change(&work.join("edit/look.rs"), "= 8.0;", "= 8.;;)");
        let why = keep(&source, &work).unwrap_err().to_string();
        assert!(why.contains("edit/look.rs:3: "), "{why}");
        assert!(has(&source.join("look.rs"), "= 8.0;"));
        drop_edits(&work).unwrap();
        assert!(has(&work.join("edit/look.rs"), "= 8.0;"));
    }

    /// Someone else's change to the source and yours both stand; where they
    /// meet, nothing is written.
    #[test]
    fn a_source_that_moved_on_keeps_its_own_changes() {
        let (_all, source, work) = folders();
        change(&work.join("edit/look.rs"), "= 8.0", "= 9.5");
        change(&source.join("look.rs"), "0x101010", "0x202020");
        prepare(&source, &work).unwrap();
        for words in ["= 9.5", "0x202020"] {
            assert!(has(&work.join("edit/look.rs"), words), "{words}");
        }
        change(&source.join("look.rs"), "= 8.0", "= 7.0");
        assert!(keep(&source, &work).is_err());
        assert!(prepare(&source, &work).is_err());
        assert!(has(&source.join("look.rs"), "= 7.0"));
        assert!(has(&work.join("edit/look.rs"), "= 9.5"));
    }

    /// Sandhill's own look reads, and most of it can change.
    #[test]
    fn sandhills_look_can_be_tuned() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/src");
        let look = look(&source).unwrap();
        let (live, _) = look.count();
        assert!(live > 800, "{live}");
        assert_eq!(look.changed(&look), Ok(vec![]));
        for (_, text) in look.made(&text_in(&source), "test") {
            File::read(&text).unwrap();
        }
    }
}
