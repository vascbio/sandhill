//! What a step makes, kept beside what it made before until all of it is
//! there (Juanjose, 2026-12-23, `docs/design/guide-background-plan.md`,
//! "Old results stay whole").
//!
//! R and Python write into a folder of the run's own in the project,
//! `.sandhill/staged/<name>/results/…`. Whoever writes the record has the
//! files looked at, writes the new record there too, and says that it is
//! ready. From then on nothing more needs room on the disk: every file is
//! renamed into its place, the record last. Whatever stops that in between,
//! the next to take the record's lock finishes it. Until it is ready,
//! nothing that was saved has changed.

use std::collections::BTreeSet;
use std::ffi::CString;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, Result, bail, ensure};
use sandhill_proto::{GUIDED_RECORD, QuickRequest, QuickResult};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::answer::Said;
use super::run::{FIGURES, FigureTarget, SC_GENESETS};
use super::{guided, own, record, space};
use crate::files::write_atomic;

const STAGED: &str = ".sandhill/staged";
const RESULTS: &str = "results";
/// Says which files are ready, once they all are.
const READY: &str = "ready.json";
/// The new record, among them.
const RECORD: &str = "analysis.json";

/// The folders that a run or a request of this daemon still has.
static IN_USE: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

#[derive(Serialize, Deserialize)]
struct Ready {
    files: Vec<String>,
    /// The record that the new one is made from, by what it held.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    record: Option<String>,
}

/// The folder of one run, or of one request that a window waits for.
#[derive(Clone, Debug)]
pub(crate) struct Stage {
    root: PathBuf,
    dir: PathBuf,
}

/// What a request writes into the project besides its figures.
struct Writes<'a> {
    /// Full names of files and folders.
    to: Vec<&'a mut String>,
    /// Those that are there already are replaced.
    replaces: Vec<String>,
    /// The cells that it reads, about as large as the ones it saves.
    cells: Option<String>,
}

/// `None` for a request that saves nothing of its own.
fn writes(request: &mut QuickRequest) -> Option<Writes<'_>> {
    use QuickRequest as R;
    let mut cells = None;
    // Its files have names of their own each time.
    let mut anew = false;
    let to: Vec<&mut String> = match request {
        R::ScQuality { output, .. } | R::ScQualityPython { output, .. } => vec![output],
        R::ScNormalisePython { input, output, .. }
        | R::ScClusterPython { input, output, .. }
        | R::ScCluster { input, output, .. }
        | R::ScNames { input, output, .. }
        | R::ScNamesPython { input, output, .. } => {
            cells = Some(input.clone());
            vec![output]
        }
        // Into the results folder that it is given.
        R::ScMarkers { .. } | R::ScMarkersPython { .. } => Vec::new(),
        R::ScCompare {
            output, directory, ..
        } => vec![output, directory],
        R::ScComparePython { directory, .. }
        | R::ScPathways { directory, .. }
        | R::ScPathwaysPython { directory, .. } => vec![directory],
        R::Differential { settings, .. } => {
            anew = true;
            vec![&mut settings.directory]
        }
        R::Enrich { settings, .. } => {
            anew = true;
            vec![&mut settings.directory]
        }
        R::AtacNearby { settings, .. } => vec![&mut settings.directory],
        R::AtacMotifs { settings, .. } => vec![&mut settings.directory],
        R::QpcrCompare { settings, .. } => vec![&mut settings.file],
        R::CombineCounts { file, .. } => vec![file],
        R::Workbook { path, .. } => vec![path],
        R::CompareGroups { spec, .. } => {
            let figure = spec.figure.as_mut().map(|figure| &mut figure.file);
            spec.output.iter_mut().chain(figure).collect()
        }
        R::FigurePage { spec } => {
            let figure = spec.figure.as_mut().map(|figure| &mut figure.file);
            figure.into_iter().collect()
        }
        R::Sheets { .. }
        | R::Load { .. }
        | R::LoadGeoCounts { .. }
        | R::Plot { .. }
        | R::Pairs { .. }
        | R::Factors { .. }
        | R::DeCoefficients { .. }
        | R::Symbols { .. }
        | R::Quality { .. }
        | R::ScRead { .. }
        | R::ScSuggestScsa { .. } => return None,
    };
    let replaces = to.iter().filter(|_| !anew).map(|to| to.to_string());
    Some(Writes {
        replaces: replaces.collect(),
        to,
        cells,
    })
}

impl Stage {
    /// The folder `name` of the project at `root`. It is made by
    /// [`Stage::begin`], when something is written.
    pub fn new(root: &Path, name: &str) -> Self {
        let root = root.canonicalize().unwrap_or_else(|_| root.to_owned());
        Self {
            dir: root.join(STAGED).join(name),
            root,
        }
    }

