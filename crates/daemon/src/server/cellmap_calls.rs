//! Map calls share the same RPC connection on a local socket or over SSH.

use std::fs::File;
use std::io::Read as _;

use sandhill_proto::{
    CELLMAP_ABSENT, CELLMAP_BUSY, CELLMAP_CHANGED, CELLMAP_MAX_CELLS, CELLMAP_NAME_USED,
    CELLMAP_RECOLOURED, CellMapChunk, CellMapColumnKind, CellMapGenes, CellMapInSession,
    CellMapNames, CellMapObject, CellMapPlace, CellMapPoints, CellMapSend, CellMapTransfer,
    CellMapValues, MAX_READ_BYTES, RunStarted,
};

use super::*;
use crate::cellmap::{self, Read, pick};

pub(super) struct MapTransfers {
    // None after disconnect. An in-flight kernel read can finish after that
    // point, but its file must not be stored.
    files: Mutex<Option<HashMap<String, Download>>>,
}

struct Download {
    file: File,
    size: u64,
    offset: u64,
}

impl MapTransfers {
    pub(super) fn open() -> Self {
        Self {
            files: Mutex::new(Some(HashMap::new())),
        }
    }

    fn insert(&self, file: File, size: u64) -> Result<CellMapTransfer> {
        let id = uuid::Uuid::new_v4().simple().to_string();
        if size != 0 {
            self.files
                .lock()
                .unwrap()
                .as_mut()
                .context("the connection closed")?
                .insert(
                    id.clone(),
                    Download {
                        file,
                        size,
                        offset: 0,
                    },
                );
        }
        Ok(CellMapTransfer { id, size })
    }

    pub(super) fn disconnect(&self) {
        self.files.lock().unwrap().take();
    }

    pub(super) fn release(&self, transfer: &str) {
        if let Some(files) = self.files.lock().unwrap().as_mut() {
            files.remove(transfer);
        }
    }

    pub(super) fn read(&self, transfer: &str, offset: u64) -> Result<CellMapChunk> {
        let bytes = {
            let mut files = self.files.lock().unwrap();
            let files = files.as_mut().context("the connection closed")?;
            let download = files
                .get_mut(transfer)
                .context("there is no such cell map download on this connection")?;
            if download.offset != offset {
                bail!("the next cell map download offset is {}", download.offset);
            }
            let count = (download.size - offset).min(MAX_READ_BYTES);
            let mut bytes = vec![0; count as usize];
            if let Err(error) = download.file.read_exact(&mut bytes) {
                files.remove(transfer);
                return Err(error).context("could not read the cell map download");
            }
            download.offset += count;
            if download.offset == download.size {
                files.remove(transfer);
            }
            bytes
        };
        Ok(CellMapChunk {
            offset,
            data: BASE64.encode(bytes),
        })
    }
}

/// What a quiet read wrote.
struct Answer {
    completion: String,
    file: File,
    hash: String,
    /// The hash of the positions as they were in the same moment.
    positions: Option<String>,
    object: Option<CellMapInSession>,
}

impl Daemon {
    async fn read_map(&self, session: &str, path: &[String], read: &Read<'_>) -> Result<Answer> {
        if path.is_empty() {
            bail!("a cell map needs a variable path");
        }
        let asked = match &read {
            Read::Points {
                beside: Some(place),
                ..
            } if place.components.contains(&0) => Some(place.components),
            Read::Points { components, .. } => Some(*components),
            Read::Column { place, .. } | Read::Gene { place, .. } | Read::Names { place } => {
                place.map(|p| p.components)
            }
            _ => None,
        };
        if asked.is_some_and(|components| components.contains(&0)) {
            bail!("cell map components start at 1");
        }
        let handle = self.live(session)?;
        let info = self.session_info(session)?;
        let scratch = tempfile::Builder::new()
            .prefix("cellmap-")
            .tempdir_in(self.state.root().canonicalize()?)?;
        let path_on_disk = scratch.path().join("map");
        let code = cellmap::code(
            &info.language,
            path,
            path_on_disk
                .to_str()
                .context("invalid cell map scratch path")?,
            read,
        )
        .with_context(|| {
            format!(
                "cannot read a cell map in {} session",
                sandhill_proto::with_article(&info.language)
            )
        })?;
        let printed = variables::read_map_quietly(&handle, &self.journal, code).await?;
        if let Some(error) = &printed.error {
            bail!("could not read the cell map: {error}");
        }
        let completion = cellmap::completion(&printed.stdout)?.to_string();
        blocking(move || {
            let file = File::open(&path_on_disk)?;
            let hash = cellmap::hash(&file)?;
            let beside = |extension: &str| match File::open(path_on_disk.with_extension(extension))
            {
                Ok(file) => Ok(Some(file)),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(error) => Err(error),
            };
            let positions = beside("positions")?
                .map(|file| cellmap::hash(&file))
                .transpose()?;
            let object = beside("object")?
                .map(|file| serde_json::from_reader(std::io::BufReader::new(file)))
                .transpose()
                .context("could not read what the session has")?;
            // The descriptor stays readable after unlinking, and the file
            // disappears from disk when the last descriptor closes.
            scratch.close()?;
            Ok(Answer {
                completion,
                file,
                hash,
                positions,
                object,
            })
        })
        .await
    }

