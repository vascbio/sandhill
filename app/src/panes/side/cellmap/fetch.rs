//! Reading a map's data from its session through the daemon's quiet
//! `cellmap_*` calls (`docs/protocol.md`), or from made-up cells. Big
//! answers come as a transfer, read in pieces of at most 4 MiB on the same
//! connection and let go when a read is cancelled. The bytes are turned
//! into the map's data off the main thread.

use std::rc::Rc;
use std::sync::Arc;

use base64::Engine;
use sandhill_proto::{
    CELLMAP_ABSENT, CELLMAP_BUSY, Call, CellMapChunk, CellMapColumnKind, CellMapDescription,
    CellMapGenes, CellMapMatrix, CellMapNames, CellMapPlace, CellMapPoints, CellMapTransfer,
    CellMapValues,
};

use super::cells::{Points, Values};
use super::genes::Genes;
use super::made_up::{self, MadeUp};
use super::reads::Colouring;
use crate::daemon::Daemon;

/// Where a map's data comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// The object in this session (its id).
    Session(String),
    /// Made-up cells (the check aid's and the tests').
    MadeUp(Rc<MadeUp>),
}

/// Something read, with the hash the daemon gave its bytes: read again and
/// unchanged, the bytes aren't sent again.
#[derive(Debug)]
pub struct Held<T> {
    pub hash: String,
    pub data: Arc<T>,
}

impl<T> Clone for Held<T> {
    fn clone(&self) -> Self {
        Held {
            hash: self.hash.clone(),
            data: self.data.clone(),
        }
    }
}

/// A colouring's values, and the hash of the cells' positions in the same
/// moment.
pub struct Coloured {
    pub values: Held<Values>,
    pub positions: Option<String>,
}

/// Why a read gave nothing.
#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    /// The session is running code: the map waits for the next idle moment.
    Busy,
    /// A newer read took its place, or the tab closed.
    Cancelled,
    /// The object doesn't have it.
    Absent,
    /// The session no longer has the object.
    Removed,
    Other(String),
}

impl Failure {
    fn from_error(error: anyhow::Error) -> Self {
        let said = format!("{error:#}");
        if said.contains(CELLMAP_BUSY) {
            Failure::Busy
        } else if said.contains(CELLMAP_ABSENT) {
            Failure::Absent
        } else if said.contains("no variable named ") || said.contains("no part named ") {
            Failure::Removed
        } else {
            Failure::Other(plain(&said))
        }
    }
}