    /// What a daemon that keeps its state in `state` calls the folder of
    /// `id`: it only ever clears away its own, as another device's daemon
    /// may be at work in the same project.
    pub fn name(state: &Path, id: &str) -> String {
        let number = state.metadata().map_or(0, |at| at.ino());
        let whose = format!("{number} {}", state.display());
        format!("{}-{id}", &record::digest(whose.as_bytes())[..12])
    }

    /// Whether the folder is still wanted when this daemon tidies up.
    pub fn in_use(&self, in_use: bool) {
        let mut all = IN_USE.lock().unwrap();
        if in_use {
            all.insert(self.dir.clone());
        } else {
            all.remove(&self.dir);
        }
    }

    fn put(&self, name: &mut String) {
        // The project's folder may have been reached through a link.
        let real = Path::new(name.as_str());
        let inside = real.strip_prefix(&self.root).ok().or_else(|| {
            let above = |path: &&Path| path.canonicalize().is_ok_and(|at| at == self.root);
            real.strip_prefix(real.ancestors().find(above)?).ok()
        });
        if let Some(inside) = inside {
            *name = self.dir.join(inside).to_string_lossy().into_owned();
        }
    }

    /// Whether the results folder is a disk of its own, where nothing
    /// can be renamed from here: R writes straight there, as it always did.
    pub fn apart(&self) -> bool {
        let disk = |at: &Path| fs::metadata(at).ok().map(|at| at.dev());
        let results = disk(&self.root.join(RESULTS));
        results.is_some() && results != disk(&self.root.join(".sandhill"))
    }

    /// Has `request`, with full names, and its figures written here.
    /// Whether there is anything to write; the reason when the disk clearly
    /// has no room for it beside what is there.
    pub fn redirect(
        &self,
        request: &mut QuickRequest,
        figures: Option<&mut FigureTarget>,
    ) -> Result<bool> {
        let mut any = false;
        self.storage()?;
        if self.apart() {
            return Ok(false);
        }
        if let Some(writes) = writes(request) {
            any = true;
            let there: u64 = writes.replaces.iter().map(|at| size(Path::new(at))).sum();
            let cells = writes.cells.map_or(0, |at| size(Path::new(&at)));
            // Without an earlier result, the cells that are read tell
            // little: only half of them is counted on.
            self.room(if there > 0 { there } else { cells / 2 })?;
            for to in writes.to {
                self.unlocked(to)?;
                self.put(to);
            }
        }
        if let Some(figures) = figures {
            any = true;
            let free = self.unlocked(&figures.directory);
            if let Err(err) = free.and_then(|()| figures_free(figures)) {
                // As R says it of a figure that it couldn't draw.
                let label = figures.plot.as_ref().map(|(_, label)| label);
                let label = label.map(|label| format!("{label} was not drawn. "));
                bail!("{}{err}", label.unwrap_or_default());
            }
            self.put(&mut figures.directory);
        }
        if any {
            self.begin()?;
        }
        Ok(any)
    }

    /// Where to write what replaces the files in `folders`, for a program
    /// that isn't asked through a request: here, or in the project itself
    /// when its results are a disk of their own.
    pub fn place(&self, folders: &[&str]) -> Result<&Path> {
        self.storage()?;
        if self.apart() {
            return Ok(&self.root);
        }
        let there = folders.iter().map(|folder| self.root.join(folder));
        self.room(there.clone().map(|at| size(&at)).sum())?;
        for to in there {
            self.unlocked(&to.to_string_lossy())?;
        }
        self.begin()?;
        Ok(&self.dir)
    }

    /// Whether what goes to `to` can be put there. R isn't asked otherwise.
    fn unlocked(&self, to: &str) -> Result<()> {
        let to = Path::new(to);
        let folder = to.ancestors().find(|at| at.is_dir());
        let locked = [Some(to).filter(|to| to.is_file()), folder]
            .into_iter()
            .flatten()
            .find(|at| !writable(at));
        if let Some(locked) = locked {
            let inside = locked.strip_prefix(&self.root).unwrap_or(locked);
            bail!(
                "Sandhill could not write to {}: it is locked, or not yours to change. Nothing \
                 already saved was changed. Unlock it, then run the step again.",
                inside.display()
            );
        }
        Ok(())
    }

    /// Whether `bytes` still fit on the disk.
    fn room(&self, bytes: u64) -> Result<()> {
        let Ok(free) = own::free_mb(&self.root) else {
            return Ok(());
        };
        let need = bytes.div_ceil(1_000_000).max(LEAST_MB);
        ensure!(
            free >= need,
            "{NO_ROOM} This step needs about {} beside the results you have, which stay until \
             the new ones are complete, and {} are free. Nothing already saved was changed. Make room, then \
             run the step again.",
            space::size(need, true),
            space::size(free, false)
        );
        Ok(())
    }

    /// Where R and Python find the project's folders for what they write.
    pub fn folder(&self) -> &Path {
        &self.dir
    }

