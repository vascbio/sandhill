//! An Explore session packed into one file to send (Juanjose, Q1217,
//! Q1220-Q1225): the session's own plain files (its tables, What we know,
//! the results, `steps.R` and the scripts) in a zip under Sandhill's own
//! name ending, `.sandhill-session`; no data format of its own. The
//! session's folder stays as it is.
//!
//! Opening one unpacks a copy into Sandhill's own storage, as a session not
//! kept yet (Q1222). The same file opened again goes back to that copy, and
//! says what changed when it did (Q1223). A file from a newer Sandhill opens
//! what this one reads, naming what it left out (Q1224).

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use sandhill_proto::{
    FigurePage, OpenedFrom, QuickAgain, QuickCard, QuickCardTable, QuickPackSize, QuickUnpacked,
    SESSION_FILE_EXTENSION,
};

const CARD: &str = ".sandhill/quick.json";
/// What the file says of itself: which Sandhill made it, when, its id.
const MANIFEST: &str = ".sandhill/session-file.json";
/// Sandhill's R for exploring tables, which `steps.R` reads.
const TEMPLATE: &str = ".sandhill/quick.R";
/// The session's folders that go in, besides the files at its top.
const FOLDERS: [&str; 4] = ["tables", "results", "data", "scripts"];
/// The file's own layout; a newer one is read as far as it goes.
const FORMAT: u32 = 1;
/// A file holding more than this is not opened.
const MOST_ENTRIES: usize = 20_000;
const MOST_BYTES: u64 = 4 << 30;
/// This Sandhill's version, which a file names as the one that made it.
const OURS: &str = env!("CARGO_PKG_VERSION");

/// What the file says of itself (`.sandhill/session-file.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Manifest {
    format: u32,
    made_with: String,
    made_on: String,
    id: String,
    name: String,
}

/// Whether `name`, a path inside a session as the file holds it, is one
/// of the files a session file carries: the files at the session's top,
/// those in its tables, results, data and scripts folders (none hidden),
/// the card, the R `steps.R` reads, and the file's own note.
fn carried(name: &str) -> bool {
    if matches!(name, CARD | TEMPLATE | MANIFEST) {
        return true;
    }
    let parts: Vec<&str> = name.split('/').collect();
    if parts
        .iter()
        .any(|p| p.is_empty() || p.starts_with('.') || *p == "..")
    {
        return false;
    }
    parts.len() == 1 || FOLDERS.contains(&parts[0])
}

