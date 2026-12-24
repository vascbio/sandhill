//! An Explore a Table session's folder. It starts in Sandhill's own storage
//! (`<state>/explore/<id>`), with links to the tables where they are,
//! `results/`, and the What we know card in `.sandhill/quick.json`: opening
//! a table makes nothing beside it (Juanjose, 2026-11-19). Only when the user
//! agrees is it kept, as a folder they name where they choose, with the same
//! links to the tables and copies of what the session has made or makes later.

use std::fs;
use std::io::{ErrorKind, Write};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result, bail};
use sandhill_proto::{QuickArchiveOpened, QuickArchiveSelection, QuickCard, quick_table_stem};

use super::archive;
use super::readings::{self, Readings};

const CARD: &str = ".sandhill/quick.json";
/// Sessions left in Sandhill's storage this long without a change (the
/// app quit before asking) are removed.
const STALE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

pub(super) fn table_path(path: &str) -> Result<PathBuf> {
    let path = PathBuf::from(path);
    if !path.is_absolute() {
        bail!("{} isn't a full path", path.display());
    }
    if !path.is_file() {
        bail!("{} isn't a file", path.display());
    }
    if path
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(quick_table_stem)
        .is_none()
    {
        bail!(
            "{} isn't a table Sandhill can explore (CSV, TSV, text or Excel)",
            path.display()
        );
    }
    Ok(path)
}

/// Starts a session in `explore` (Sandhill's storage) with links to
/// `tables`. Returns its folder.
pub fn start(explore: &Path, tables: &[String]) -> Result<PathBuf> {
    let (folder, _) = start_session(explore, tables, &[], false)?;
    Ok(folder)
}

/// A session with no table yet, for Welcome's New Table…: the app types
/// the first one into it as the session's own New Table… does.
pub fn start_empty(explore: &Path) -> Result<PathBuf> {
    fs::create_dir_all(explore).context("cannot make Sandhill's explore folder")?;
    prune(explore);
    let folder = explore.join(uuid::Uuid::new_v4().simple().to_string());
    let made = (|| {
        fs::create_dir(&folder)?;
        fs::create_dir(folder.join("results"))?;
        fs::create_dir(folder.join(".sandhill"))?;
        save_card(
            &folder,
            &QuickCard {
                scratch: true,
                ..QuickCard::default()
            },
        )
    })();
    match made {
        Ok(()) => Ok(folder),
        Err(err) => {
            let _ = fs::remove_dir_all(&folder);
            Err(err)
        }
    }
}

pub(crate) fn open_archives(
    explore: &Path,
    folder: Option<PathBuf>,
    tables: &[String],
    archives: &[QuickArchiveSelection],
    combine: bool,
) -> Result<QuickArchiveOpened> {
    if let Some(folder) = folder {
        if !fs::symlink_metadata(folder.join(".sandhill")).is_ok_and(|m| m.is_dir())
            || !fs::symlink_metadata(folder.join(CARD)).is_ok_and(|m| m.is_file())
        {
            bail!("Open an Explore session to add tables from an archive.");
        }
        let tables = tables
            .iter()
            .map(|t| table_path(t))
            .collect::<Result<Vec<_>>>()?;
        let mut card = card(&folder)?;
        let mut opened = unpack_archives(&folder, &mut card, archives, combine)?;
        opened
            .files
            .extend(add_to_card(&folder, &tables, &mut card)?);
        save_card(&folder, &card)?;
        mirror(&folder)?;
        Ok(opened)
    } else {
        start_session(explore, tables, archives, combine).map(|(_, opened)| opened)
    }
}

