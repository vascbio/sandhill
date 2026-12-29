//! Read quality's figures are drawn in base R, so that any R draws them
//! without a package. What the three scripts share stands in each after its
//! first lines: a language in which R knows more than the English letters,
//! the part of `stats.R` that finds a font for a figure's letters, and the
//! picture's device.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::LazyLock;

use anyhow::Result;

use super::compare_script::STATS_R;

/// The quick count's figures (Bulk RNA-seq).
pub static QUICK: LazyLock<String> =
    LazyLock::new(|| whole(include_str!("../../assets/quick/read-quality.R")));
/// The full pipeline's figures (Bulk RNA-seq).
pub static PIPELINE: LazyLock<String> =
    LazyLock::new(|| whole(include_str!("../../assets/quick/pipeline-read-quality.R")));
/// ATAC-seq's figures.
pub static ATAC: LazyLock<String> =
    LazyLock::new(|| whole(include_str!("../../assets/quick/atac-read-quality.R")));

/// Where R writes what the page says of the figures it drew.
const NOTES: &str = "notes.txt";

fn whole(script: &str) -> String {
    let (head, body) = script.split_once("\n\n").expect("first lines");
    let from = STATS_R
        .find("sandhill_font <- local({")
        .expect("the font's part");
    let font = &STATS_R[from..];
    let font = &font[..font.find("\n})\n").expect("its end") + 3];
    format!(
        "{head}\n\n{}\n\n# A font of this computer that has all the letters of a figure.\n{font}\n\n{}\n{body}",
        crate::startup::R_CHARACTERS,
        include_str!("../../assets/quick/read-quality-shared.R"),
    )
}

/// `rscript` about to run `script` from a file in `folder`, without the
/// person's R libraries: it is longer than Rscript's `-e` takes.
pub(crate) fn command(rscript: &Path, script: &str, folder: &Path) -> Result<Command> {
    let program = folder.join("read-quality.R");
    fs::write(&program, script)?;
    let mut command = Command::new(rscript);
    command
        .arg("--vanilla")
        .arg(&program)
        .env("SANDHILL_FIGURE_NOTES", folder.join(NOTES))
        .env_remove("R_HOME")
        .env_remove("R_LIBS")
        .env_remove("R_LIBS_USER")
        .env_remove("R_LIBS_SITE");
    Ok(command)
}

/// What the figures drawn in `folder` have to say: letters no font has.
pub(crate) fn note(folder: &Path) -> Option<String> {
    let said = fs::read_to_string(folder.join(NOTES)).ok()?;
    Some(said.trim().to_owned()).filter(|said| !said.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// The letters that no font has are said on the page too, which shows a
    /// step's notes under its figures.
    #[test]
    fn what_r_says_of_a_figures_letters_is_a_note() {
        let dir = crate::quick::test_common::tempdir().unwrap();
        let rscript = dir.path().join("Rscript");
        let said = "R finds no font for 对 on this computer: the figure has an empty box for each.";
        fs::write(
            &rscript,
            format!("#!/bin/sh\ntest -s \"$2\" && echo '{said}' > \"$SANDHILL_FIGURE_NOTES\"\n"),
        )
        .unwrap();
        fs::set_permissions(&rscript, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(note(dir.path()), None);
        let done = command(&rscript, &QUICK, dir.path())
            .unwrap()
            .status()
            .unwrap();
        assert!(done.success());
        assert_eq!(note(dir.path()).as_deref(), Some(said));
    }
}