/// The session's files that go in its file, by their name inside it:
/// those [`carried`] that are files of the session's own, and the tables
/// its card names where they are (a link at the session's top is followed;
/// no other link is). With `strict`, a table the card names that can't be
/// found is an error.
fn files(folder: &Path, card: &QuickCard, strict: bool) -> Result<BTreeMap<String, PathBuf>> {
    let mut out = BTreeMap::new();
    for table in &card.tables {
        let name = table.file.as_str();
        if !carried(name) || matches!(name, CARD | TEMPLATE | MANIFEST) {
            continue;
        }
        let path = super::folder::inside(folder, name)?;
        // Links only at the session's top: those Sandhill made to the tables.
        let followed = !name.contains('/');
        let meta = if followed {
            fs::metadata(&path)
        } else {
            fs::symlink_metadata(&path)
        };
        match meta {
            Ok(meta) if meta.is_file() => {
                out.insert(name.to_string(), path);
            }
            _ if strict => bail!(
                "The table {name} can't be found where it was. Find it, or take it out of the session, before saving it as one file."
            ),
            _ => {}
        }
    }
    for entry in
        fs::read_dir(folder).with_context(|| format!("cannot read {}", folder.display()))?
    {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        // A server export can live in the project. Don't pack earlier
        // exports into it, including the file being replaced.
        if !carried(&name) || sandhill_proto::is_session_file(&name) {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_file() {
            out.insert(name, entry.path());
        } else if kind.is_dir() && FOLDERS.contains(&name.as_str()) {
            walk(folder, &name, &mut out)?;
        }
    }
    let template = folder.join(TEMPLATE);
    if fs::symlink_metadata(&template).is_ok_and(|m| m.is_file()) {
        out.insert(TEMPLATE.to_string(), template);
    }
    Ok(out)
}

/// The files under `rel` in `root`, links and hidden names left out.
fn walk(root: &Path, rel: &str, out: &mut BTreeMap<String, PathBuf>) -> Result<()> {
    for entry in fs::read_dir(root.join(rel))? {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let inner = format!("{rel}/{name}");
        if name.starts_with('.') || sandhill_proto::is_session_file(&name) {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_dir() {
            walk(root, &inner, out)?;
        } else if kind.is_file() {
            out.insert(inner, entry.path());
        }
    }
    Ok(())
}

/// `folder`'s card as the file carries it: no path of the sender's Mac
/// (where the tables were, where the session was kept, a Guide's folder,
/// a gene set file outside the session), and nothing of a file it was
/// itself opened from.
fn packed_card(card: &QuickCard, folder: &Path) -> QuickCard {
    let mut card = card.clone();
    card.scratch = false;
    card.kept = None;
    card.opened_from = None;
    card.sources.clear();
    for table in &mut card.tables {
        if let Some(guide) = table.measure.as_mut().and_then(|m| m.from_guide.as_mut()) {
            guide.folder.clear();
        }
    }
    if let Some(gmt) = card.enrichment.gmt.take() {
        let path = Path::new(&gmt);
        card.enrichment.gmt = if path.is_absolute() {
            path.strip_prefix(folder)
                .ok()
                .map(|p| p.to_string_lossy().into_owned())
        } else {
            Some(gmt)
        };
    }
    card
}

fn read_card(folder: &Path) -> Result<QuickCard> {
    if !fs::symlink_metadata(folder.join(CARD)).is_ok_and(|m| m.is_file()) {
        bail!("Only a session of Explore a Table can be saved as one file.");
    }
    super::folder::card(folder)
}

/// Packs `folder`'s session into `out`; returns what went in.
fn write(folder: &Path, name: &str, out: impl Write + io::Seek) -> Result<QuickPackSize> {
    let card = read_card(folder)?;
    let files = files(folder, &card, true)?;
    let manifest = Manifest {
        format: FORMAT,
        made_with: OURS.to_string(),
        made_on: super::design::today(),
        id: uuid::Uuid::new_v4().simple().to_string(),
        name: name.to_string(),
    };
    let mut zip = ZipWriter::new(out);
    let mut size = QuickPackSize::default();
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .unix_permissions(0o644);
    let add = |zip: &mut ZipWriter<_>, entry: &str, bytes: &[u8]| -> Result<()> {
        zip.start_file(entry, options)?;
        zip.write_all(bytes)?;
        Ok(())
    };
    add(&mut zip, MANIFEST, &serde_json::to_vec_pretty(&manifest)?)?;
    add(
        &mut zip,
        CARD,
        &serde_json::to_vec_pretty(&packed_card(&card, folder))?,
    )?;
    let tables: Vec<&str> = card.tables.iter().map(|t| t.file.as_str()).collect();
    for (entry, path) in &files {
        let meta = fs::metadata(path)?;
        let options = options
            .large_file(meta.len() >= u32::MAX as u64)
            .last_modified_time(crate::archives::zip_time(
                std::os::unix::fs::MetadataExt::mtime(&meta),
            ));
        zip.start_file(entry.as_str(), options)?;
        io::copy(
            &mut File::open(path).with_context(|| format!("cannot read {entry}"))?,
            &mut zip,
        )?;
        if tables.contains(&entry.as_str()) || entry.starts_with("tables/") {
            size.tables += 1;
        } else if entry.starts_with("results/") {
            size.results += 1;
        } else if entry == "steps.R" || entry.starts_with("scripts/") {
            size.scripts += 1;
        }
    }
    let mut out = zip.finish()?;
    out.flush()?;
    size.bytes = out.stream_position()?;
    Ok(size)
}

/// What Save as One File… would put in `folder`'s file, packed in a
/// file of its own that goes at once.
pub fn size(folder: &Path) -> Result<QuickPackSize> {
    let temp = tempfile::tempfile().context("cannot measure the file")?;
    write(folder, "session", BufWriter::new(temp))
}

/// Save as One File in the server chooser, with its replacement decision.
pub(crate) fn save(
    folder: &Path,
    path: &Path,
    replace_mtime_ms: Option<i64>,
) -> Result<sandhill_proto::FileWritten> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(stem)
        .context("A session file's name ends .sandhill-session.")?;
    let parent = path
        .parent()
        .context("the session file needs a containing folder")?;
    if read_card(folder)?.scratch {
        super::folder::refuse_destination_inside_scratch(folder, parent)?;
    }
    crate::files::save_chosen(path, replace_mtime_ms, |out| {
        write(folder, name, BufWriter::new(out))?;
        Ok(())
    })
}

/// Packs `folder`'s session into the file `path` (Q1221), which must end
/// `.sandhill-session` and not be there yet; written whole or not at all.
pub fn pack(folder: &Path, path: &Path) -> Result<QuickPackSize> {
    let (Some(dir), Some(file)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else {
        bail!("{} isn't a file's path", path.display());
    };
    let Some(name) = stem(file) else {
        bail!("A session file's name ends .{SESSION_FILE_EXTENSION}.");
    };
    if !dir.is_dir() {
        bail!("{} isn't a folder", dir.display());
    }
    if fs::symlink_metadata(path).is_ok() {
        bail!("A file named “{file}” is already there. Choose another name.");
    }
    let temp = tempfile::NamedTempFile::new_in(dir).map_err(|err| {
        if matches!(
            err.kind(),
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem
        ) {
            anyhow::anyhow!("Sandhill can't write to this folder. Choose another.")
        } else {
            anyhow::Error::new(err).context(format!("cannot write in {}", dir.display()))
        }
    })?;
    let size = write(folder, name, BufWriter::new(temp.as_file().try_clone()?))?;
    // A file to send: readable as any document, not only by its owner (a
    // temporary file's own).
    fs::set_permissions(
        temp.path(),
        std::os::unix::fs::PermissionsExt::from_mode(0o644),
    )?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(path).map_err(|err| {
        if err.error.kind() == io::ErrorKind::AlreadyExists {
            anyhow::anyhow!("A file named “{file}” is already there. Choose another name.")
        } else {
            anyhow::Error::new(err.error).context("cannot save the file")
        }
    })?;
    Ok(size)
}

/// The session's name a file's name gives: "PSA ELISA" of
/// "PSA ELISA.sandhill-session".
fn stem(file: &str) -> Option<&str> {
    let (stem, ext) = file.rsplit_once('.')?;
    (ext.eq_ignore_ascii_case(SESSION_FILE_EXTENSION) && !stem.trim().is_empty())
        .then_some(stem.trim())
}

fn manifest(zip: &mut ZipArchive<File>) -> Result<Manifest> {
    let not_one =
        "This file isn't a Sandhill session: it has no note of the Sandhill that made it.";
    let mut entry = zip.by_name(MANIFEST).context(not_one)?;
    let mut text = String::new();
    entry
        .by_ref()
        .take(1 << 20)
        .read_to_string(&mut text)
        .context(not_one)?;
    let value: Value = serde_json::from_str(&text).context(not_one)?;
    let field = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let id = field("id");
    if id.is_empty() {
        bail!(not_one);
    }
    Ok(Manifest {
        format: value
            .get("format")
            .and_then(Value::as_u64)
            .map_or(FORMAT, |f| f.min(u32::MAX as u64) as u32),
        made_with: field("made_with"),
        made_on: field("made_on"),
        id,
        name: field("name"),
    })
}

/// `a` is a newer version than `b` (`0.3.0` than `0.1.0`).
fn newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> {
        v.split(['.', '-', '+'])
            .take(3)
            .map(|p| p.parse().unwrap_or(0))
            .collect()
    };
    parts(a) > parts(b)
}

/// The copies of the file `id` already opened: in Sandhill's own storage,
/// and among the kept sessions `kept`.
fn copies(explore: &Path, kept: &[String], id: &str) -> Vec<(PathBuf, QuickCard)> {
    let mut folders: Vec<PathBuf> = fs::read_dir(explore)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| e.path())
        .collect();
    folders.extend(kept.iter().map(PathBuf::from));
    let mut found: Vec<(PathBuf, QuickCard)> = Vec::new();
    for folder in folders {
        if found.iter().any(|(f, _)| *f == folder) {
            continue;
        }
        let Ok(card) = read_card(&folder) else {
            continue;
        };
        if card.opened_from.as_ref().is_some_and(|from| from.id == id) {
            found.push((folder, card));
        }
    }
    found
}