fn start_session(
    explore: &Path,
    tables: &[String],
    archives: &[QuickArchiveSelection],
    combine: bool,
) -> Result<(PathBuf, QuickArchiveOpened)> {
    let tables = tables
        .iter()
        .map(|t| table_path(t))
        .collect::<Result<Vec<_>>>()?;
    if tables.is_empty() && archives.is_empty() {
        bail!("no table to open");
    }
    fs::create_dir_all(explore).context("cannot make Sandhill's explore folder")?;
    prune(explore);
    let folder = explore.join(uuid::Uuid::new_v4().simple().to_string());
    let made = (|| {
        fs::create_dir(&folder)?;
        fs::create_dir(folder.join("results"))?;
        fs::create_dir(folder.join(".sandhill"))?;
        let mut card = QuickCard {
            scratch: true,
            ..QuickCard::default()
        };
        let files = add_to_card(&folder, &tables, &mut card)?;
        let mut opened = if archives.is_empty() {
            QuickArchiveOpened {
                folder: folder.to_string_lossy().into_owned(),
                files: Vec::new(),
                combine: None,
            }
        } else {
            unpack_archives(&folder, &mut card, archives, combine)?
        };
        opened.files.extend(files);
        save_card(&folder, &card)?;
        Ok(opened)
    })();
    match made {
        Ok(opened) => Ok((folder, opened)),
        Err(err) => {
            let _ = fs::remove_dir_all(&folder);
            Err(err)
        }
    }
}

fn unpack_archives(
    folder: &Path,
    card: &mut QuickCard,
    archives: &[QuickArchiveSelection],
    combine: bool,
) -> Result<QuickArchiveOpened> {
    let (files, combine) = archive::extract(folder, kept_folder(card), archives, combine)?;
    card.sources.extend(
        archives
            .iter()
            .filter(|a| !a.members.is_empty())
            .map(|a| a.path.clone()),
    );
    Ok(QuickArchiveOpened {
        folder: folder.to_string_lossy().into_owned(),
        files,
        combine,
    })
}

/// Removes sessions in `explore` untouched for [`STALE`].
fn prune(explore: &Path) {
    let Ok(entries) = fs::read_dir(explore) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let card = entry.path().join(CARD);
        let touched = fs::metadata(&card)
            .or_else(|_| entry.metadata())
            .and_then(|m| m.modified());
        if touched.is_ok_and(|t| now.duration_since(t).is_ok_and(|age| age > STALE)) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// Adds links to more tables in `folder`. Returns their names there.
pub fn add_tables(folder: &Path, tables: &[String]) -> Result<Vec<String>> {
    let tables = tables
        .iter()
        .map(|t| table_path(t))
        .collect::<Result<Vec<_>>>()?;
    let mut card = card(folder)?;
    let names = add_to_card(folder, &tables, &mut card)?;
    save_card(folder, &card)?;
    mirror(folder)?;
    Ok(names)
}

fn add_to_card(folder: &Path, tables: &[PathBuf], card: &mut QuickCard) -> Result<Vec<String>> {
    let kept = kept_folder(card);
    let mut names = Vec::with_capacity(tables.len());
    for table in tables {
        let name = table
            .file_name()
            .and_then(|n| n.to_str())
            .context("a table has no name")?;
        let to = crate::archives::free_path_in(folder, kept, name, false)?;
        let name = to.file_name().context("a table has no name")?;
        symlink(table, &to).with_context(|| format!("cannot open {}", table.display()))?;
        if let Some(kept) = kept
            && let Err(err) = symlink(table, kept.join(name))
        {
            let _ = fs::remove_file(&to);
            return Err(err)
                .with_context(|| format!("cannot keep the link to {}", table.display()));
        }
        names.push(name.to_string_lossy().into_owned());
    }
    card.sources
        .extend(tables.iter().map(|t| t.to_string_lossy().into_owned()));
    Ok(names)
}

/// A kept folder may have been moved or deleted. Don't write through a
/// link put in its place.
fn kept_folder(card: &QuickCard) -> Option<&Path> {
    card.kept
        .as_deref()
        .filter(|_| card.scratch)
        .map(Path::new)
        .filter(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_dir()))
}