    /// Where the gene sets are that every run reads, which are no result.
    pub fn genesets(&self) -> PathBuf {
        self.root.join(SC_GENESETS)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Whether anything was written here, or is about to be.
    pub fn begun(&self) -> bool {
        self.dir.is_dir()
    }

    /// The analysis's own folder. A project that is gone isn't made again.
    fn storage(&self) -> Result<()> {
        let storage = self.root.join(".sandhill");
        match fs::create_dir(&storage) {
            Err(err) if err.kind() != ErrorKind::AlreadyExists => {
                Err(err).context("The analysis's folder can't be written to")
            }
            _ => real_folder(&storage).map(|_| ()),
        }
    }

    pub(super) fn begin(&self) -> Result<()> {
        self.storage()?;
        self.in_use(true);
        real_folder(&self.root.join(STAGED))?;
        fs::create_dir_all(self.dir.join(FIGURES)).context("cannot make room for the results")?;
        // Nobody's git takes it along in the meantime.
        let _ = fs::write(self.dir.join(".gitignore"), "*\n");
        // Where Python keeps its lock beside the results.
        fs::create_dir_all(self.dir.join(".sandhill"))?;
        Ok(())
    }

    /// What R or Python said, with the files where they will be.
    pub fn said(&self, said: Said) -> Said {
        let here = format!("{}/", self.dir.display());
        let there = format!("{}/", self.root.display());
        let plain = |text: &str| text.replace(&here, &there);
        match said {
            Said::Reply(mut reply) => {
                each_text(&mut reply, &|text| {
                    if text.contains(&here) {
                        *text = plain(text);
                    }
                });
                Said::Reply(reply)
            }
            Said::Error(message) => Said::Error(plain(&message)),
        }
    }

    /// Whether everything that `result` names is here and whole. R says
    /// nothing when the disk was full as it closed a small file or drew a
    /// figure.
    pub fn check(&self, request: &QuickRequest, result: &QuickResult) -> Result<()> {
        if self.apart() {
            return Ok(());
        }
        let mut made: Vec<(&str, Option<u64>)> = result
            .figures
            .iter()
            .map(|figure| (figure.file.as_str(), None))
            .collect();
        if writes(&mut request.clone()).is_some() {
            let tables = result.tables.iter().chain(&result.table);
            let tables = tables.chain(result.differential.iter().map(|made| &made.table));
            made.extend(tables.map(|table| (table.file.as_str(), Some(table.rows))));
            let outputs = result.facts["outputs"].as_array();
            let outputs = outputs.into_iter().flatten().filter_map(Value::as_str);
            made.extend(
                outputs
                    .filter(|file| !Path::new(file).starts_with(SC_GENESETS))
                    .map(|file| (file, None)),
            );
        }
        for (file, rows) in made {
            let whole = whole(&self.dir.join(file), rows)
                .with_context(|| format!("{file} can't be read back"))?;
            ensure!(whole, "{file} wasn't saved whole.");
        }
        for file in self.files()? {
            ensure!(
                whole(&self.dir.join(&file), None)?,
                "{file} wasn't saved whole."
            );
        }
        Ok(())
    }

    /// The plain words for `why` a request failed, when that is the disk.
    /// Not every error of R's names it.
    pub fn full(&self, why: &str) -> Option<String> {
        let little = || own::free_mb(&self.root).is_ok_and(|free| free < LEAST_MB);
        let full = why.contains("No space left on device") || little();
        (full && !why.starts_with(NO_ROOM)).then(|| {
            "The disk is full, so the new results couldn't be saved. Nothing already saved was \
             changed. Make room, then run the step again."
                .to_owned()
        })
    }

    /// A figure couldn't be drawn to its end: what there is of it goes, and
    /// the step's others stay.
    pub fn drop_halves(&self) {
        for file in self.files().unwrap_or_default() {
            let at = self.dir.join(file);
            if !whole(&at, None).unwrap_or(false) {
                let _ = fs::remove_file(at);
            }
        }
    }

    /// The files here, by their names in the project, in one order.
    fn files(&self) -> Result<Vec<String>> {
        let mut files = Vec::new();
        list(&self.dir, Path::new(RESULTS), &mut files)?;
        files.sort();
        Ok(files)
    }

    /// Puts everything that is here into its place, and `record` over the
    /// analysis's. The caller holds the record's lock and has had the files
    /// looked at ([`Stage::check`]).
    pub fn publish(&self, record: Option<&[u8]>) -> Result<()> {
        let files = self.files()?;
        for file in &files {
            settled(&self.dir.join(file), &self.root.join(file))
                .with_context(|| format!("{file} can't be put in its place"))?;
        }
        let before = match record {
            Some(record) => {
                let new = self.dir.join(RECORD);
                step()?;
                fs::write(&new, record).context("cannot save the analysis")?;
                let there = self.root.join(GUIDED_RECORD);
                settled(&new, &there).context("cannot save the analysis")?;
                Some(record::digest(&fs::read(&there)?))
            }
            None => None,
        };
        let ready = Ready {
            files,
            record: before,
        };
        step()?;
        write_atomic(&self.dir.join(READY), &serde_json::to_vec(&ready)?)?;
        settle(&self.root, &self.dir)
    }

    /// The same for a request that changes no analysis's record.
    pub fn publish_alone(&self) -> Result<()> {
        if self.begun() {
            let _lock = guided::record_lock(&self.root)?;
            self.publish(None)?;
        }
        Ok(())
    }

    /// The files are not wanted, or are all in their places.
    pub fn discard(&self) {
        self.in_use(false);
        if !self.dir.join(READY).exists() {
            remove(&self.dir);
        }
    }
}

/// Every step's figures and small tables.
const LEAST_MB: u64 = 20;
const NO_ROOM: &str = "There isn't enough room on the disk.";

/// Moves what is ready in `dir` to where it goes in `root`, or what is
/// left of it.
fn settle(root: &Path, dir: &Path) -> Result<()> {
    let ready: Ready = serde_json::from_slice(&fs::read(dir.join(READY))?)?;
    for file in &ready.files {
        put(&dir.join(file), &root.join(file))?;
    }
    if let Some(before) = ready.record {
        let there = root.join(GUIDED_RECORD);
        // An older Sandhill, which knows nothing of this folder, may have
        // saved the record since: its own stays.
        if fs::read(&there).is_ok_and(|now| record::digest(&now) == before) {
            put(&dir.join(RECORD), &there)?;
        }
    }
    step()?;
    // Last, so that whatever is left of the folder can go at any time.
    remove(&dir.join(RESULTS));
    remove(dir);
    Ok(())
}

fn put(from: &Path, to: &Path) -> Result<()> {
    step()?;
    match fs::rename(from, to) {
        Err(err) if err.kind() == ErrorKind::NotFound && !from.exists() => Ok(()),
        moved => moved.with_context(|| format!("{} can't be put in its place", to.display())),
    }
}

/// Finishes what was ready in the project at `root`. For whoever has just
/// taken the record's lock.
pub(crate) fn recover(root: &Path) -> Result<()> {
    for dir in folders(root) {
        if dir.join(READY).is_file() {
            settle(root, &dir).context("The last step's results couldn't be put in place.")?;
        }
    }
    Ok(())
}

/// The project at `root` has been opened: what a daemon that ended left in
/// it is finished or cleared away. `mine` is as in [`tidy`].
pub(crate) fn opened(root: &Path, mine: &str) {
    let ready = |dir: &PathBuf| dir.join(READY).is_file();
    let left = folders(root);
    if left.iter().any(ready) {
        // Taking the lock finishes it.
        if let Err(err) = guided::record_lock(root) {
            tracing::warn!("{}: {err:#}", root.display());
        }
    }
    if !left.is_empty() {
        tidy(root, mine);
    }
}

/// Clears away what the daemon that names its folders like `mine` left
/// unfinished. Its live runs keep theirs.
fn tidy(root: &Path, mine: &str) {
    let Ok(root) = root.canonicalize() else {
        return;
    };
    let whose = mine.split('-').next().unwrap_or(mine);
    let in_use = IN_USE.lock().unwrap();
    for dir in folders(&root) {
        let name = dir.file_name().and_then(|name| name.to_str());
        let own = name.and_then(|name| name.split_once('-'));
        if own.is_some_and(|(owner, id)| owner == whose && id.len() == 32)
            && !in_use.contains(&dir)
            && !dir.join(READY).exists()
        {
            remove(&dir);
        }
    }
}

fn folders(root: &Path) -> Vec<PathBuf> {
    let all = root.join(STAGED);
    if !all.symlink_metadata().is_ok_and(|at| at.is_dir()) {
        return Vec::new();
    }
    let mut folders: Vec<_> = fs::read_dir(all)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect();
    folders.sort();
    folders
}

fn remove(dir: &Path) {
    match fs::remove_dir_all(dir) {
        Err(err) if err.kind() != ErrorKind::NotFound => {
            tracing::warn!("cannot remove {}: {err}", dir.display());
        }
        _ => {}
    }
    // The last one takes the folder of them all along.
    if dir.parent().is_some_and(|all| all.ends_with(STAGED)) {
        let _ = fs::remove_dir(dir.parent().unwrap_or(dir));
    }
}

/// A folder that is really there, not a link to one; `None` without one.
fn real_folder(at: &Path) -> Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(at) {
        Ok(found) if found.is_dir() => Ok(Some(found)),
        Ok(_) => bail!("{} isn't a folder.", at.display()),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err).with_context(|| format!("cannot read {}", at.display())),
    }
}