/// Opens the session file `file` (Q1222-Q1224): unless `fresh`, the copy
/// opened before, saying whether it changed since; else a new copy
/// unpacked into `explore`, Sandhill's own storage, as a session not kept.
pub fn unpack(explore: &Path, file: &Path, fresh: bool, kept: &[String]) -> Result<QuickUnpacked> {
    let opened = File::open(file).with_context(|| format!("cannot open {}", file.display()))?;
    let mut zip = ZipArchive::new(opened)
        .context("This file isn't a Sandhill session: it can't be read as one.")?;
    let manifest = manifest(&mut zip)?;
    let named = file
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(stem)
        .map(str::to_owned)
        .unwrap_or_else(|| manifest.name.clone());
    let copies = copies(explore, kept, &manifest.id);
    // A second copy beside the first: "PSA ELISA 2".
    let mut name = named.clone();
    if !copies.is_empty() {
        let taken: Vec<String> = copies
            .iter()
            .filter_map(|(_, c)| c.opened_from.as_ref().map(|f| f.name.clone()))
            .collect();
        name = (2..)
            .map(|n| format!("{named} {n}"))
            .find(|n| !taken.contains(n))
            .unwrap_or(named);
    }
    // The latest copy, the one in Sandhill's storage first (its project is
    // the one open).
    let latest = copies.iter().max_by_key(|(_, card)| {
        (
            card.opened_from.as_ref().map_or(0, |f| f.opened_at),
            card.scratch,
        )
    });
    if !fresh && let Some((folder, card)) = latest {
        let from = card.opened_from.clone().unwrap_or_default();
        let now = parts(folder, card)?;
        let changed = changed(&from.parts, &now);
        return Ok(QuickUnpacked {
            folder: folder.to_string_lossy().into_owned(),
            again: Some(if changed.is_empty() {
                QuickAgain::Same
            } else {
                QuickAgain::Changed {
                    opened_on: from.opened_on,
                    changed,
                    fresh: name,
                }
            }),
        });
    }
    fs::create_dir_all(explore).context("cannot make Sandhill's explore folder")?;
    let id = uuid::Uuid::new_v4().simple().to_string();
    let staging = explore.join(format!(".opening-{id}"));
    let folder = explore.join(&id);
    let made = (|| -> Result<()> {
        let skipped = extract(&mut zip, &staging)?;
        let text = fs::read(staging.join(CARD))
            .context("This file has no What we know card, so it can't be opened as a session.")?;
        let value: Value = serde_json::from_slice(&text)
            .context("This file's What we know card can't be read.")?;
        let (mut card, mut left_out) = lenient(value)?;
        if skipped > 0 {
            left_out.push(if skipped == 1 {
                "1 file this Sandhill does not use".to_string()
            } else {
                format!("{skipped} files this Sandhill does not use")
            });
        }
        fs::create_dir_all(staging.join("results"))?;
        fs::rename(&staging, &folder).context("cannot open the session")?;
        card.scratch = true;
        card.kept = None;
        card.sources.clear();
        card.opened_from = Some(OpenedFrom {
            file: file.to_string_lossy().into_owned(),
            id: manifest.id.clone(),
            name,
            made_on: manifest.made_on.clone(),
            made_with: manifest.made_with.clone(),
            opened_on: super::design::today(),
            opened_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64),
            newer: manifest.format > FORMAT || newer(&manifest.made_with, OURS),
            left_out,
            parts: BTreeMap::new(),
        });
        let parts = parts(&folder, &card)?;
        if let Some(from) = card.opened_from.as_mut() {
            from.parts = parts;
        }
        super::folder::save_card(&folder, &card)
    })();
    if let Err(err) = made {
        let _ = fs::remove_dir_all(&staging);
        let _ = fs::remove_dir_all(&folder);
        return Err(err);
    }
    Ok(QuickUnpacked {
        folder: folder.to_string_lossy().into_owned(),
        again: None,
    })
}