/// What went wrong, without the words around it that only say which program
/// passed it on.
fn plain(said: &str) -> String {
    let mut said = said.trim();
    for before in ["daemon error: ", "could not read the cell map: ", "ERROR: "] {
        said = said.strip_prefix(before).unwrap_or(said);
    }
    said.to_string()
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
        if let Source::MadeUp(m) = &self.source {
            m.answer().await?;
            return Ok(m.describe());
        }
        self.daemon()?
            .call::<CellMapDescription>(Call::CellmapDescribe {
                session: self.session().into(),
                path: self.path.clone(),
            })
            .await
            .map_err(Failure::from_error)
    }

    /// Every cell's position in `place`: `have` again when it is still that.
    pub async fn points(
        &self,
        place: &CellMapPlace,
        have: Option<&Held<Points>>,
    ) -> Result<Held<Points>> {
        // Made-up cells are made off the main thread too, as a session's
        // bytes are read there.
        if let Source::MadeUp(m) = &self.source {
            m.answer().await?;
            let hash = m.positions_hash(place);
            if let Some(have) = have.filter(|h| h.hash == hash) {
                return Ok(have.clone());
            }
            let (made, place) = (m.now(), place.clone());
            return off_main(move || {
                let bytes = made.points(&place.embedding, place.components);
                Points::decode(&bytes, made.cells as u64)
            })
            .await
            .map(|points| held(hash, points));
        }
        let answer: CellMapPoints = self
            .daemon()?
            .call(Call::CellmapPoints {
                session: self.session().into(),
                path: self.path.clone(),
                embedding: place.embedding.clone(),
                components: place.components,
            })
            .await
            .map_err(Failure::from_error)?;
        if let Some(have) = self.unchanged(have, &answer.hash, &answer.transfer) {
            return Ok(have);
        }
        let bytes = self.transfer(&answer.transfer).await?;
        off_main(move || Points::decode(&bytes, answer.cells))
            .await
            .map(|points| held(answer.hash, points))
    }

    /// Every cell's value in `colouring`, read beside the positions of
    /// `place`; `have` again when they are still those.
    pub async fn values(
        &self,
        colouring: &Colouring,
        place: &CellMapPlace,
        have: Option<&Held<Values>>,
    ) -> Result<Coloured> {
        if let Source::MadeUp(m) = &self.source {
            m.answer().await?;
            let (made, colouring) = (m.now(), colouring.clone());
            let positions = Some(m.positions_hash(place));
            let hash = m.values_hash(&colouring);
            let values = off_main(move || match made.values(&colouring) {
                None => Ok(None),
                Some((kind, bytes)) => Values::decode(&bytes, made.cells as u64, kind).map(Some),
            })
            .await?
            .ok_or(Failure::Absent)?;
            return Ok(Coloured {
                values: held(hash, values),
                positions,
            });
        }
        let answer: CellMapValues = self
            .daemon()?
            .call(Call::CellmapValues {
                session: self.session().into(),
                path: self.path.clone(),
                source: colouring.source(),
                place: Some(place.clone()),
            })
            .await
            .map_err(Failure::from_error)?;
        let positions = answer.positions;
        if let Some(values) = self.unchanged(have, &answer.hash, &answer.transfer) {
            return Ok(Coloured { values, positions });
        }
        let bytes = self.transfer(&answer.transfer).await?;
        let (cells, kind): (u64, CellMapColumnKind) = (answer.cells, answer.kind);
        off_main(move || Values::decode(&bytes, cells, kind))
            .await
            .map(|values| Coloured {
                values: held(answer.hash, values),
                positions,
            })
    }

    /// The names of `matrix`'s genes.
    pub async fn genes(
        &self,
        matrix: &CellMapMatrix,
        have: Option<&Held<Genes>>,
    ) -> Result<Held<Genes>> {
        if let Source::MadeUp(m) = &self.source {
            m.answer().await?;
            return Ok(held(
                "made up".into(),
                Genes::new(matrix.clone(), made_up::genes()),
            ));
        }
        let answer: CellMapGenes = self
            .daemon()?
            .call(Call::CellmapGenes {
                session: self.session().into(),
                path: self.path.clone(),
                matrix: matrix.clone(),
            })
            .await
            .map_err(Failure::from_error)?;
        let have = have.filter(|h| h.data.matrix == *matrix);
        if let Some(have) = self.unchanged(have, &answer.hash, &answer.transfer) {
            return Ok(have);
        }
        let bytes = self.transfer(&answer.transfer).await?;
        let matrix = matrix.clone();
        off_main(move || {
            serde_json::from_slice(&bytes)
                .map(|names| Genes::new(matrix, names))
                .map_err(|e| format!("the genes' names didn't read: {e}"))
        })
        .await
        .map(|genes| held(answer.hash, genes))
    }

    /// The cells' names (barcodes), `None` for a cell without one.
    pub async fn names(
        &self,
        have: Option<&Held<Vec<Option<String>>>>,
    ) -> Result<Held<Vec<Option<String>>>> {
        let read = |bytes: Vec<u8>| {
            serde_json::from_slice::<Vec<Option<String>>>(&bytes)
                .map_err(|e| format!("the cells' names didn't read: {e}"))
        };
        if let Source::MadeUp(m) = &self.source {
            m.answer().await?;
            if let Some(have) = have {
                return Ok(have.clone());
            }
            let cells = m.cells;
            return off_main(move || read(made_up::names(cells)))
                .await
                .map(|names| held("made up".into(), names));
        }
        let answer: CellMapNames = self
            .daemon()?
            .call(Call::CellmapNames {
                session: self.session().into(),
                path: self.path.clone(),
            })
            .await
            .map_err(Failure::from_error)?;
        if let Some(have) = self.unchanged(have, &answer.hash, &answer.transfer) {
            return Ok(have);
        }
        let bytes = self.transfer(&answer.transfer).await?;
        off_main(move || read(bytes))
            .await
            .map(|names| held(answer.hash, names))
    }

    /// What is held already, when `hash` says the daemon has the same: the
    /// transfer is let go of unread.
    fn unchanged<T>(
        &self,
        have: Option<&Held<T>>,
        hash: &str,
        transfer: &CellMapTransfer,
    ) -> Option<Held<T>> {
        let have = have.filter(|h| !hash.is_empty() && h.hash == hash)?;
        if transfer.size > 0
            && let Some(daemon) = &self.daemon
        {
            daemon.fire(Call::CellmapRelease {
                transfer: transfer.id.clone(),
            });
        }
        Some(have.clone())
    }

    /// A transfer's bytes, read in pieces; let go of when the read is no
    /// longer wanted.
    async fn transfer(&self, transfer: &CellMapTransfer) -> Result<Vec<u8>> {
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
        }
        Ok(bytes)
    }
}

fn held<T>(hash: String, data: T) -> Held<T> {
    Held {
        hash,
        data: Arc::new(data),
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_read_is_said_plainly() {
        let read = |said: &str| Failure::from_error(anyhow::anyhow!("daemon error: {said}"));
        let r = "could not read the cell map: ERROR: Error in .find(.path): no variable named seu";
        assert!(matches!(read(r), Failure::Removed));
        let r = "could not read the cell map: ERROR: subscript out of bounds\n";
        let Failure::Other(why) = read(r) else {
            panic!("not another failure");
        };
        assert_eq!(why, "subscript out of bounds");
        assert!(matches!(read(CELLMAP_BUSY), Failure::Busy));
        assert!(matches!(read(CELLMAP_ABSENT), Failure::Absent));
    }
}