/// Keeps the session in `scratch` as `parent/name`, with the same links to
/// the tables and copies of its other files. Returns the new folder.
pub fn keep(scratch: &Path, parent: &str, name: &str) -> Result<PathBuf> {
    let mut card = card(scratch)?;
    if !card.scratch {
        bail!("this session is already a folder of its own");
    }
    refuse_destination_inside_scratch(scratch, Path::new(parent))?;
    let dest = make_named(parent, name)?;
    card.scratch = false;
    card.kept = None;
    let copied = copy_contents(scratch, &dest).and_then(|()| save_card(&dest, &card));
    if let Err(err) = copied {
        let _ = fs::remove_dir_all(&dest);
        return Err(err);
    }
    card.scratch = true;
    card.kept = Some(dest.to_string_lossy().into_owned());
    save_card(scratch, &card)?;
    Ok(dest)
}

/// Saving inside the working folder would put the copy inside the
/// temporary session, which is removed when that session closes.
pub(super) fn refuse_destination_inside_scratch(scratch: &Path, parent: &Path) -> Result<()> {
    if fs::canonicalize(parent).is_ok_and(|parent| {
        fs::canonicalize(scratch).is_ok_and(|scratch| parent.starts_with(scratch))
    }) {
        bail!("Choose a folder outside the temporary Explore session.");
    }
    Ok(())
}

/// Makes the folder `parent/name` that the user named: a plain name, in a
/// folder Sandhill can write to, not one already there.
pub(super) fn make_named(parent: &str, name: &str) -> Result<PathBuf> {
    let name = name.trim();
    if name.is_empty() || name.starts_with('.') || name.contains('/') || name.contains(':') {
        bail!("Choose a folder name without / or : that doesn't start with a dot.");
    }
    let parent = PathBuf::from(parent);
    if !parent.is_dir() {
        bail!("{} isn't a folder", parent.display());
    }
    let dest = parent.join(name);
    if fs::symlink_metadata(&dest).is_ok() {
        bail!("A folder named “{name}” is already there. Choose another name.");
    }
    if let Err(err) = fs::create_dir(&dest) {
        if matches!(
            err.kind(),
            ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem
        ) {
            bail!("Sandhill can't write to this folder. Choose another.");
        }
        return Err(err).with_context(|| format!("cannot make {}", dest.display()));
    }
    Ok(dest)
}

fn copy_contents(from: &Path, to: &Path) -> Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        copy_entry(
            &entry.path(),
            &to.join(entry.file_name()),
            entry.file_type()?,
        )?;
    }
    Ok(())
}

/// Copy ordinary files and merge directories, but recreate links as links
/// (even if dangling). An existing link belongs to the destination folder,
/// not the thing it points to.
fn copy_entry(from: &Path, to: &Path, kind: fs::FileType) -> Result<()> {
    if kind.is_dir() {
        make_copy_dir(to)?;
        copy_contents(from, to)?;
    } else if kind.is_symlink() {
        let target = fs::read_link(from)?;
        match fs::remove_file(to) {
            Ok(()) => {}
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => return Err(err.into()),
        }
        symlink(target, to)?;
    } else {
        if fs::symlink_metadata(to).is_ok_and(|m| m.is_symlink()) {
            fs::remove_file(to)?;
        }
        fs::copy(from, to)
            .with_context(|| format!("cannot copy {} to {}", from.display(), to.display()))?;
    }
    Ok(())
}

fn make_copy_dir(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => return Ok(()),
        Ok(meta) if meta.is_symlink() => fs::remove_file(path)?,
        Ok(_) => bail!("{} isn't a folder", path.display()),
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(err) => return Err(err.into()),
    }
    fs::create_dir(path).with_context(|| format!("cannot make {}", path.display()))
}

fn copy_if_present(from: &Path, to: &Path) -> Result<()> {
    match fs::symlink_metadata(from) {
        Ok(meta) => copy_entry(from, to, meta.file_type()),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err.into()),
    }
}