    pub(super) async fn cellmap(
        &self,
        transfers: &MapTransfers,
        session: &str,
        path: &[String],
        read: Read<'_>,
    ) -> Result<Value> {
        let Answer {
            completion,
            file,
            hash,
            positions,
            object,
        } = self.read_map(session, path, &read).await?;
        if matches!(read, Read::Describe) {
            if completion != "describe" {
                bail!("the session did not finish describing the cell map");
            }
            return blocking(move || Ok(serde_json::to_value(cellmap::description(file)?)?)).await;
        }

        let size = file.metadata()?.len();
        let (cells, detail) = completion.split_once('\t').unwrap_or((&completion, ""));
        let cells: u64 = cells.parse()?;
        if matches!(read, Read::Genes(_)) {
            if size < 2 {
                bail!("the gene names file is incomplete");
            }
            return Ok(serde_json::to_value(CellMapGenes {
                genes: cells,
                hash,
                transfer: transfers.insert(file, size)?,
            })?);
        }
        if cells > CELLMAP_MAX_CELLS {
            bail!("too many cells to map");
        }
        let result = match read {
            Read::Points { .. } => {
                let missing: u64 = detail.parse()?;
                if size != cells * 8 || missing > cells {
                    bail!("the positions file does not match the cell count");
                }
                serde_json::to_value(CellMapPoints {
                    cells,
                    missing,
                    hash,
                    beside: positions,
                    transfer: transfers.insert(file, size)?,
                })?
            }
            Read::Column { .. } | Read::Gene { .. } => {
                let kind = match detail {
                    "number" if size == cells * 8 => CellMapColumnKind::Number,
                    "category" if size >= cells * 4 + 2 => CellMapColumnKind::Category,
                    _ => bail!("the values file does not match the cell count or column type"),
                };
                serde_json::to_value(CellMapValues {
                    cells,
                    kind,
                    hash,
                    positions,
                    transfer: transfers.insert(file, size)?,
                })?
            }
            Read::Names { .. } => {
                if size < 2 {
                    bail!("the cell names file is incomplete");
                }
                serde_json::to_value(CellMapNames {
                    cells,
                    hash,
                    positions,
                    object,
                    transfer: transfers.insert(file, size)?,
                })?
            }
            Read::Describe | Read::Genes(_) => unreachable!(),
        };
        Ok(result)
    }

    /// Runs code about a map's cells, if the object at `path` still has the
    /// positions and names whose hashes are `seen`, and the values the code
    /// draws. Nothing can run in the session between the look and the code.
    pub(super) async fn send_cells(
        &self,
        session: &str,
        path: &[String],
        place: &CellMapPlace,
        seen: (&str, &str),
        send: CellMapSend,
    ) -> Result<RunStarted> {
        // A quiet look at the session's variables may come in between: then
        // the object is looked at once more.
        for turn in 0.. {
            let handle = self.live(session)?;
            let taken = handle.taken();
            let read = Read::Names { place: Some(place) };
            let answer = self.read_map(session, path, &read).await?;
            if (answer.positions.as_deref(), answer.hash.as_str()) != (Some(seen.0), seen.1) {
                bail!(CELLMAP_CHANGED);
            }
            for seen in &send.values {
                let values = Read::values(&seen.source, None);
                match self.read_map(session, path, &values).await {
                    Ok(now) if now.hash == seen.hash => {}
                    Err(error) if error.to_string() != CELLMAP_ABSENT => return Err(error),
                    _ => bail!(CELLMAP_RECOLOURED),
                }
            }
            let object = answer
                .object
                .context("the session did not say what it has")?;
            let (used, never) = if send.column {
                (&object.columns, &object.reserved_columns)
            } else {
                (&object.variables, &object.reserved)
            };
            if never.contains(&send.name) || used.contains(&send.name) && !send.replace {
                bail!(CELLMAP_NAME_USED);
            }
            let made = match send.file.clone() {
                None => None,
                // The code finds the file from the session's folder.
                Some(file) if Path::new(&file.path).parent() != Some(Path::new(&object.folder)) => {
                    bail!(
                        "the session now works in {}, where the code would not find its file",
                        object.folder
                    )
                }
                Some(file) => {
                    let cells = answer.completion.split('\t').next().unwrap_or_default();
                    let cells: usize = cells.parse()?;
                    let r = self
                        .session_info(session)?
                        .language
                        .eq_ignore_ascii_case("r");
                    let names = answer.file;
                    Some(
                        blocking(move || {
                            let names: Vec<Option<String>> =
                                serde_json::from_reader(std::io::BufReader::new(names))?;
                            let picked = pick::CellSet::from_base64(&file.cells, cells)
                                .filter(|_| names.len() == cells)
                                .context("the picked cells are of another object")?;
                            let kind = if r {
                                CellMapObject::Seurat
                            } else {
                                CellMapObject::AnnData
                            };
                            let text = pick::file_text(&names, &picked, file.lines, kind);
                            crate::fileops::create_file(&file.path, text.as_bytes())
                        })
                        .await?,
                    )
                }
            };
            let run = handle.execute_if_unchanged(send.code.clone(), taken).await;
            if run.is_err()
                && let Some(made) = made
            {
                // The code that reads it didn't run.
                let _ = std::fs::remove_file(&made.path);
            }
            match run {
                Err(error) if turn < 2 && error.to_string() == CELLMAP_BUSY => {}
                run => return run,
            }
        }
        unreachable!()
    }
}
