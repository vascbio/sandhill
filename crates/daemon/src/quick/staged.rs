//! What a step makes, kept beside what it made before until all of it is
//! there (Juanjose, 2026-12-23, `docs/design/done/guide-background-plan.md`,
//! "Old results stay whole").
//!
//! R and Python write into a folder of the run's own in the project,
//! `.sandhill/staged/<name>/results/…`. Whoever writes the record has the
//! files looked at, writes the new record there too, and says that it is
//! ready. From then on nothing more needs room on the disk: every file is
//! renamed into its place, the record last. Whatever stops that in between,
//! the next to take the record's lock finishes it. Until it is ready,
//! nothing that was saved has changed.
//!
//! A file can't be renamed onto another disk. Where the results, or a
//! folder in them, are on one, as a link to a server's data disk leads to,
//! the new ones are kept there: in `.sandhill-staged/<name>` in that folder.
//! The run's own folder says which those are.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::CString;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::os::fd::AsRawFd;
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
use super::{folder, guided, own, record, space};
use crate::files::write_atomic;

const STAGED: &str = ".sandhill/staged";
const RESULTS: &str = "results";
/// The same in a folder on another disk.
const AWAY: &str = ".sandhill-staged";
/// Says which folders those are.
const ELSEWHERE: &str = "elsewhere.json";
/// Says which files are ready, once they all are.
const READY: &str = "ready.json";
/// The new record, among them.
const RECORD: &str = "analysis.json";

/// The one of [`Ready`]. What a newer Sandhill has ready stays for it.
const VERSION: u32 = 1;

/// Said of an analysis in which a newer Sandhill has begun something.
pub(crate) const NEWER: &str = "A newer Sandhill began a step of this analysis, and this Sandhill \
     can't read what it left. Open the analysis with the newer one, or update this one. Nothing \
     was changed.";

/// The folders that a run or a request of this daemon still has.
static IN_USE: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

#[derive(Serialize, Deserialize)]
struct Ready {
    /// None before there was one.
    #[serde(default)]
    version: u32,
    files: Vec<String>,
    /// The project's own that go: they show what `files` replaces.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    takes: Vec<String>,
    /// The record that the new one is made from, by what it held.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    record: Option<String>,
}

/// A folder of the results on another disk than the analysis.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Elsewhere {
    /// Its name in the project.
    at: PathBuf,
    /// Where a link leads out of the project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    real: Option<PathBuf>,
}

impl Elsewhere {
    fn new(root: &Path, at: PathBuf) -> Result<Self> {
        let real = root.join(&at).canonicalize()?;
        Ok(Self {
            real: Some(real).filter(|real| !real.starts_with(root)),
            at,
        })
    }

    /// Where the run whose own folder is `dir` keeps its files there.
    fn home(&self, root: &Path, dir: &Path) -> Option<PathBuf> {
        let at = root.join(&self.at);
        // R and Python are given no link.
        let at = at.canonicalize().unwrap_or(at);
        Some(at.join(AWAY).join(dir.file_name()?))
    }

    /// Whether it can't be told what is there: its disk is away.
    fn gone(&self, root: &Path) -> bool {
        match &self.real {
            Some(real) => !real.is_dir(),
            // The folder that the disk hides, or none.
            None => disk(&root.join(&self.at)).is_none_or(|at| Some(at) == own_disk(root)),
        }
    }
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
        | R::SampleSize { .. }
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