/// A kept session's writes, copied from Sandhill's storage to where it was
/// kept: `results/`, the GMT files copied into `data/`, `steps.R` and the
/// card. Nothing when not kept.
pub fn mirror(scratch: &Path) -> Result<()> {
    let storage = scratch.join(".sandhill");
    match fs::symlink_metadata(&storage) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Ok(()),
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err.into()),
    }
    let card = card(scratch)?;
    let Some(kept) = kept_folder(&card) else {
        return Ok(());
    };
    let results = scratch.join("results");
    copy_entry(
        &results,
        &kept.join("results"),
        fs::symlink_metadata(&results)?.file_type(),
    )?;
    // Tables typed in New Table… and scripts saved from Script and
    // Methods… change after the session is kept, too.
    for name in ["data", "tables", "scripts", "steps.R"] {
        copy_if_present(&scratch.join(name), &kept.join(name))?;
    }
    let kept_storage = kept.join(".sandhill");
    make_copy_dir(&kept_storage)?;
    for file in [".sandhill/quick.R", readings::FILE] {
        copy_if_present(&scratch.join(file), &kept.join(file))?;
    }
    write_card(
        &kept.join(CARD),
        &QuickCard {
            scratch: false,
            kept: None,
            ..card
        },
    )
}

/// A typed table's name as its file gives it (`tables/<name>.tsv`), when
/// it is one Sandhill makes: a letter or digit first, then letters,
/// digits, spaces, `-`, `_` or `.`, at most 60.
pub fn typed_table_name(file: &str) -> Option<&str> {
    let name = file.strip_prefix("tables/")?.strip_suffix(".tsv")?;
    let mut chars = name.chars();
    let first_ok = chars.next().is_some_and(char::is_alphanumeric);
    (first_ok
        && name.chars().count() <= 60
        && !name.contains("..")
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.')))
    .then_some(name)
}

/// Renames the typed table `from` to `to` (both `tables/<name>.tsv`) in
/// `folder`: the file moves; `steps.R`'s lines that read it name the new
/// file, so the session still runs from the top, with a line saying so;
/// and a kept session's copy of the old file goes, the rest copied again.
pub fn rename_table(folder: &Path, from: &str, to: &str) -> Result<()> {
    let (Some(_), Some(new)) = (typed_table_name(from), typed_table_name(to)) else {
        bail!(
            "A table's name starts with a letter or digit and holds only letters, digits, spaces, - _ and ."
        );
    };
    if from == to {
        return Ok(());
    }
    let source = folder.join(from);
    if !source.is_file() {
        bail!("{from} isn't in this session.");
    }
    // Names that differ only in case are one file on a Mac.
    let taken = fs::read_dir(folder.join("tables"))?
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .any(|n| n.eq_ignore_ascii_case(&format!("{new}.tsv")) && format!("tables/{n}") != from);
    if taken {
        bail!("This session already has a table called {new}.");
    }
    fs::rename(&source, folder.join(to)).context("cannot rename the table")?;
    let steps = folder.join("steps.R");
    if steps.is_file() {
        let text = fs::read_to_string(&steps)?;
        let renamed = text.replace(
            &format!("\"table\":\"{from}\""),
            &format!("\"table\":\"{to}\""),
        );
        let mut renamed = renamed;
        if !renamed.ends_with('\n') {
            renamed.push('\n');
        }
        renamed.push_str(&format!(
            "# {from} was renamed {to} on {}: the lines above name the new file.\n",
            super::design::today()
        ));
        let read = Readings::of(folder);
        fs::write(&steps, renamed).context("cannot write steps.R")?;
        read.save(folder);
    }
    let card = card(folder)?;
    if let Some(kept) = kept_folder(&card) {
        let old = kept.join(from);
        if fs::symlink_metadata(&old).is_ok_and(|m| m.is_file()) {
            fs::remove_file(&old)?;
        }
    }
    mirror(folder)
}

/// Deletes a session in `explore` that wasn't kept (or was, and is done).
pub fn discard(explore: &Path, folder: &Path) -> Result<()> {
    let explore = fs::canonicalize(explore).context("no explore folder")?;
    let folder = fs::canonicalize(folder).context("no such session")?;
    if folder.parent() != Some(explore.as_path()) {
        bail!("only sessions in Sandhill's own storage can be discarded");
    }
    fs::remove_dir_all(&folder).context("cannot remove the session")
}

/// The card, or an empty one when there is none yet.
pub fn card(folder: &Path) -> Result<QuickCard> {
    match fs::read(folder.join(CARD)) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .with_context(|| format!("{} can't be read", folder.join(CARD).display())),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(QuickCard::default()),
        Err(err) => Err(err).context("cannot read the card"),
    }
}