/// `new` is on the disk, may be read by whoever could read what is at `to`
/// now, and nothing is in its way there.
fn settled(new: &Path, to: &Path) -> Result<()> {
    let above = to.parent().context("no folder")?;
    fs::create_dir_all(above)?;
    let there = fs::metadata(above)?;
    ensure!(
        there.is_dir() && !there.permissions().readonly(),
        "{} can't be written to.",
        above.display()
    );
    step()?;
    let file = File::open(new)?;
    ensure!(
        file.metadata()?.dev() == there.dev(),
        "{} is on another disk than the analysis.",
        above.display()
    );
    match fs::symlink_metadata(to) {
        Ok(old) if old.is_file() => {
            // One that is locked or read-only is kept, as when R wrote on it.
            OpenOptions::new()
                .append(true)
                .open(to)
                .with_context(|| format!("{} can't be written to.", to.display()))?;
            file.set_permissions(old.permissions())?;
        }
        // The link goes, and what it led to stays.
        Ok(link) if link.is_symlink() && !to.is_dir() => {}
        Ok(_) => bail!("{} isn't a file.", to.display()),
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(err) => return Err(err.into()),
    }
    file.sync_all()?;
    Ok(())
}

/// Whether no folder has the name of a figure that is to be drawn.
fn figures_free(figures: &FigureTarget) -> Result<()> {
    let name = figures.plot.as_ref().map(|(name, _)| name);
    let ours = |stem: &str| match (stem.strip_prefix(figures.prefix), name) {
        (Some(rest), Some(name)) => rest.strip_prefix('-') == Some(name),
        (Some(rest), None) => rest.starts_with('-'),
        (None, _) => false,
    };
    for at in fs::read_dir(&figures.directory)
        .into_iter()
        .flatten()
        .flatten()
    {
        let at = at.path();
        let stem = at.file_stem().and_then(|stem| stem.to_str());
        if stem.is_some_and(ours) && at.is_dir() {
            let file = at.file_name().unwrap_or_default().to_string_lossy();
            bail!("Could not save the figure {file}: a folder has its name.");
        }
    }
    Ok(())
}