    /// The name in the project of the file or folder `name`.
    fn inside<'a>(&self, name: &'a str) -> Option<&'a Path> {
        // The project's folder may have been reached through a link.
        let real = Path::new(name);
        real.strip_prefix(&self.root).ok().or_else(|| {
            let above = |path: &&Path| path.canonicalize().is_ok_and(|at| at == self.root);
            real.strip_prefix(real.ancestors().find(above)?).ok()
        })
    }

    /// Has what goes to `name` written here, or on the disk where it goes.
    fn put(&self, name: &mut String) -> Result<()> {
        if let Some(inside) = self.inside(name) {
            let home = self.home_of(inside)?;
            *name = home.join(inside).to_string_lossy().into_owned();
        }
        Ok(())
    }

    fn home_of(&self, inside: &Path) -> Result<PathBuf> {
        let Some(at) = away(&self.root, inside)? else {
            return Ok(self.dir.clone());
        };
        self.begin()?;
        let mut all = elsewhere(&self.dir);
        let known = all.iter().position(|there| there.at == at);
        let there = match known {
            Some(known) => all[known].clone(),
            None => {
                all.push(Elsewhere::new(&self.root, at)?);
                // Before there is anything of it to clear away.
                write_atomic(&self.dir.join(ELSEWHERE), &serde_json::to_vec(&all)?)?;
                all.last().context("just added")?.clone()
            }
        };
        let home = there.home(&self.root, &self.dir).context("no name")?;
        let made = fs::create_dir_all(home.join(FIGURES))
            // Where Python keeps its lock beside the results.
            .and_then(|()| fs::create_dir_all(home.join(".sandhill")))
            .and_then(|()| fs::write(home.join(".gitignore"), "*\n"));
        if let Err(err) = made {
            if known.is_none() {
                all.retain(|other| *other != there);
                write_atomic(&self.dir.join(ELSEWHERE), &serde_json::to_vec(&all)?)?;
            }
            bail!(
                "Sandhill could not make a folder in {}, which is on another disk: {err}. A step \
                 keeps its new results there until all of them are complete, so it didn't start. \
                 Nothing already saved was changed.",
                there.at.display()
            );
        }
        Ok(home)
    }

    /// The run's own folder, and those it has on other disks.
    fn homes(&self) -> Vec<PathBuf> {
        homes(&self.root, &self.dir)
    }

    /// Where the project's `file` is while it is kept beside.
    pub fn file(&self, file: &str) -> PathBuf {
        found(&self.homes(), file).unwrap_or_else(|| self.dir.join(file))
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
        // A step that only reads there begins with it, too.
        away(&self.root, Path::new(RESULTS))?;
        if let Some(writes) = writes(request) {
            any = true;
            let mut sizes: Vec<(&str, u64)> = writes
                .replaces
                .iter()
                .map(|at| (at.as_str(), size(Path::new(at))))
                .collect();
            // Without an earlier result, the cells that are read tell
            // little: only half of them is counted on.
            if let Some(cells) = &writes.cells
                && sizes.iter().all(|(_, size)| *size == 0)
                && let Some((_, first)) = sizes.first_mut()
            {
                *first = size(Path::new(cells)) / 2;
            }
            // A step's figures and small tables, at least.
            let results = self.root.join(RESULTS).to_string_lossy().into_owned();
            sizes.push((&results, 0));
            self.room(&sizes)?;
            for to in &writes.to {
                self.unlocked(to)?;
            }
            self.begin()?;
            // Where the rest goes that no name is given for.
            self.home_of(Path::new(RESULTS))?;
            for to in writes.to {
                self.put(to)?;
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
            self.begin()?;
            self.put(&mut figures.directory)?;
        }
        Ok(any)
    }

    /// Where a program that isn't asked through a request writes what
    /// replaces the files in each of the project's `folders`.
    pub fn place<const N: usize>(&self, folders: [&str; N]) -> Result<[PathBuf; N]> {
        self.storage()?;
        let mut there = folders.map(|folder| self.root.join(folder).to_string_lossy().into_owned());
        self.room(
            &there
                .iter()
                .map(|at| (at.as_str(), size(Path::new(at))))
                .collect::<Vec<_>>(),
        )?;
        for to in &there {
            self.unlocked(to)?;
        }
        self.begin()?;
        for to in &mut there {
            self.put(to)?;
        }
        Ok(there.map(PathBuf::from))
    }

    /// Whether what goes to `to` can be put there. R isn't asked otherwise.
    fn unlocked(&self, to: &str) -> Result<()> {
        if let Some(inside) = self.inside(to) {
            away(&self.root, inside)?;
        }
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

    /// Whether what replaces each of these, and takes up so many bytes,
    /// still fits on its disk.
    fn room(&self, sizes: &[(&str, u64)]) -> Result<()> {
        let mut disks: BTreeMap<Option<PathBuf>, u64> = BTreeMap::new();
        for (at, size) in sizes {
            let at = self.inside(at).map(|at| away(&self.root, at));
            *disks.entry(at.transpose()?.flatten()).or_default() += size;
        }
        for (at, bytes) in disks {
            let at = at.map_or_else(|| self.root.clone(), |at| self.root.join(at));
            let Ok(free) = own::free_mb(&at) else {
                continue;
            };
            let need = bytes.div_ceil(1_000_000).max(LEAST_MB);
            ensure!(
                free >= need,
                "{NO_ROOM} This step needs about {} beside the results you have, which stay until \
                 the new ones are complete, and {} are free. Nothing already saved was changed. \
                 Make room, then run the step again.",
                space::size(need, true),
                space::size(free, false)
            );
        }
        Ok(())
    }

    /// The results folder that R writes in, once it has been asked to.
    pub fn results(&self) -> PathBuf {
        let mut there = elsewhere(&self.dir).into_iter();
        let there = there.find(|there| there.at == Path::new(RESULTS));
        let home = there.and_then(|there| there.home(&self.root, &self.dir));
        home.unwrap_or_else(|| self.dir.clone()).join(RESULTS)
    }

    /// The name in the project of a `file` that was written here.
    pub fn named(&self, file: &str) -> String {
        let homes = self.homes();
        let inside = homes
            .iter()
            .find_map(|home| Path::new(file).strip_prefix(home).ok());
        inside.map_or_else(
            || file.to_owned(),
            |file| file.to_string_lossy().into_owned(),
        )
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
        let there = format!("{}/", self.root.display());
        let here = self.homes().into_iter();
        let here: Vec<String> = here.map(|home| format!("{}/", home.display())).collect();
        let plain = |text: &str| {
            here.iter()
                .fold(text.to_owned(), |text, here| text.replace(here, &there))
        };
        match said {
            Said::Reply(mut reply) => {
                each_text(&mut reply, &|text| {
                    if here.iter().any(|here| text.contains(here)) {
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
            let whole = whole(&self.file(file), rows)
                .with_context(|| format!("{file} can't be read back"))?;
            ensure!(whole, "{file} wasn't saved whole.");
        }
        for (file, at) in self.files()? {
            ensure!(whole(&at, None)?, "{file} wasn't saved whole.");
        }
        Ok(())
    }

    /// The plain words for `why` a request failed, when that is the disk.
    /// Not every error of R's names it.
    pub fn full(&self, why: &str) -> Option<String> {
        let little = || {
            let mut homes = self.homes().into_iter().chain([self.root.clone()]);
            homes.any(|home| own::free_mb(&home).is_ok_and(|free| free < LEAST_MB))
        };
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
        for (_, at) in self.files().unwrap_or_default() {
            if !whole(&at, None).unwrap_or(false) {
                let _ = fs::remove_file(at);
            }
        }
    }

    /// The files here, by their names in the project, in one order, and
    /// where they are.
    fn files(&self) -> Result<Vec<(String, PathBuf)>> {
        let mut files = Vec::new();
        for home in self.homes() {
            let mut names = Vec::new();
            list(&home, Path::new(RESULTS), &mut names)?;
            files.extend(names.into_iter().map(|name| {
                let at = home.join(&name);
                (name, at)
            }));
        }
        files.sort();
        Ok(files)
    }

    /// Only `files` go into their places; what else is here isn't wanted.
    pub fn keep_only(&self, files: &[&str]) {
        for (file, at) in self.files().unwrap_or_default() {
            if !files.contains(&&*file) {
                let _ = fs::remove_file(at);
            }
        }
    }

    /// What there is here of `file`, which isn't wanted.
    pub fn drop_file(&self, file: &str) {
        let _ = fs::remove_file(self.file(file));
    }

    /// Puts everything that is here into its place, and `record` over the
    /// analysis's; the project's files in `takes` that aren't here go. When
    /// one of all those can't, nothing changes. The caller holds the
    /// record's lock and has had the files looked at ([`Stage::check`]).
    pub fn publish(&self, record: Option<&[u8]>, takes: Vec<String>) -> Result<()> {
        let files = self.files()?;
        for (file, at) in &files {
            settled(at, &self.root.join(file))
                .with_context(|| format!("{file} can't be put in its place"))?;
        }
        for file in &takes {
            free(&self.root.join(file)).with_context(|| {
                format!("{file} was drawn from the older tables and can't be taken away")
            })?;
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
            version: VERSION,
            files: files.into_iter().map(|(file, _)| file).collect(),
            takes,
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
            self.publish(None, Vec::new())?;
        }
        Ok(())
    }

    /// The files are not wanted, or are all in their places.
    pub fn discard(&self) {
        self.in_use(false);
        if !self.dir.join(READY).exists() {
            remove(&self.root, &self.dir);
        }
    }
}

/// The disk that `at` is on, itself or what a link leads to.
fn disk(at: &Path) -> Option<u64> {
    let disk = fs::metadata(at).ok()?.dev();
    #[cfg(test)]
    let disk = tests::disk(at).unwrap_or(disk);
    Some(disk)
}

/// The one that the analysis is on.
fn own_disk(root: &Path) -> Option<u64> {
    disk(&root.join(".sandhill"))
}

/// The project's folder that `inside` is in, if that is on another disk
/// than the analysis: the first one there on the way to it.
fn away(root: &Path, inside: &Path) -> Result<Option<PathBuf>> {
    let own = own_disk(root);
    let (mut last, mut found) = (own, None);
    let mut at = PathBuf::new();
    for part in inside.components() {
        at.push(part);
        let there = root.join(&at);
        let is_dir = match fs::metadata(&there) {
            Ok(there) => there.is_dir(),
            Err(err) if err.kind() == ErrorKind::NotFound => {
                if there.is_symlink() {
                    return Err(folder::leads_nowhere(root, &at.to_string_lossy()));
                }
                false
            }
            Err(err) => return Err(err).with_context(|| format!("cannot read {}", at.display())),
        };
        if !is_dir {
            break;
        }
        let on = disk(&there);
        if on != last {
            found = (on != own).then(|| at.clone());
            last = on;
        }
    }
    Ok(found)
}

/// What the run whose own folder is `dir` has on other disks.
fn elsewhere(dir: &Path) -> Vec<Elsewhere> {
    fs::read(dir.join(ELSEWHERE))
        .ok()
        .and_then(|all| serde_json::from_slice(&all).ok())
        .unwrap_or_default()
}

fn homes(root: &Path, dir: &Path) -> Vec<PathBuf> {
    let elsewhere = elsewhere(dir);
    let away = elsewhere.iter().filter_map(|there| there.home(root, dir));
    [dir.to_owned()].into_iter().chain(away).collect()
}

/// The one of them that has `file`.
fn found(homes: &[PathBuf], file: &str) -> Option<PathBuf> {
    let mut there = homes.iter().map(|home| home.join(file));
    there.find(|at| at.symlink_metadata().is_ok())
}

/// Every step's figures and small tables.
const LEAST_MB: u64 = 20;
const NO_ROOM: &str = "There isn't enough room on the disk.";

/// Moves what is ready in `dir` to where it goes in `root`, or what is
/// left of it.
fn settle(root: &Path, dir: &Path) -> Result<()> {
    let ready: Ready = serde_json::from_slice(&fs::read(dir.join(READY))?)?;
    for there in elsewhere(dir) {
        // They go only once nothing is ready any more.
        if there.home(root, dir).is_some_and(|home| home.is_dir()) {
            continue;
        }
        ensure!(
            !there.gone(root),
            "They are on the disk of {}, which isn't there. Connect it, then try again.",
            there.at.display()
        );
        // The results are another folder now, which has its own files: the
        // record that tells of those stays.
        tracing::warn!("{}: other results than a run's", root.display());
        fs::remove_file(dir.join(READY))?;
        remove(root, dir);
        return Ok(());
    }
    let homes = homes(root, dir);
    for file in &ready.files {
        if let Some(from) = found(&homes, file) {
            put(&from, &root.join(file))?;
        }
    }
    for file in ready.takes.iter().filter(|f| !ready.files.contains(f)) {
        step()?;
        match fs::remove_file(root.join(file)) {
            Err(err) if err.kind() != ErrorKind::NotFound => {
                return Err(err).with_context(|| format!("{file} can't be taken away"));
            }
            _ => {}
        }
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
    // From here on whatever is left can go at any time.
    fs::remove_file(dir.join(READY))?;
    step()?;
    remove(root, dir);
    Ok(())
}

fn put(from: &Path, to: &Path) -> Result<()> {
    step()?;
    #[cfg(test)]
    assert_eq!(disk(from), to.parent().and_then(disk), "{}", to.display());
    match fs::rename(from, to) {
        Err(err) if err.kind() == ErrorKind::NotFound && !from.exists() => Ok(()),
        moved => moved.with_context(|| format!("{} can't be put in its place", to.display())),
    }
}

/// Finishes what was ready in the project at `root`. For whoever has just
/// taken the record's lock.
pub(crate) fn recover(root: &Path) -> Result<()> {
    let ready = known(root)?;
    for dir in ready {
        settle(root, &dir).context("The last step's results couldn't be put in place.")?;
    }
    Ok(())
}

/// The folders that are ready in the project at `root`: refused when one is
/// a newer Sandhill's, whatever else it says.
pub(crate) fn known(root: &Path) -> Result<Vec<PathBuf>> {
    #[derive(Deserialize)]
    struct Of {
        #[serde(default)]
        version: u32,
    }
    let mut ready = folders(root);
    ready.retain(|dir| dir.join(READY).is_file());
    for dir in &ready {
        let of = fs::read(dir.join(READY)).ok();
        let of = of.and_then(|of| serde_json::from_slice::<Of>(&of).ok());
        ensure!(of.is_none_or(|of| of.version <= VERSION), NEWER);
    }
    Ok(ready)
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
    // By their names: a copy of the project that was made as a run went on
    // has its folder too, and may share its results on another disk.
    let in_use = IN_USE.lock().unwrap();
    let in_use: BTreeSet<_> = in_use.iter().filter_map(|dir| dir.file_name()).collect();
    for dir in folders(&root) {
        let name = dir.file_name().and_then(|name| name.to_str());
        let own = name.and_then(|name| name.split_once('-'));
        if own.is_some_and(|(owner, id)| owner == whose && id.len() == 32)
            && !dir.file_name().is_some_and(|name| in_use.contains(name))
            && !dir.join(READY).exists()
        {
            remove(&root, &dir);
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

/// Clears away a run's folder, and first what it has on other disks. When
/// one of those isn't there, the folder stays to tell of it.
fn remove(root: &Path, dir: &Path) {
    let elsewhere = elsewhere(dir);
    for there in &elsewhere {
        let old = there.real.as_ref().zip(dir.file_name());
        let old = old.map(|(real, name)| real.join(AWAY).join(name));
        for home in there.home(root, dir).into_iter().chain(old) {
            remove_all(&home);
            // The last one takes the folder of them all along.
            let _ = home.parent().map(fs::remove_dir);
        }
    }
    if elsewhere.iter().any(|there| there.gone(root)) {
        return remove_all(&dir.join(RESULTS));
    }
    remove_all(dir);
    if let Some(all) = dir.parent().filter(|all| all.ends_with(STAGED)) {
        let _ = fs::remove_dir(all);
    }
}

fn remove_all(dir: &Path) {
    match fs::remove_dir_all(dir) {
        Err(err) if err.kind() != ErrorKind::NotFound => {
            tracing::warn!("cannot remove {}: {err}", dir.display());
        }
        _ => {}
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
    let old = free(to)?;
    step()?;
    let file = File::open(new)?;
    ensure!(
        disk(new) == disk(above),
        "{} is on another disk than it was when the step began.",
        above.display()
    );
    // Not every disk has any.
    if let Some(old) = old.filter(fs::Metadata::is_file)
        && file.metadata()?.permissions() != old.permissions()
    {
        file.set_permissions(old.permissions())?;
    }
    kept(&file)?;
    Ok(())
}

/// What is at `at`, if anything is, when it can be replaced or taken away:
/// a file that is locked or read-only is kept, as when R wrote on it.
fn free(at: &Path) -> Result<Option<fs::Metadata>> {
    let old = match fs::symlink_metadata(at) {
        Ok(old) => Some(old),
        Err(err) if err.kind() == ErrorKind::NotFound => None,
        Err(err) => return Err(err.into()),
    };
    let above = at.parent().context("no folder")?;
    ensure!(
        old.is_none() && !above.exists() || above.is_dir() && writable(above),
        "its folder is locked, or not yours to change."
    );
    match &old {
        Some(old) if old.is_file() => match OpenOptions::new().append(true).open(at) {
            Err(err) if err.kind() == ErrorKind::PermissionDenied => {
                bail!("it is locked, or not yours to change.")
            }
            opened => {
                opened.with_context(|| format!("{} can't be written to", at.display()))?;
            }
        },
        // The link goes, and what it led to stays.
        Some(link) if link.is_symlink() && !at.is_dir() => {}
        Some(_) => bail!("{} isn't a file.", at.display()),
        None => {}
    }
    Ok(old)
}

/// What `file` holds is on its disk, as far as that kind of disk can say: a
/// shared folder on a Mac doesn't know the Mac's own way.
fn kept(file: &File) -> std::io::Result<()> {
    match file.sync_all() {
        Err(err)
            if [libc::ENOTSUP, libc::EINVAL, libc::ENOTTY]
                .map(Some)
                .contains(&err.raw_os_error()) =>
        {
            // SAFETY: the descriptor is open for as long as `file` is.
            match unsafe { libc::fsync(file.as_raw_fd()) } {
                0 => Ok(()),
                _ => Err(std::io::Error::last_os_error()),
            }
        }
        done => done,
    }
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

/// Before each change to the disk. A test ends the daemon here, or has it
/// make a file and wait until the test takes that away.
fn step() -> Result<()> {
    #[cfg(test)]
    tests::cut()?;
    static HELD: std::sync::LazyLock<Option<PathBuf>> =
        std::sync::LazyLock::new(|| Some(std::env::var_os("SANDHILL_TEST_PUBLISH_HELD")?.into()));
    // It can't be made while the test wants nothing held.
    if let Some(held) = HELD.as_ref().filter(|held| fs::write(held, "").is_ok()) {
        while held.exists() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests {
    use std::cell::{Cell, RefCell};
    use std::os::unix::fs::symlink;
    use std::sync::atomic::{AtomicU64, Ordering};

    use proptest::prelude::*;
    use sandhill_proto::{GuidedFigure, QuickTable};
    use serde_json::json;

    use super::*;

    thread_local! {
        /// How many more changes to the disk there are before the end.
        static LEFT: Cell<usize> = const { Cell::new(usize::MAX) };
        /// Folders that are to be a disk each.
        static DISKS: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
    }

    pub(super) fn disk(at: &Path) -> Option<u64> {
        let at = at.canonicalize().ok()?;
        DISKS.with_borrow(|disks| {
            let on = disks.iter().enumerate();
            let on = on.filter(|(_, disk)| at.starts_with(disk));
            let on = on.max_by_key(|(_, disk)| disk.components().count());
            on.map(|(n, _)| n as u64 + 1)
        })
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
    /// A run of this daemon's. No two have the same number, as the tests run
    /// side by side.
    fn name() -> String {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = format!("{:032x}", NEXT.fetch_add(1, Ordering::Relaxed));
        Stage::name(Path::new("/state"), &id)
    }

    fn write(at: &Path, what: &str) {
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, what).unwrap();
    }

    /// Every file in the project's `at`, also behind links, but hidden ones.
    fn seen(root: &Path, at: &Path, files: &mut Vec<String>) {
        for entry in fs::read_dir(root.join(at)).unwrap() {
            let name = entry.unwrap().file_name();
            let at = at.join(&name);
            if name.as_encoded_bytes().starts_with(b".") {
                continue;
            } else if root.join(&at).is_dir() {
                seen(root, &at, files);
            } else {
                files.push(at.to_str().unwrap().into());
            }
        }
    }

    /// Whether a run has left a folder, in the project or on other disks.
    fn leftover(root: &Path) -> bool {
        let away = |at: &str| root.join(at).join(AWAY).exists();
        root.join(STAGED).exists() || away(RESULTS) || away(FIGURES)
    }

    /// Everything in the project but the folders of runs.
    fn held(root: &Path) -> BTreeMap<String, String> {
        let mut files = Vec::new();
        seen(root, Path::new(RESULTS), &mut files);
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

    /// Where results are that are not on the analysis's disk.
    #[derive(Clone, Copy, Debug)]
    enum Apart {
        No,
        /// `results` is a link to a folder on a data disk.
        Linked,
        /// `results` is a disk.
        Mounted,
        /// Only the figures are, by a link.
        Figures,
        /// Both, each on its own.
        Both,
        /// A link leads to a data disk and the figures back.
        Back,
    }

    /// Moves what is in the project's folder `at` to `to` and links to it.
    fn link(root: &Path, at: &str, to: &Path) {
        fs::create_dir_all(root.join(at)).unwrap();
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::rename(root.join(at), to).unwrap();
        symlink(to, root.join(at)).unwrap();
    }

    impl Apart {
        fn put(self, root: &Path, elsewhere: &Path) {
            let elsewhere = elsewhere.canonicalize().unwrap();
            let (data, more) = (elsewhere.join("data/of/it"), elsewhere.join("more/figures"));
            let mut disks = vec![root.to_owned()];
            if matches!(self, Apart::Figures | Apart::Both) {
                link(root, FIGURES, &more);
                disks.push(more);
            }
            if let Apart::Back = self {
                link(root, FIGURES, &root.join("figures here"));
            }
            if matches!(self, Apart::Linked | Apart::Both | Apart::Back) {
                link(root, RESULTS, &data);
                disks.push(data);
            }
            if let Apart::Mounted = self {
                disks.push(root.join(RESULTS));
            }
            DISKS.set(disks);
        }
    }

    fn stage(root: &Path) -> Stage {
        let stage = Stage::new(root, &name());
        stage.begin().unwrap();
        stage
    }

    /// Writes the project's `file` as a step's R does.
    fn makes(stage: &Stage, file: &str, what: &str) {
        let mut at = stage.root.join(file).to_string_lossy().into_owned();
        stage.put(&mut at).unwrap();
        write(Path::new(&at), what);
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
            apart in proptest::sample::select(vec![
                Apart::No, Apart::Linked, Apart::Mounted, Apart::Figures, Apart::Both, Apart::Back,
            ]),
        ) {
            let (old, new) = (some(old), some(new));
            let (_dir, root) = project(&old);
            let data = tempfile::tempdir().unwrap();
            apart.put(&root, data.path());
            let before = held(&root);
            let stage = stage(&root);
            let name = stage.dir.file_name().unwrap().to_str().unwrap().to_owned();
            for file in &new {
                makes(&stage, file, "new");
            }
            let mut after = before.clone();
            after.extend(new.iter().map(|file| (file.to_string(), "new".to_owned())));
            if with_record {
                after.insert(GUIDED_RECORD.into(), "the new record".into());
            }

            let mut ends = ends.into_iter();
            LEFT.set(ends.next().unwrap_or(usize::MAX));
            let written = stage.publish(with_record.then_some(b"the new record".as_slice()), Vec::new());
            // Or it ended once all was in place, with only its folder left.
            let ready = written.is_ok()
                || stage.dir.join(READY).is_file()
                || held(&root) == after;
            for end in ends {
                LEFT.set(end);
                let _ = recover(&root);
            }
            LEFT.set(usize::MAX);
            recover(&root).unwrap();
            stage.in_use(false);
            tidy(&root, &name);
            prop_assert_eq!(held(&root), if ready { after } else { before });
            prop_assert!(!leftover(&root));
            DISKS.take();
        }
    }

    /// The disk with the results goes as they are put in place: nothing is
    /// told of them until it is back.
    #[test]
    fn results_wait_for_their_disk() {
        let (_dir, root) = project(&NAMES[..2]);
        let data = tempfile::tempdir().unwrap();
        Apart::Linked.put(&root, data.path());
        let stage = stage(&root);
        makes(&stage, NAMES[0], "new");
        makes(&stage, NAMES[1], "new");
        let home = &stage.homes()[1];
        assert!(home.starts_with(data.path().canonicalize().unwrap()));
        assert!(home.join(NAMES[0]).is_file());
        LEFT.set(6);
        stage
            .publish(Some(b"the new record"), Vec::new())
            .unwrap_err();
        LEFT.set(usize::MAX);
        let (there, away) = (data.path().join("data"), data.path().join("away"));
        fs::rename(&there, &away).unwrap();
        let why = format!("{:#}", recover(&root).unwrap_err());
        assert!(
            why.contains("on the disk of results, which isn't there"),
            "{why}"
        );
        assert_eq!(
            fs::read_to_string(root.join(GUIDED_RECORD)).unwrap(),
            "the old record"
        );
        fs::rename(&away, &there).unwrap();
        recover(&root).unwrap();
        assert_eq!(held(&root)[NAMES[0]], "new");
        assert_eq!(held(&root)[NAMES[1]], "new");
        assert_eq!(held(&root)[GUIDED_RECORD], "the new record");
        assert!(root.join(RESULTS).is_symlink(), "a link stays a link");
        assert!(!leftover(&root));
        DISKS.take();
    }

    /// Other results are put in place of those that a run was ready for:
    /// they keep the record there is.
    #[test]
    fn results_that_were_put_elsewhere_are_let_be() {
        let (dir, root) = project(&NAMES[..1]);
        let data = tempfile::tempdir().unwrap();
        Apart::Linked.put(&root, data.path());
        let stage = stage(&root);
        makes(&stage, NAMES[0], "new");
        LEFT.set(5);
        stage
            .publish(Some(b"the new record"), Vec::new())
            .unwrap_err();
        LEFT.set(usize::MAX);
        assert!(stage.dir.join(READY).is_file());
        fs::remove_file(root.join(RESULTS)).unwrap();
        write(&root.join(NAMES[0]), "a copy of the old");
        recover(&root).unwrap();
        assert_eq!(held(&root)[NAMES[0]], "a copy of the old");
        assert_eq!(held(&root)[GUIDED_RECORD], "the old record");
        assert!(!root.join(STAGED).exists() && !stage.homes()[0].exists());
        let left = data.path().join("data/of/it").join(AWAY);
        assert!(!left.exists(), "nor there");
        DISKS.take();
        drop(dir);
    }

    /// A disk that is away as a step begins, or doesn't take it, is said
    /// before R is asked anything.
    #[test]
    fn a_disk_that_cant_take_the_results_is_said_first() {
        use std::os::unix::fs::PermissionsExt;
        let (_dir, root) = project(&NAMES[..1]);
        let data = tempfile::tempdir().unwrap();
        Apart::Linked.put(&root, data.path());
        let at = data.path().join("data/of/it");
        let before = held(&root);
        let request = QuickRequest::ScNames {
            input: "results/sc_clustered.rds".into(),
            output: root.join(NAMES[0]).to_string_lossy().into_owned(),
            names: Default::default(),
        };
        let mode = |mode| fs::set_permissions(&at, fs::Permissions::from_mode(mode)).unwrap();
        let why = || {
            let stage = Stage::new(&root, &name());
            let why = stage.redirect(&mut request.clone(), None).unwrap_err();
            stage.discard();
            assert!(!root.join(STAGED).exists());
            format!("{why:#}")
        };
        mode(0o555);
        let said = why();
        mode(0o755);
        assert!(
            said.starts_with("Sandhill could not write to results"),
            "{said}"
        );
        // Something else has the folder's name.
        write(&at.join(AWAY), "");
        let said = why();
        fs::remove_file(at.join(AWAY)).unwrap();
        assert!(
            said.starts_with("Sandhill could not make a folder in results, which is on another"),
            "{said}"
        );
        fs::rename(data.path().join("data"), data.path().join("away")).unwrap();
        let said = why();
        fs::rename(data.path().join("away"), data.path().join("data")).unwrap();
        assert!(said.starts_with("results leads to "), "{said}");
        assert!(
            said.contains("Nothing already saved was changed."),
            "{said}"
        );
        assert_eq!(held(&root), before);
        DISKS.take();
    }

    /// R is given the folder on the results' own disk, and what it says
    /// names the files as they will be.
    #[test]
    fn a_requests_files_go_to_the_disk_of_the_results() {
        let (_dir, root) = project(&NAMES[..1]);
        let data = tempfile::tempdir().unwrap();
        Apart::Linked.put(&root, data.path());
        let stage = Stage::new(&root, &name());
        let mut request = QuickRequest::ScMarkers {
            input: "results/sc_clustered.rds".into(),
            table: "sc_markers".into(),
        };
        let mut figures = FigureTarget {
            directory: root.join(FIGURES).to_string_lossy().into_owned(),
            prefix: "marker-genes",
            plot: None,
            relative: None,
            export: None,
        };
        assert!(stage.redirect(&mut request, Some(&mut figures)).unwrap());
        let home = data
            .path()
            .canonicalize()
            .unwrap()
            .join("data/of/it")
            .join(AWAY);
        assert!(stage.results().starts_with(&home));
        assert!(Path::new(&figures.directory).starts_with(&home));
        assert!(stage.results().join("figures").is_dir());
        let made = stage.results().join("sc_markers.csv");
        write(&made, "gene\n");
        let made = made.to_string_lossy().into_owned();
        assert_eq!(stage.named(&made), "results/sc_markers.csv");
        let Said::Error(said) = stage.said(Said::Error(format!("No {made}"))) else {
            unreachable!()
        };
        assert_eq!(
            said,
            format!("No {}/results/sc_markers.csv", root.display())
        );
        // A copy of the project shares the disk: it leaves the run alone.
        let copy = tempfile::tempdir().unwrap();
        let theirs = copy
            .path()
            .join(STAGED)
            .join(stage.dir.file_name().unwrap());
        fs::create_dir_all(&theirs).unwrap();
        fs::copy(stage.dir.join(ELSEWHERE), theirs.join(ELSEWHERE)).unwrap();
        symlink(data.path().join("data/of/it"), copy.path().join(RESULTS)).unwrap();
        tidy(
            copy.path(),
            &Stage::name(Path::new("/state"), &"f".repeat(32)),
        );
        assert!(Path::new(&made).is_file());
        stage.discard();
        assert!(!home.exists());
        DISKS.take();
    }

    #[test]
    fn an_older_sandhills_record_is_not_replaced() {
        let (_dir, root) = project(&NAMES[..2]);
        let stage = Stage::new(&root, &name());
        stage.begin().unwrap();
        write(&stage.dir.join(NAMES[0]), "new");
        write(&stage.dir.join(NAMES[1]), "new");
        // Two files and the record looked at, all of it said to be ready,
        // and the first file moved.
        LEFT.set(6);
        stage
            .publish(Some(b"the new record"), Vec::new())
            .unwrap_err();
        LEFT.set(usize::MAX);
        assert_eq!(held(&root)[NAMES[1]], "new");
        assert_eq!(held(&root)[NAMES[0]], "old");
        write(&root.join(GUIDED_RECORD), "an older daemon's record");
        recover(&root).unwrap();
        assert_eq!(held(&root)[NAMES[0]], "new");
        assert_eq!(held(&root)[GUIDED_RECORD], "an older daemon's record");
    }

    /// Results that a newer Sandhill was putting in place, and says more of
    /// than this one knows: nothing is moved, and nothing that was saved
    /// changes until that Sandhill is back.
    #[test]
    fn a_newer_sandhills_results_are_left_to_it() {
        let (_dir, root) = project(&NAMES[..2]);
        let stage = Stage::new(&root, &name());
        stage.begin().unwrap();
        for name in &NAMES[..2] {
            write(&stage.dir.join(name), "new");
        }
        // Said to be ready, and nothing moved.
        LEFT.set(5);
        let stopped = stage.publish(Some(b"the new record"), Vec::new());
        LEFT.set(usize::MAX);
        stopped.unwrap_err();
        stage.in_use(false);
        let at = stage.dir.join(READY);
        let ours = fs::read(&at).unwrap();
        let mut newer: Value = serde_json::from_slice(&ours).unwrap();
        let version = newer["version"].as_u64().unwrap_or_default();
        newer["version"] = json!(version + 1);
        newer["packed"] = json!("in a way that this one has never heard of");
        fs::write(&at, newer.to_string()).unwrap();
        let before = held(&root);
        assert_eq!(before[NAMES[0]], "old");
        let why = format!("{:#}", recover(&root).unwrap_err());
        assert!(why.starts_with("A newer Sandhill began a step"), "{why}");
        opened(&root, &name());
        assert_eq!(held(&root), before);
        for name in &NAMES[..2] {
            assert_eq!(fs::read_to_string(stage.dir.join(name)).unwrap(), "new");
        }
        fs::write(&at, ours).unwrap();
        recover(&root).unwrap();
        let now = held(&root);
        assert_eq!((&*now[NAMES[0]], &*now[NAMES[1]]), ("new", "new"));
        assert_eq!(now[GUIDED_RECORD], "the new record");
        assert!(!root.join(STAGED).exists());
    }

    #[test]
    fn what_is_in_the_way_is_found_before_anything_changes() {
        let (_dir, root) = project(&NAMES[..1]);
        fs::create_dir_all(root.join(NAMES[4])).unwrap();
        let stage = Stage::new(&root, &name());
        stage.begin().unwrap();
        write(&stage.dir.join(NAMES[0]), "new");
        write(&stage.dir.join(NAMES[4]), "new");
        let before = held(&root);
        let why = format!("{:#}", stage.publish(Some(b"new"), Vec::new()).unwrap_err());
        assert!(why.contains("summary.csv isn't a file"), "{why}");
        assert_eq!(held(&root), before);
        // What a link led to stays as it is.
        fs::remove_dir(root.join(NAMES[4])).unwrap();
        fs::write(root.join("elsewhere.csv"), "old").unwrap();
        symlink(root.join("elsewhere.csv"), root.join(NAMES[4])).unwrap();
        settled(&stage.dir.join(NAMES[4]), &root.join(NAMES[4])).unwrap();
        fs::remove_file(root.join("elsewhere.csv")).unwrap();
        // A file that the analyst has locked stays, too.
        fs::remove_file(root.join(NAMES[4])).unwrap();
        let mut locked = fs::metadata(root.join(NAMES[0])).unwrap().permissions();
        locked.set_readonly(true);
        fs::set_permissions(root.join(NAMES[0]), locked).unwrap();
        stage.publish(Some(b"new"), Vec::new()).unwrap_err();
        assert_eq!(held(&root), before);
        stage.discard();
        assert!(!root.join(STAGED).exists());
    }

    /// Locks `at` as Finder does.
    #[cfg(target_os = "macos")]
    fn lock(at: &Path, on: bool) {
        let mut tool = std::process::Command::new("/usr/bin/chflags");
        let flag = if on { "uchg" } else { "nouchg" };
        assert!(tool.arg(flag).arg(at).status().unwrap().success());
    }

    /// A figure drawn from the tables that new ones replace goes with them,
    /// or nothing changes at all.
    #[test]
    fn an_old_figure_that_cant_go_is_found_before_anything_changes() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |at: &Path, mode| {
            fs::set_permissions(at, fs::Permissions::from_mode(mode)).unwrap();
        };
        let (_dir, root) = project(&NAMES[..3]);
        let figure = root.join(NAMES[2]);
        let folder = root.join(FIGURES);
        let stage = Stage::new(&root, &name());
        stage.begin().unwrap();
        for name in &NAMES[..2] {
            write(&stage.dir.join(name), "new");
        }
        let publish = || stage.publish(Some(b"the new record"), vec![NAMES[2].into()]);
        let before = held(&root);
        let refused = |how: &str, named: &str| {
            let why = format!("{:#}", publish().unwrap_err());
            assert!(why.starts_with(named), "{how}: {why}");
            assert_eq!(held(&root), before, "{how}");
            assert!(!stage.dir.join(READY).exists(), "{how}");
        };
        mode(&figure, 0o444);
        refused("read-only", NAMES[2]);
        mode(&figure, 0o644);
        mode(&folder, 0o555);
        refused("a read-only folder", NAMES[2]);
        mode(&folder, 0o755);
        #[cfg(target_os = "macos")]
        for (how, at) in [("locked", &figure), ("a locked folder", &folder)] {
            lock(at, true);
            let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                refused(how, NAMES[2]);
            }));
            lock(at, false);
            caught.unwrap();
        }
        // What isn't there any more is in nobody's way.
        publish().unwrap();
        let now = held(&root);
        assert_eq!(now.get(NAMES[2]), None);
        assert_eq!((&*now[NAMES[0]], &*now[NAMES[1]]), ("new", "new"));
        assert_eq!(now[GUIDED_RECORD], "the new record");
        assert!(!root.join(STAGED).exists());
    }

    #[test]
    fn a_locked_file_or_folder_is_said_before_anything_runs() {
        use std::os::unix::fs::PermissionsExt;
        let (_dir, root) = project(&[NAMES[0]]);
        let stage = Stage::new(&root, &name());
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
        let running = Stage::new(&root, &name());
        let left = Stage::new(&root, &Stage::name(state, &another));
        let theirs = Stage::new(&root, &Stage::name(Path::new("/theirs"), &another));
        for stage in [&running, &left, &theirs] {
            stage.begin().unwrap();
        }
        left.in_use(false);
        theirs.in_use(false);
        let users = root.join(STAGED).join("mine");
        fs::create_dir(&users).unwrap();
        tidy(&root, &name());
        assert!(running.dir.is_dir() && theirs.dir.is_dir() && users.is_dir());
        assert!(!left.dir.exists());
        running.discard();
        assert!(!running.dir.exists());
    }

    #[test]
    fn a_file_that_was_cut_short_is_noticed() {
        let (_dir, root) = project(&[]);
        let stage = Stage::new(&root, &name());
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
        let (_dir, root) = project(&[]);
        let elsewhere = tempfile::tempdir().unwrap();
        let link = elsewhere.path().join("Link");
        symlink(&root, &link).unwrap();
        // However the project was reached.
        for reached in [&root, &link] {
            let stage = Stage::new(reached, &name());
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
        let stage = Stage::new(&root, &name());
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
        let stage = Stage::new(&root, &name());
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
        let stage = Stage::new(&root, &name());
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