/// One change to a card at a time: a window's save and a carried run's
/// tables can come together.
static CARDS: Mutex<()> = Mutex::new(());

/// Reads `folder`'s card, changes it and saves it, with nothing in between.
pub fn change_card(folder: &Path, change: impl FnOnce(QuickCard) -> QuickCard) -> Result<()> {
    let _one = CARDS.lock().unwrap_or_else(PoisonError::into_inner);
    save_card(folder, &change(card(folder)?))
}

pub fn save_card(folder: &Path, card: &QuickCard) -> Result<()> {
    let path = folder.join(CARD);
    let dir = path.parent().context("the card has no parent folder")?;
    make_copy_dir(dir)?;
    write_card(&path, card)
}

fn write_card(path: &Path, card: &QuickCard) -> Result<()> {
    let dir = path.parent().context("the card has no parent folder")?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(&serde_json::to_vec_pretty(card)?)?;
    tmp.persist(path).context("cannot save the card")?;
    Ok(())
}

/// The project's results folder: one in it, or one that it leads to, as on
/// a server's data disk.
pub(crate) fn results(root: &Path) -> Result<PathBuf> {
    let results = root.join("results");
    if !results.is_dir() && results.is_symlink() {
        return Err(leads_nowhere(root, "results"));
    }
    if !results.is_dir() {
        bail!("The analysis has no results folder.");
    }
    Ok(results)
}

pub(super) fn leads_nowhere(root: &Path, at: &str) -> anyhow::Error {
    anyhow::anyhow!(
        "{at} leads to {}, which isn't there. Nothing already saved was changed. Connect the disk it \
         is on, then run the step again.",
        fs::read_link(root.join(at)).unwrap_or_default().display()
    )
}

/// The name in the project at `root` of what is really at `at`, if it is
/// there or in the folder that its results lead to.
pub(crate) fn named(root: &Path, at: &Path) -> Option<PathBuf> {
    if at.starts_with(root) {
        return Some(at.to_owned());
    }
    let results = root.join("results");
    let inside = at.strip_prefix(results.canonicalize().ok()?).ok()?;
    Some(results.join(inside))
}