fn writable(at: &Path) -> bool {
    let Ok(at) = CString::new(at.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: the path ends in a NUL, and nothing is kept of it.
    unsafe { libc::access(at.as_ptr(), libc::W_OK) == 0 }
}

fn list(dir: &Path, at: &Path, files: &mut Vec<String>) -> Result<()> {
    let entries = match fs::read_dir(dir.join(at)) {
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    for entry in entries {
        let entry = entry?;
        let at = at.join(entry.file_name());
        // What R and Python write beside a file first starts with a dot.
        if entry.file_name().as_encoded_bytes().starts_with(b".") {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_dir() {
            list(dir, &at, files)?;
        } else {
            ensure!(kind.is_file(), "{} isn't a file.", at.display());
            files.push(at.to_str().context("a file's name can't be read")?.into());
        }
    }
    Ok(())
}

/// What a file, or everything in a folder, takes up.
fn size(at: &Path) -> u64 {
    let Ok(found) = fs::symlink_metadata(at) else {
        return 0;
    };
    if !found.is_dir() {
        return found.len();
    }
    let entries = fs::read_dir(at).into_iter().flatten().flatten();
    entries.map(|entry| size(&entry.path())).sum()
}

/// Whether the file at `at` has its end, and a table its `rows`. Cells are
/// read back by R itself, and Python says when it couldn't write.
fn whole(at: &Path, rows: Option<u64>) -> Result<bool> {
    let mut file = File::open(at)?;
    ensure!(file.metadata()?.is_file(), "not a file");
    let ends: &[u8] = match at.extension().and_then(|ext| ext.to_str()) {
        Some("png") => b"IEND\xaeB`\x82",
        Some("csv" | "tsv") => b"\n",
        Some("svg") => b"</svg>\n",
        Some("pdf") => b"%%EOF\n",
        _ => return Ok(true),
    };
    let length = file.metadata()?.len();
    if length < ends.len() as u64 {
        return Ok(false);
    }
    file.seek(SeekFrom::End(-(ends.len() as i64)))?;
    let mut last = vec![0; ends.len()];
    file.read_exact(&mut last)?;
    let Some(rows) = rows.filter(|_| last == ends) else {
        return Ok(last == ends);
    };
    file.seek(SeekFrom::Start(0))?;
    let mut buffer = vec![0; 1 << 16];
    // The header; a name with a line break in it makes more.
    let mut lines = 0;
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(lines > rows),
            n => lines += buffer[..n].iter().filter(|b| **b == b'\n').count() as u64,
        }
    }
}

fn each_text(value: &mut Value, change: &impl Fn(&mut String)) {
    match value {
        Value::String(text) => change(text),
        Value::Array(all) => all.iter_mut().for_each(|one| each_text(one, change)),
        Value::Object(all) => all.values_mut().for_each(|one| each_text(one, change)),
        _ => {}
    }
}

/// Before each change to the disk. A test ends the daemon here, or holds it
/// so that it can.
fn step() -> Result<()> {
    #[cfg(test)]
    tests::cut()?;
    static HOLD: std::sync::LazyLock<Option<u64>> = std::sync::LazyLock::new(|| {
        std::env::var("SANDHILL_TEST_PUBLISH_MS")
            .ok()
            .and_then(|ms| ms.parse().ok())
    });
    if let Some(ms) = *HOLD {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests {
    use std::cell::Cell;
    use std::collections::BTreeMap;

    use proptest::prelude::*;
    use sandhill_proto::{GuidedFigure, QuickTable};
    use serde_json::json;

    use super::*;

    thread_local! {
        /// How many more changes to the disk there are before the end.
        static LEFT: Cell<usize> = const { Cell::new(usize::MAX) };
    }

    /// The daemon ends after so many more changes to the disk, in here.
    pub(in crate::quick) fn ends_after(changes: Option<usize>) {
        LEFT.set(changes.unwrap_or(usize::MAX));
    }

    pub(super) fn cut() -> Result<()> {
        let left = LEFT.get();
        ensure!(left > 0, "the daemon ended here");
        LEFT.set(left - 1);
        Ok(())
    }

    /// Names that a step gives its files, in folders of their own too.
    const NAMES: [&str; 5] = [
        "results/sc_named.rds",
        "results/sc_cluster_names.csv",
        "results/figures/name-the-clusters-umap.png",
        "results/pseudobulk/t_cells/counts.csv",
        "results/pseudobulk/summary.csv",
    ];
    const ID: &str = "0123456789abcdef0123456789abcdef";

    fn write(at: &Path, what: &str) {
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, what).unwrap();
    }

    /// Everything in the project but the folders of runs.
    fn held(root: &Path) -> BTreeMap<String, String> {
        let mut files = Vec::new();
        list(root, Path::new(RESULTS), &mut files).unwrap();
        files.push(GUIDED_RECORD.into());
        let read = |file: String| Some((file.clone(), fs::read_to_string(root.join(&file)).ok()?));
        files.into_iter().filter_map(read).collect()
    }

    fn project(old: &[&str]) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        write(&root.join(GUIDED_RECORD), "the old record");
        for name in old {
            write(&root.join(name), "old");
        }
        write(&root.join("results/notes.txt"), "the analyst's own");
        (dir, root)
    }

    fn some(names: Vec<bool>) -> Vec<&'static str> {
        let names = NAMES.iter().zip(names).filter(|(_, in_it)| *in_it);
        names.map(|(name, _)| *name).collect()
    }

    proptest! {
        /// Wherever the daemon ends as a step's results are put in place,
        /// the next one finds all of the old files with the old record or
        /// all of the new ones with the new, and nothing else of them.
        #[test]
        fn results_change_together_wherever_the_daemon_ends(
            old in proptest::collection::vec(any::<bool>(), NAMES.len()),
            new in proptest::collection::vec(any::<bool>(), NAMES.len()),
            with_record in any::<bool>(),
            // The first end, and that of the daemon that goes on.
            ends in proptest::collection::vec(0usize..24, 0..3),
        ) {
            let (old, new) = (some(old), some(new));
            let (_dir, root) = project(&old);
            let before = held(&root);
            let name = Stage::name(Path::new("/state"), ID);
            let stage = Stage::new(&root, &name);
            stage.begin().unwrap();
            for file in &new {
                write(&stage.dir.join(file), "new");
            }
            let mut after = before.clone();
            after.extend(new.iter().map(|file| (file.to_string(), "new".to_owned())));
            if with_record {
                after.insert(GUIDED_RECORD.into(), "the new record".into());
            }

            let mut ends = ends.into_iter();
            LEFT.set(ends.next().unwrap_or(usize::MAX));
            let written = stage.publish(with_record.then_some(b"the new record".as_slice()));
            let ready = written.is_ok() || stage.dir.join(READY).is_file();
            for end in ends {
                LEFT.set(end);
                let _ = recover(&root);
            }
            LEFT.set(usize::MAX);
            recover(&root).unwrap();
            stage.in_use(false);
            tidy(&root, &name);
            prop_assert_eq!(held(&root), if ready { after } else { before });
            prop_assert!(!root.join(STAGED).exists());
        }
    }

    #[test]
    fn an_older_sandhills_record_is_not_replaced() {
        let (_dir, root) = project(&NAMES[..2]);
        let stage = Stage::new(&root, &Stage::name(Path::new("/state"), ID));
        stage.begin().unwrap();
        write(&stage.dir.join(NAMES[0]), "new");
        write(&stage.dir.join(NAMES[1]), "new");
        // Two files and the record looked at, all of it said to be ready,
        // and the first file moved.
        LEFT.set(6);
        stage.publish(Some(b"the new record")).unwrap_err();
        LEFT.set(usize::MAX);
        assert_eq!(held(&root)[NAMES[1]], "new");
        assert_eq!(held(&root)[NAMES[0]], "old");
        write(&root.join(GUIDED_RECORD), "an older daemon's record");
        recover(&root).unwrap();
        assert_eq!(held(&root)[NAMES[0]], "new");
        assert_eq!(held(&root)[GUIDED_RECORD], "an older daemon's record");
    }

    #[test]
    fn what_is_in_the_way_is_found_before_anything_changes() {
        let (_dir, root) = project(&NAMES[..1]);
        fs::create_dir_all(root.join(NAMES[4])).unwrap();
        let stage = Stage::new(&root, &Stage::name(Path::new("/state"), ID));
        stage.begin().unwrap();
        write(&stage.dir.join(NAMES[0]), "new");
        write(&stage.dir.join(NAMES[4]), "new");
        let before = held(&root);
        let why = format!("{:#}", stage.publish(Some(b"new")).unwrap_err());
        assert!(why.contains("summary.csv isn't a file"), "{why}");
        assert_eq!(held(&root), before);
        // What a link led to stays as it is.
        fs::remove_dir(root.join(NAMES[4])).unwrap();
        fs::write(root.join("elsewhere.csv"), "old").unwrap();
        std::os::unix::fs::symlink(root.join("elsewhere.csv"), root.join(NAMES[4])).unwrap();
        settled(&stage.dir.join(NAMES[4]), &root.join(NAMES[4])).unwrap();
        fs::remove_file(root.join("elsewhere.csv")).unwrap();
        // A file that the analyst has locked stays, too.
        fs::remove_file(root.join(NAMES[4])).unwrap();
        let mut locked = fs::metadata(root.join(NAMES[0])).unwrap().permissions();
        locked.set_readonly(true);
        fs::set_permissions(root.join(NAMES[0]), locked).unwrap();
        stage.publish(Some(b"new")).unwrap_err();
        assert_eq!(held(&root), before);
        stage.discard();
        assert!(!root.join(STAGED).exists());
    }

    #[test]
    fn a_locked_file_or_folder_is_said_before_anything_runs() {
        use std::os::unix::fs::PermissionsExt;
        let (_dir, root) = project(&[NAMES[0]]);
        let stage = Stage::new(&root, &Stage::name(Path::new("/state"), ID));
        let output = root.join(NAMES[0]).to_string_lossy().into_owned();
        let mut request = QuickRequest::ScNames {
            input: "results/sc_clustered.rds".into(),
            output: output.clone(),
            names: Default::default(),
        };
        let mode = |at: &Path, mode| {
            fs::set_permissions(at, fs::Permissions::from_mode(mode)).unwrap();
        };
        let folder = root.join(NAMES[0]).parent().unwrap().to_owned();
        for (at, shut, open) in [(root.join(NAMES[0]), 0o444, 0o644), (folder, 0o555, 0o755)] {
            mode(&at, shut);
            let why = stage.redirect(&mut request, None).unwrap_err().to_string();
            mode(&at, open);
            let name = at.strip_prefix(&root).unwrap().display().to_string();
            assert!(
                why.starts_with(&format!("Sandhill could not write to {name}:")),
                "{why}"
            );
        }
        assert!(matches!(&request, QuickRequest::ScNames { output: same, .. } if *same == output));
        assert!(!root.join(STAGED).exists());
    }

    #[test]
    fn only_this_daemons_unwanted_folders_are_cleared_away() {
        let (_dir, root) = project(&[]);
        let state = Path::new("/state");
        let another = "f".repeat(32);
        let running = Stage::new(&root, &Stage::name(state, ID));
        let left = Stage::new(&root, &Stage::name(state, &another));
        let theirs = Stage::new(&root, &Stage::name(Path::new("/theirs"), &another));
        for stage in [&running, &left, &theirs] {
            stage.begin().unwrap();
        }
        left.in_use(false);
        theirs.in_use(false);
        let users = root.join(STAGED).join("mine");
        fs::create_dir(&users).unwrap();
        tidy(&root, &Stage::name(state, ID));
        assert!(running.dir.is_dir() && theirs.dir.is_dir() && users.is_dir());
        assert!(!left.dir.exists());
        running.discard();
        assert!(!running.dir.exists());
    }

    #[test]
    fn a_file_that_was_cut_short_is_noticed() {
        let (_dir, root) = project(&[]);
        let stage = Stage::new(&root, &Stage::name(Path::new("/state"), ID));
        stage.begin().unwrap();
        let request = QuickRequest::ScMarkers {
            input: "results/sc_clustered.rds".into(),
            table: "sc_markers".into(),
        };
        let result = QuickResult {
            table: Some(QuickTable {
                name: "sc_markers".into(),
                file: "results/sc_markers.csv".into(),
                sheet: None,
                rows: 2,
                columns: Vec::new(),
                recognition: super::super::recognise::recognise(&[]),
            }),
            figures: vec![GuidedFigure {
                file: "results/figures/heatmap.png".into(),
                label: "Top cluster marker genes".into(),
                plot: None,
                table: None,
            }],
            ..QuickResult::default()
        };
        let why = |stage: &Stage| format!("{:#}", stage.check(&request, &result).unwrap_err());
        assert!(why(&stage).contains("heatmap.png can't be read back"));
        let png = stage.dir.join("results/figures/heatmap.png");
        fs::write(&png, b"\x89PNG\r\n\x1a\n half of it").unwrap();
        assert!(why(&stage).contains("heatmap.png wasn't saved whole"));
        fs::write(&png, b"\x89PNG all of it IEND\xaeB`\x82").unwrap();
        let csv = stage.dir.join("results/sc_markers.csv");
        for short in ["", "gene\n", "gene\nA\n", "gene\nA\nB"] {
            fs::write(&csv, short).unwrap();
            assert!(
                why(&stage).contains("sc_markers.csv wasn't saved whole"),
                "{short}"
            );
        }
        fs::write(&csv, "gene\nA\nB\n").unwrap();
        stage.check(&request, &result).unwrap();
        // One that the result says nothing of.
        fs::write(stage.dir.join("results/more.csv"), "half of i").unwrap();
        assert!(why(&stage).contains("more.csv wasn't saved whole"));
        stage.discard();
    }

    #[test]
    fn a_requests_files_go_here_and_are_told_of_where_they_will_be() {
        let (dir, root) = project(&[]);
        let link = dir.path().join("Link");
        std::os::unix::fs::symlink(&root, &link).unwrap();
        // However the project was reached.
        for reached in [&root, &link] {
            let stage = Stage::new(reached, &Stage::name(Path::new("/state"), ID));
            let named = |name: &str| reached.join(name).to_string_lossy().into_owned();
            let mut request = QuickRequest::ScNames {
                input: named("results/sc_clustered.rds"),
                names: Vec::new(),
                output: named("results/sc_named.rds"),
            };
            let mut figures = FigureTarget {
                directory: named(FIGURES),
                prefix: "name-the-clusters",
                plot: None,
                relative: None,
                export: None,
            };
            assert!(stage.redirect(&mut request, Some(&mut figures)).unwrap());
            let QuickRequest::ScNames { input, output, .. } = &request else {
                unreachable!()
            };
            assert_eq!(*input, named("results/sc_clustered.rds"));
            let there = stage.dir.join("results/sc_named.rds");
            assert_eq!(Path::new(output), there);
            assert_eq!(Path::new(&figures.directory), stage.dir.join(FIGURES));
            let said = json!({ "sentence": format!("Saved {output}."), "rows": 3 });
            let Said::Reply(said) = stage.said(Said::Reply(said)) else {
                unreachable!()
            };
            let real = root.join("results/sc_named.rds");
            assert_eq!(said["sentence"], format!("Saved {}.", real.display()));
            stage.discard();
        }
        // A folder that has a figure's name is in the way before R begins.
        let stage = Stage::new(&root, &Stage::name(Path::new("/state"), ID));
        std::fs::create_dir_all(root.join(FIGURES).join("quality-check-pca.png")).unwrap();
        for (plot, free) in [("pca", false), ("library-sizes", true)] {
            let mut figures = FigureTarget {
                directory: root.join(FIGURES).to_string_lossy().into_owned(),
                prefix: "quality-check",
                plot: Some((plot.into(), "PCA".into())),
                relative: None,
                export: None,
            };
            let mut request = QuickRequest::Load {
                file: "data/samples.csv".into(),
                sheet: None,
                name: "samples".into(),
            };
            let why = stage.redirect(&mut request, Some(&mut figures));
            assert_eq!(why.is_ok(), free);
            if let Err(why) = why {
                let why = why.to_string();
                assert!(
                    why.starts_with("PCA was not drawn. Could not save"),
                    "{why}"
                );
            }
            stage.discard();
        }
        // One that saves nothing has no folder.
        let stage = Stage::new(&root, &Stage::name(Path::new("/state"), ID));
        let mut load = QuickRequest::Load {
            file: "data/samples.csv".into(),
            sheet: None,
            name: "samples".into(),
        };
        assert!(!stage.redirect(&mut load, None).unwrap());
        assert!(!root.join(STAGED).exists());
    }

    #[test]
    fn a_step_that_clearly_has_no_room_is_not_started() {
        let (_dir, root) = project(&[]);
        let stage = Stage::new(&root, &Stage::name(Path::new("/state"), ID));
        // A last result larger than any disk, with nothing in it.
        let old = root.join("results/sc_filtered.rds");
        File::create(&old).unwrap().set_len(1 << 45).unwrap();
        let mut request = QuickRequest::ScNames {
            input: "results/sc_clustered.rds".into(),
            names: Vec::new(),
            output: old.to_string_lossy().into_owned(),
        };
        let why = stage.redirect(&mut request, None).unwrap_err().to_string();
        assert!(
            why.starts_with(
                "There isn't enough room on the disk. This step needs about 35184.4 GB"
            ),
            "{why}"
        );
        assert!(why.contains("Nothing already saved was changed."), "{why}");
        assert!(!root.join(STAGED).exists());
    }
}
