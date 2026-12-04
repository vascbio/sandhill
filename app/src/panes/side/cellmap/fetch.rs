//! Reading a map's data from its session through the daemon's quiet
//! `cellmap_*` calls (`docs/protocol.md`), or from made-up cells. Big
//! answers come as a transfer, read in pieces of at most 4 MiB on the same
//! connection and let go when a read is cancelled. The bytes are turned
//! into the map's data off the main thread.

use std::rc::Rc;
use std::sync::Arc;

use base64::Engine;
use sandhill_proto::{
    CELLMAP_BUSY, Call, CellMapChunk, CellMapColumnKind, CellMapDescription, CellMapNames,
    CellMapPoints, CellMapSource, CellMapTransfer, CellMapValues,
};

use super::cells::{Points, Values};
use super::made_up;
use crate::daemon::Daemon;

/// Where a map's data comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// The object in this session (its id).
    Session(String),
    /// Made-up cells, this many (the check aid's).
    MadeUp(usize),
}

/// Why a read gave nothing.
#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    /// The session is running code: the map waits for the next idle moment.
    Busy,
    /// A newer read took its place, or the tab closed.
    Cancelled,
    Other(String),
}

impl Failure {
    fn from_error(error: anyhow::Error) -> Self {
        let said = format!("{error:#}");
        if said.contains(CELLMAP_BUSY) {
            Failure::Busy
        } else {
            Failure::Other(said)
        }
    }
}

type Result<T> = std::result::Result<T, Failure>;

/// What one read needs: the daemon, the source, the object's path, and
/// whether it was cancelled meanwhile.
pub struct Reader {
    pub daemon: Option<Rc<Daemon>>,
    pub source: Source,
    pub path: Vec<String>,
    pub current: Box<dyn Fn() -> bool>,
}

impl Reader {
    fn daemon(&self) -> Result<&Rc<Daemon>> {
        self.daemon
            .as_ref()
            .ok_or_else(|| Failure::Other("not connected to sandhilld".into()))
    }

    fn session(&self) -> &str {
        match &self.source {
            Source::Session(s) => s,
            Source::MadeUp(_) => "",
        }
    }

    pub async fn describe(&self) -> Result<CellMapDescription> {
        if let Source::MadeUp(n) = self.source {
            return Ok(made_up::describe(n));
        }
        self.daemon()?
            .call::<CellMapDescription>(Call::CellmapDescribe {
                session: self.session().into(),
                path: self.path.clone(),
            })
            .await
            .map_err(Failure::from_error)
    }

    /// Every cell's position in `embedding`'s components `[a, b]` (from 1),
    /// `progress` told the bytes read so far of all.
    pub async fn points(
        &self,
        embedding: &str,
        components: [u32; 2],
        progress: &dyn Fn(u64, u64),
    ) -> Result<Arc<Points>> {
        // Made-up cells are made off the main thread too, as a session's
        // bytes are read there.
        if let Source::MadeUp(n) = self.source {
            let embedding = embedding.to_string();
            return off_main(move || {
                Points::decode(&made_up::points(n, &embedding, components), n as u64).map(Arc::new)
            })
            .await;
        }
        let (bytes, cells) = {
            let answer: CellMapPoints = self
                .daemon()?
                .call(Call::CellmapPoints {
                    session: self.session().into(),
                    path: self.path.clone(),
                    embedding: embedding.into(),
                    components,
                })
                .await
                .map_err(Failure::from_error)?;
            (
                self.transfer(&answer.transfer, progress).await?,
                answer.cells,
            )
        };
        off_main(move || Points::decode(&bytes, cells).map(Arc::new)).await
    }

    /// Column `name`'s value for every cell.
    pub async fn values(&self, name: &str, progress: &dyn Fn(u64, u64)) -> Result<Arc<Values>> {
        if let Source::MadeUp(n) = self.source {
            let name = name.to_string();
            return off_main(move || {
                let (kind, bytes) =
                    made_up::values(n, &name).ok_or_else(|| format!("no column {name}"))?;
                decode_values(&bytes, n as u64, kind)
            })
            .await;
        }
        let (bytes, cells, kind) = {
            let answer: CellMapValues = self
                .daemon()?
                .call(Call::CellmapValues {
                    session: self.session().into(),
                    path: self.path.clone(),
                    source: CellMapSource::Column { name: name.into() },
                })
                .await
                .map_err(Failure::from_error)?;
            (
                self.transfer(&answer.transfer, progress).await?,
                answer.cells,
                answer.kind,
            )
        };
        off_main(move || decode_values(&bytes, cells, kind)).await
    }

    /// The cells' names (barcodes), `None` for a cell without one.
    pub async fn names(&self) -> Result<Arc<Vec<Option<String>>>> {
        let made = match self.source {
            Source::MadeUp(n) => Some(n),
            Source::Session(_) => None,
        };
        let bytes = if made.is_some() {
            Vec::new()
        } else {
            let answer: CellMapNames = self
                .daemon()?
                .call(Call::CellmapNames {
                    session: self.session().into(),
                    path: self.path.clone(),
                })
                .await
                .map_err(Failure::from_error)?;
            self.transfer(&answer.transfer, &|_, _| {}).await?
        };
        off_main(move || {
            let bytes = made.map_or(bytes, made_up::names);
            serde_json::from_slice::<Vec<Option<String>>>(&bytes)
                .map(Arc::new)
                .map_err(|e| format!("the cells' names didn't read: {e}"))
        })
        .await
    }

    /// A transfer's bytes, read in pieces; let go of when the read is no
    /// longer wanted.
    async fn transfer(
        &self,
        transfer: &CellMapTransfer,
        progress: &dyn Fn(u64, u64),
    ) -> Result<Vec<u8>> {
        let daemon = self.daemon()?.clone();
        let size = transfer.size;
        let mut bytes = Vec::with_capacity(usize::try_from(size).unwrap_or(0));
        while (bytes.len() as u64) < size {
            if !(self.current)() {
                daemon.fire(Call::CellmapRelease {
                    transfer: transfer.id.clone(),
                });
                return Err(Failure::Cancelled);
            }
            let chunk: CellMapChunk = daemon
                .call(Call::CellmapRead {
                    transfer: transfer.id.clone(),
                    offset: bytes.len() as u64,
                })
                .await
                .map_err(Failure::from_error)?;
            let piece = base64::engine::general_purpose::STANDARD
                .decode(chunk.data.trim())
                .map_err(|e| Failure::Other(format!("a piece of the map didn't read: {e}")))?;
            if piece.is_empty() {
                return Err(Failure::Other("the map's data ended early".into()));
            }
            bytes.extend_from_slice(&piece);
            progress(bytes.len() as u64, size);
        }
        Ok(bytes)
    }
}

fn decode_values(
    bytes: &[u8],
    cells: u64,
    kind: CellMapColumnKind,
) -> std::result::Result<Arc<Values>, String> {
    Values::decode(bytes, cells, kind).map(Arc::new)
}

/// `work` on the daemon link's threads, so millions of cells don't hold up
/// the window.
async fn off_main<T: Send + 'static>(
    work: impl FnOnce() -> std::result::Result<T, String> + Send + 'static,
) -> Result<T> {
    crate::daemon::runtime()
        .spawn_blocking(work)
        .await
        .map_err(|e| Failure::Other(e.to_string()))?
        .map_err(Failure::Other)
}
