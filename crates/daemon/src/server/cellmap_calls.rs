//! Map calls share the same RPC connection on a local socket or over SSH.

use std::fs::File;
use std::io::Read as _;

use sandhill_proto::{
    CELLMAP_MAX_CELLS, CellMapChunk, CellMapColumnKind, CellMapGenes, CellMapNames, CellMapPoints,
    CellMapTransfer, CellMapValues, MAX_READ_BYTES,
};

use super::*;
use crate::cellmap::{self, Read};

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

impl Daemon {
    pub(super) async fn cellmap(
        &self,
        transfers: &MapTransfers,
        session: &str,
        path: &[String],
        read: Read<'_>,
    ) -> Result<Value> {
        if path.is_empty() {
            bail!("a cell map needs a variable path");
        }
        let asked = match &read {
            Read::Points { components, .. } => Some(*components),
            Read::Column { place, .. } | Read::Gene { place, .. } => place.map(|p| p.components),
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
            &read,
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
        let completion = cellmap::completion(&printed.stdout)?;
        let (file, hash, positions) = blocking(move || {
            let file = File::open(&path_on_disk)?;
            let hash = cellmap::hash(&file)?;
            // The positions as they were in the same moment, only to hash.
            let positions = match File::open(path_on_disk.with_extension("positions")) {
                Ok(file) => Some(cellmap::hash(&file)?),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(error) => return Err(error.into()),
            };
            // The descriptor stays readable after unlinking, and the file
            // disappears from disk when the last descriptor closes.
            scratch.close()?;
            Ok((file, hash, positions))
        })
        .await?;
        if matches!(read, Read::Describe) {
            if completion != "describe" {
                bail!("the session did not finish describing the cell map");
            }
            return blocking(move || Ok(serde_json::to_value(cellmap::description(file)?)?)).await;
        }

        let size = file.metadata()?.len();
        let (cells, detail) = completion.split_once('\t').unwrap_or((completion, ""));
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
            Read::Names => {
                if size < 2 {
                    bail!("the cell names file is incomplete");
                }
                serde_json::to_value(CellMapNames {
                    cells,
                    hash,
                    transfer: transfers.insert(file, size)?,
                })?
            }
            Read::Describe | Read::Genes(_) => unreachable!(),
        };
        Ok(result)
    }
}