/// Writes the files a session file carries into the new folder `to`,
/// refusing any name that reaches outside it and making no links. Returns
/// how many files it left out ([`carried`]).
fn extract(zip: &mut ZipArchive<File>, to: &Path) -> Result<usize> {
    if zip.len() > MOST_ENTRIES {
        bail!("This file holds more than {MOST_ENTRIES} files; it was not opened.");
    }
    fs::create_dir(to).with_context(|| format!("cannot make {}", to.display()))?;
    let mut total = 0u64;
    let mut skipped = 0;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let Some(path) = entry.enclosed_name() else {
            bail!(
                "This file holds a name that reaches outside the session ({}); it was not opened.",
                entry.name().unwrap_or_default()
            );
        };
        if entry.is_dir() {
            continue;
        }
        let name: Vec<String> = path
            .components()
            .map(|c| match c {
                Component::Normal(n) => n.to_string_lossy().into_owned(),
                _ => String::new(),
            })
            .collect();
        let name = name.join("/");
        if name.starts_with("__MACOSX/") {
            continue;
        }
        if entry.is_symlink() || !carried(&name) {
            skipped += 1;
            continue;
        }
        let dest = to.join(&path);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = crate::archives::create_new(&dest)
            .with_context(|| format!("This file holds {name} twice; it was not opened."))?;
        let room = MOST_BYTES - total;
        total += io::copy(&mut entry.by_ref().take(room + 1), &mut out)?;
        if total > MOST_BYTES {
            bail!("This file unpacks to more than 4 GB; it was not opened.");
        }
    }
    Ok(skipped)
}