/// `name` inside `folder`, refusing anything that reaches outside it.
pub fn inside(folder: &Path, name: &str) -> Result<PathBuf> {
    let relative = Path::new(name);
    if relative.is_absolute()
        || relative
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        bail!("{name} isn't a file in the session folder");
    }
    Ok(folder.join(relative))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(dir: &Path, name: &str) -> String {
        let path = dir.join(name);
        fs::write(&path, "gene,log2FoldChange\nA,1\n").unwrap();
        path.to_string_lossy().into_owned()
    }

    /// ATAC-seq Pathways' Regions choice is kept with the project's card,
    /// so it survives a restart; a card that never chose it is saved as
    /// before.
    #[test]
    fn the_regions_choice_is_kept_with_the_card() {
        let dir = tempfile::tempdir().unwrap();
        let mut kept = QuickCard::default();
        save_card(dir.path(), &kept).unwrap();
        let text = fs::read_to_string(dir.path().join(CARD)).unwrap();
        assert!(
            !text.contains("promoters_only"),
            "a card that never chose it is unchanged"
        );
        assert!(!card(dir.path()).unwrap().enrichment.promoters_only);

        kept.enrichment.promoters_only = true;
        save_card(dir.path(), &kept).unwrap();
        assert!(card(dir.path()).unwrap().enrichment.promoters_only);
    }

    #[test]
    fn opening_a_table_makes_nothing_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        let downloads = dir.path().join("Downloads");
        fs::create_dir(&downloads).unwrap();
        let de = table(&downloads, "de_results.csv");
        let explore = dir.path().join("state/explore");

        let session = start(&explore, std::slice::from_ref(&de)).unwrap();
        assert_eq!(session.parent(), Some(explore.as_path()));
        assert_eq!(
            fs::read_dir(&downloads).unwrap().count(),
            1,
            "only the table is in Downloads"
        );
        let link = session.join("de_results.csv");
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        let card = card(&session).unwrap();
        assert!(card.scratch);
        assert_eq!(card.sources, vec![de.clone()]);

        // Not kept: gone without a trace.
        discard(&explore, &session).unwrap();
        assert!(!session.exists());
        assert!(Path::new(&de).is_file(), "the table stays");
    }

    #[test]
    fn keeping_recreates_links_where_and_as_the_user_says() {
        let dir = tempfile::tempdir().unwrap();
        let downloads = dir.path().join("Downloads");
        fs::create_dir(&downloads).unwrap();
        let de = table(&downloads, "de_results.csv");
        let explore = dir.path().join("explore");
        let session = start(&explore, std::slice::from_ref(&de)).unwrap();
        symlink("absent.csv", session.join("missing.csv")).unwrap();
        let matrix = downloads.join("matrix");
        fs::create_dir(&matrix).unwrap();
        fs::write(matrix.join("barcodes.tsv"), "AAAC\n").unwrap();
        symlink(&matrix, session.join("matrix")).unwrap();
        fs::write(session.join("steps.R"), "# steps\n").unwrap();
        let parent = downloads.to_string_lossy().into_owned();

        assert!(keep(&session, &parent, "../x").is_err());
        assert!(keep(&session, session.to_str().unwrap(), "My results").is_err());
        assert!(!session.join("My results").exists());
        let kept = keep(&session, &parent, "My results").unwrap();
        assert_eq!(kept, downloads.join("My results"));
        assert_eq!(
            fs::read_link(kept.join("de_results.csv")).unwrap(),
            Path::new(&de)
        );
        assert_eq!(
            fs::read_link(kept.join("missing.csv")).unwrap(),
            Path::new("absent.csv")
        );
        assert_eq!(fs::read_link(kept.join("matrix")).unwrap(), matrix);
        assert!(
            fs::symlink_metadata(kept.join("steps.R"))
                .unwrap()
                .is_file()
        );
        assert!(!card(&kept).unwrap().scratch);
        assert_eq!(
            card(&session).unwrap().kept,
            Some(kept.to_string_lossy().into_owned())
        );
        let again = keep(&session, &parent, "My results").unwrap_err();
        assert!(again.to_string().contains("already"));

        let absent = downloads.join("absent.csv");
        symlink(&absent, kept.join("counts.csv")).unwrap();
        let counts = table(&downloads, "counts.csv");
        let names = add_tables(&session, std::slice::from_ref(&counts)).unwrap();
        assert_eq!(names, ["counts 2.csv"]);
        for folder in [&session, &kept] {
            assert_eq!(
                fs::read_link(folder.join(&names[0])).unwrap(),
                Path::new(&counts)
            );
        }
        assert_eq!(fs::read_link(kept.join("counts.csv")).unwrap(), absent);

        let more = table(&downloads, "more.csv");
        let names = add_tables(&kept, std::slice::from_ref(&more)).unwrap();
        assert_eq!(names, ["more.csv"]);
        assert_eq!(
            fs::read_link(kept.join(&names[0])).unwrap(),
            Path::new(&more)
        );
    }

    /// Welcome's New Table… starts a session with no table yet, which the
    /// app then types its first into.
    #[test]
    fn a_session_for_a_new_table_starts_with_no_table() {
        let dir = tempfile::tempdir().unwrap();
        let session = start_empty(&dir.path().join("explore")).unwrap();
        let card = card(&session).unwrap();
        assert!(card.scratch);
        assert!(card.tables.is_empty());
        assert!(session.join("results").is_dir());
        // An ordinary start still wants a table.
        assert!(start(&dir.path().join("explore"), &[]).is_err());
    }

    /// A table typed after the session was kept, and a script saved, reach
    /// the kept folder (statistics and graphs, phase 1).
    #[test]
    fn mirror_copies_typed_tables_and_saved_scripts() {
        let dir = tempfile::tempdir().unwrap();
        let de = table(dir.path(), "de.csv");
        let session = start(&dir.path().join("explore"), &[de]).unwrap();
        let kept = keep(&session, dir.path().to_str().unwrap(), "Kept").unwrap();
        fs::create_dir(session.join("tables")).unwrap();
        fs::write(session.join("tables/table-1.tsv"), "\tA\tB\n1\t5.2\t39\n").unwrap();
        fs::create_dir(session.join("scripts")).unwrap();
        fs::write(session.join("scripts/table-1-compare.R"), "# script\n").unwrap();
        mirror(&session).unwrap();
        assert_eq!(
            fs::read_to_string(kept.join("tables/table-1.tsv")).unwrap(),
            "\tA\tB\n1\t5.2\t39\n"
        );
        assert!(kept.join("scripts/table-1-compare.R").is_file());
    }

    /// Renaming a typed table moves its file, keeps steps.R running from
    /// the top, and takes the old copy out of a kept session.
    #[test]
    fn renaming_a_typed_table_moves_it_and_keeps_steps_running() {
        let dir = tempfile::tempdir().unwrap();
        let de = table(dir.path(), "de.csv");
        let session = start(&dir.path().join("explore"), &[de]).unwrap();
        let kept = keep(&session, dir.path().to_str().unwrap(), "Kept").unwrap();
        fs::create_dir(session.join("tables")).unwrap();
        fs::write(session.join("tables/table-1.tsv"), "\tA\tB\n1\t5.2\t39\n").unwrap();
        fs::write(session.join("tables/table-2.tsv"), "\tA\n").unwrap();
        let line = r#"sandhill_quick(jsonlite::fromJSON('{"action":"compare_groups","spec":{"table":"tables/table-1.tsv","groups":["A","B"]}}', simplifyVector = FALSE))"#;
        fs::write(
            session.join("steps.R"),
            format!("source(\".sandhill/quick.R\")\n{line}\n"),
        )
        .unwrap();
        mirror(&session).unwrap();
        assert!(kept.join("tables/table-1.tsv").is_file());

        rename_table(&session, "tables/table-1.tsv", "tables/psa elisa.tsv").unwrap();
        assert!(!session.join("tables/table-1.tsv").exists());
        assert_eq!(
            fs::read_to_string(session.join("tables/psa elisa.tsv")).unwrap(),
            "\tA\tB\n1\t5.2\t39\n"
        );
        let steps = fs::read_to_string(session.join("steps.R")).unwrap();
        assert!(
            steps.contains(r#""table":"tables/psa elisa.tsv""#),
            "{steps}"
        );
        assert!(!steps.contains("table-1.tsv\""), "{steps}");
        assert!(
            steps
                .trim_end()
                .ends_with("the lines above name the new file."),
            "{steps}"
        );
        assert!(!kept.join("tables/table-1.tsv").exists());
        assert!(kept.join("tables/psa elisa.tsv").is_file());

        // Names Sandhill won't make, and one the session has (in any case).
        for bad in [
            "tables/../x.tsv",
            "tables/.hidden.tsv",
            "tables/a/b.tsv",
            "tables/x.csv",
            "elsewhere/x.tsv",
        ] {
            assert!(
                rename_table(&session, "tables/table-2.tsv", bad).is_err(),
                "{bad}"
            );
        }
        assert!(rename_table(&session, "tables/table-2.tsv", "tables/PSA Elisa.tsv").is_err());
        assert!(session.join("tables/table-2.tsv").is_file());
    }

    proptest::proptest! {
        /// A name Sandhill accepts never leaves tables/ or hides itself.
        #[test]
        fn an_accepted_table_name_stays_in_tables(name in "\\PC{0,70}") {
            let file = format!("tables/{name}.tsv");
            if let Some(stem) = typed_table_name(&file) {
                proptest::prop_assert!(!stem.contains('/') && !stem.contains(".."));
                proptest::prop_assert!(!stem.starts_with('.') && !stem.starts_with(' '));
                proptest::prop_assert!(stem.chars().count() <= 60);
            }
        }
    }

    #[test]
    fn mirror_recreates_source_links_without_writing_through_destination_links() {
        let dir = tempfile::tempdir().unwrap();
        let originals = dir.path().join("originals");
        fs::create_dir(&originals).unwrap();
        let de = table(&originals, "de.csv");
        let original = originals.join("untouched.txt");
        fs::write(&original, "original").unwrap();
        let session = start(&dir.path().join("explore"), &[de]).unwrap();
        let kept = keep(&session, dir.path().to_str().unwrap(), "Kept").unwrap();

        fs::create_dir(session.join("results/plots")).unwrap();
        fs::create_dir(session.join("data")).unwrap();
        symlink(&originals, kept.join("data")).unwrap();
        symlink(&originals, kept.join("results/plots")).unwrap();
        for name in ["results/table.xlsx", "steps.R", ".sandhill/quick.R"] {
            symlink(&original, kept.join(name)).unwrap();
        }
        fs::remove_file(kept.join(CARD)).unwrap();
        symlink(&original, kept.join(CARD)).unwrap();
        symlink(&original, kept.join(".sandhill/quick.json.tmp")).unwrap();

        let outputs = [
            ("results/table.xlsx", "new workbook"),
            ("results/plots/plot.svg", "new plot"),
            ("data/sets.gmt", "new gene sets"),
            ("steps.R", "new steps"),
            (".sandhill/quick.R", "new script"),
        ];
        for (name, contents) in outputs {
            fs::write(session.join(name), contents).unwrap();
        }
        symlink(&originals, session.join("results/matrix")).unwrap();
        symlink("absent.csv", session.join("results/missing.csv")).unwrap();
        symlink(&original, kept.join("results/matrix")).unwrap();
        symlink(&original, kept.join("results/missing.csv")).unwrap();

        mirror(&session).unwrap();

        for (name, contents) in outputs {
            let path = kept.join(name);
            assert!(fs::symlink_metadata(&path).unwrap().is_file());
            assert_eq!(fs::read_to_string(path).unwrap(), contents);
        }
        assert_eq!(
            fs::read_link(kept.join("results/matrix")).unwrap(),
            originals
        );
        assert_eq!(
            fs::read_link(kept.join("results/missing.csv")).unwrap(),
            Path::new("absent.csv")
        );
        assert!(fs::symlink_metadata(kept.join(CARD)).unwrap().is_file());
        assert!(!card(&kept).unwrap().scratch);

        let storage = kept.join(".sandhill");
        fs::rename(&storage, kept.join(".sandhill-old")).unwrap();
        symlink(&originals, &storage).unwrap();
        mirror(&session).unwrap();
        assert!(fs::symlink_metadata(&storage).unwrap().is_dir());
        assert!(!card(&kept).unwrap().scratch);

        fs::rename(&kept, dir.path().join("Moved")).unwrap();
        symlink(&originals, &kept).unwrap();
        mirror(&session).unwrap();
        assert_eq!(fs::read_link(&kept).unwrap(), originals);
        assert_eq!(fs::read_to_string(&original).unwrap(), "original");
        assert_eq!(fs::read_dir(&originals).unwrap().count(), 2);
    }

    #[test]
    fn only_tables_are_taken_and_only_sessions_are_discarded() {
        let dir = tempfile::tempdir().unwrap();
        let notes = dir.path().join("notes.pdf");
        fs::write(&notes, "x").unwrap();
        let explore = dir.path().join("explore");
        let err = start(&explore, &[notes.to_string_lossy().into_owned()]).unwrap_err();
        assert!(err.to_string().contains("isn't a table"));
        fs::create_dir_all(&explore).unwrap();
        assert!(discard(&explore, dir.path()).is_err());
    }

    #[test]
    fn names_stay_inside_the_session_folder() {
        let folder = Path::new("/tmp/s");
        assert!(inside(folder, "results/plot.xlsx").is_ok());
        assert!(inside(folder, "../secret.csv").is_err());
        assert!(inside(folder, "/etc/passwd").is_err());
    }
}