/// The card in a file, read as far as this Sandhill reads it (Q1224): a
/// table's or a figure page's settings it can't read are left out, each
/// entry alone, then the session's own; and settings it doesn't know are
/// named. Returns the card and what was left out, in plain words.
pub fn lenient(value: Value) -> Result<(QuickCard, Vec<String>)> {
    let Value::Object(mut map) = value else {
        bail!("This file's What we know card can't be read.");
    };
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut lost: Vec<String> = Vec::new();
    if let Some(Value::Array(tables)) = map.get_mut("tables") {
        tables.retain_mut(|t| {
            let owner = format!(
                "the table {}",
                t.get("file")
                    .and_then(Value::as_str)
                    .map(shown_name)
                    .unwrap_or_else(|| entry_name(t, "a table"))
            );
            match readable::<QuickCardTable>(t, &["name", "file", "kind", "sheet"]) {
                Some(0) => true,
                Some(n) => {
                    *counts.entry(owner).or_default() += n;
                    true
                }
                None => {
                    lost.push(format!("what was known about {owner}"));
                    false
                }
            }
        });
    }
    if let Some(Value::Array(pages)) = map.get_mut("pages") {
        pages.retain_mut(|p| {
            let owner = entry_name(p, "a figure page");
            match readable::<FigurePage>(p, &["name", "width_mm", "columns", "text_pt"]) {
                Some(0) => true,
                Some(n) => {
                    *counts.entry(owner).or_default() += n;
                    true
                }
                None => {
                    lost.push(owner);
                    false
                }
            }
        });
    }
    let keys: Vec<String> = map
        .keys()
        .filter(|k| !matches!(k.as_str(), "tables" | "pages"))
        .cloned()
        .collect();
    for key in keys {
        let mut alone = Map::new();
        alone.insert("tables".into(), Value::Array(Vec::new()));
        alone.insert(key.clone(), map[&key].clone());
        if serde_json::from_value::<QuickCard>(Value::Object(alone)).is_err() {
            map.remove(&key);
            *counts.entry("the session".into()).or_default() += 1;
        }
    }
    let file = Value::Object(map);
    let card: QuickCard = serde_json::from_value(file.clone())
        .context("This file's What we know card can't be read.")?;
    let read = serde_json::to_value(&card)?;
    let mut unknown = Vec::new();
    not_read(&file, &read, &mut Vec::new(), &mut unknown);
    for path in unknown {
        let owner = match (path.first().map(String::as_str), path.get(1)) {
            (Some("tables"), Some(i)) => format!(
                "the table {}",
                i.parse::<usize>()
                    .ok()
                    .and_then(|i| card.tables.get(i))
                    .map_or_else(|| "a table".to_string(), |t| shown_name(&t.file))
            ),
            (Some("pages"), Some(i)) => i
                .parse::<usize>()
                .ok()
                .and_then(|i| card.pages.get(i))
                .map_or_else(|| "a figure page".to_string(), |p| p.name.clone()),
            _ => "the session".to_string(),
        };
        *counts.entry(owner).or_default() += 1;
    }
    let mut left_out: Vec<String> = counts
        .into_iter()
        .map(|(owner, n)| {
            if n == 1 {
                format!("1 setting of {owner}")
            } else {
                format!("{n} settings of {owner}")
            }
        })
        .collect();
    left_out.extend(lost);
    Ok((card, left_out))
}

/// A table's name as the session's pills show it: its file's, a typed
/// table's without `.tsv` ("psa-elisa", "dose.csv").
fn shown_name(file: &str) -> String {
    let name = file.rsplit('/').next().unwrap_or(file);
    match file.strip_prefix("tables/") {
        Some(_) => name.strip_suffix(".tsv").unwrap_or(name).to_string(),
        None => name.to_string(),
    }
}

fn entry_name(entry: &Value, otherwise: &str) -> String {
    entry
        .get("name")
        .and_then(Value::as_str)
        .filter(|n| !n.is_empty())
        .unwrap_or(otherwise)
        .to_string()
}

/// Makes `entry` read as a `T`, leaving out the fewest of its settings:
/// none, the one that stops it, or all but `keep`. How many it left out;
/// `None` when it can't be read even so.
fn readable<T: DeserializeOwned>(entry: &mut Value, keep: &[&str]) -> Option<usize> {
    if serde_json::from_value::<T>(entry.clone()).is_ok() {
        return Some(0);
    }
    let Value::Object(map) = entry else {
        return None;
    };
    let keys: Vec<String> = map
        .keys()
        .filter(|k| !keep.contains(&k.as_str()))
        .cloned()
        .collect();
    for key in &keys {
        let mut fewer = map.clone();
        fewer.remove(key);
        if serde_json::from_value::<T>(Value::Object(fewer.clone())).is_ok() {
            *map = fewer;
            return Some(1);
        }
    }
    let kept: Map<String, Value> = map
        .iter()
        .filter(|(k, _)| keep.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if serde_json::from_value::<T>(Value::Object(kept.clone())).is_ok() {
        let n = map.len() - kept.len();
        *map = kept;
        return Some(n);
    }
    None
}

/// The paths of the settings in `file` that reading it as a card dropped:
/// keys holding something that `read` has no key for.
fn not_read(file: &Value, read: &Value, at: &mut Vec<String>, out: &mut Vec<Vec<String>>) {
    match (file, read) {
        (Value::Object(file), Value::Object(read)) => {
            for (key, value) in file {
                at.push(key.clone());
                match read.get(key) {
                    Some(read) => not_read(value, read, at, out),
                    None if !empty(value) => out.push(at.clone()),
                    None => {}
                }
                at.pop();
            }
        }
        (Value::Array(file), Value::Array(read)) if file.len() == read.len() => {
            for (i, (file, read)) in file.iter().zip(read).enumerate() {
                at.push(i.to_string());
                not_read(file, read, at, out);
                at.pop();
            }
        }
        _ => {}
    }
}

/// Nothing a reader would miss: what a card leaves out when it is empty.
fn empty(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => true,
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        _ => false,
    }
}

/// The copy's parts as they are, each a hash: its tables, What we know,
/// the results (`steps.R`, and which files `results/` holds) and the
/// scripts.
fn parts(folder: &Path, card: &QuickCard) -> Result<BTreeMap<String, String>> {
    let mut hashes: BTreeMap<&str, Sha256> = BTreeMap::new();
    for (name, path) in files(folder, card, false)? {
        let part = if name == TEMPLATE {
            // Sandhill's own R, written again by each run.
            continue;
        } else if name == "steps.R" || name.starts_with("results/") {
            "results"
        } else if name.starts_with("scripts/") {
            "scripts"
        } else {
            "tables"
        };
        let hash = hashes.entry(part).or_default();
        hash.update(name.as_bytes());
        hash.update([0]);
        // A result is drawn again, as it was, each time its session opens
        // in R (a PDF's bytes name the moment): the results changed when
        // steps.R did, or a result came or went, not when one was drawn
        // again.
        if name.starts_with("results/") {
            continue;
        }
        let mut input = File::open(&path)?;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let n = input.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
        }
        hash.update([0]);
    }
    hashes
        .entry("answers")
        .or_default()
        .update(serde_json::to_vec(&packed_card(card, folder))?);
    Ok(hashes
        .into_iter()
        .map(|(part, hash)| {
            (
                part.to_string(),
                hash.finalize()
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>(),
            )
        })
        .collect())
}

/// What changed between the parts as opened and as they are now, in
/// plain words, in the session's order.
fn changed(then: &BTreeMap<String, String>, now: &BTreeMap<String, String>) -> Vec<String> {
    [
        ("tables", "the tables"),
        ("answers", "What we know"),
        ("results", "the results"),
        ("scripts", "the scripts"),
    ]
    .into_iter()
    .filter(|(part, _)| then.get(*part) != now.get(*part))
    .map(|(_, words)| words.to_string())
    .collect()
}

#[cfg(test)]
mod tests;
