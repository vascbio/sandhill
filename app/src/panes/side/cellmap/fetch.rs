//! Reading a map's data from its session through the daemon's quiet
//! `cellmap_*` calls (`docs/protocol.md`), or from made-up cells. Big
//! answers come as a transfer, read in pieces of at most 4 MiB on the same
//! connection and let go when a read is cancelled. The bytes are turned
//! into the map's data off the main thread.

use std::rc::Rc;
use std::sync::Arc;

use base64::Engine;
use sandhill_proto::{
    CELLMAP_ABSENT, CELLMAP_BUSY, CELLMAP_CHANGED, CELLMAP_NAME_USED, CELLMAP_RECOLOURED, Call,
    CellMapChunk, CellMapColumnKind, CellMapDescription, CellMapGenes, CellMapInSession,
    CellMapMatrix, CellMapNames, CellMapPlace, CellMapPoints, CellMapSend, CellMapTransfer,
    CellMapValues, DirEntry, RunStarted,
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

/// Positions, and the hash of others in the same moment.
pub struct Placed {
    pub points: Held<Points>,
    pub beside: Option<String>,
}

/// The names of an object's cells, `None` for a cell without one.
pub type Names = Vec<Option<String>>;

/// The cells' names and what code about some of them needs to know, all of
/// one moment.
pub struct Seen {
    pub names: Held<Names>,
    /// The hash of the positions asked about.
    pub positions: Option<String>,
    pub object: CellMapInSession,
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
    /// The object has other cells than those picked, or shown.
    Changed,
    /// The object has other values than those shown.
    Recoloured,
    /// A name for what is sent is in use.
    Used,
    Other(String),
}

impl Failure {
    fn from_error(error: anyhow::Error) -> Self {
        let said = format!("{error:#}");
        if said.contains(CELLMAP_BUSY) {
            Failure::Busy
        } else if said.contains(CELLMAP_CHANGED) {
            Failure::Changed
        } else if said.contains(CELLMAP_RECOLOURED) {
            Failure::Recoloured
        } else if said.contains(CELLMAP_NAME_USED) {
            Failure::Used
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
    /// With the hash of those in `beside`, as they are in the same moment.
    pub async fn points(
        &self,
        place: &CellMapPlace,
        beside: Option<&CellMapPlace>,
        have: Option<&Held<Points>>,
    ) -> Result<Placed> {
        // Made-up cells are made off the main thread too, as a session's
        // bytes are read there.
        if let Source::MadeUp(m) = &self.source {
            m.answer().await?;
            let hash = m.positions_hash(place);
            let beside = beside.map(|b| m.positions_hash(b));
            if let Some(have) = have.filter(|h| h.hash == hash) {
                let points = have.clone();
                return Ok(Placed { points, beside });
            }
            let (made, place) = (m.now(), place.clone());
            return off_main(move || {
                let bytes = made.points(&place.embedding, place.components);
                Points::decode(&bytes, made.cells as u64)
            })
            .await
            .map(|points| Placed {
                points: held(hash, points),
                beside,
            });
        }
        let answer: CellMapPoints = self
            .daemon()?
            .call(Call::CellmapPoints {
                session: self.session().into(),
                path: self.path.clone(),
                embedding: place.embedding.clone(),
                components: place.components,
                beside: beside.cloned(),
            })
            .await
            .map_err(Failure::from_error)?;
        let beside = answer.beside;
        if let Some(points) = self.unchanged(have, &answer.hash, &answer.transfer) {
            return Ok(Placed { points, beside });
        }
        let bytes = self.transfer(&answer.transfer).await?;
        off_main(move || Points::decode(&bytes, answer.cells))
            .await
            .map(|points| Placed {
                points: held(answer.hash, points),
                beside,
            })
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

    /// The cells' names (barcodes).
    pub async fn names(&self, have: Option<&Held<Names>>) -> Result<Held<Names>> {
        self.names_beside(None, have).await.map(|(names, ..)| names)
    }

    /// The cells' names again, with the hash of the positions they have in
    /// `place` and what the session has, all of one moment.
    pub async fn seen(&self, place: &CellMapPlace, have: Option<&Held<Names>>) -> Result<Seen> {
        let (names, positions, object) = self.names_beside(Some(place), have).await?;
        let object =
            object.ok_or_else(|| Failure::Other("the session did not say what it has".into()))?;
        Ok(Seen {
            names,
            positions,
            object,
        })
    }

    async fn names_beside(
        &self,
        place: Option<&CellMapPlace>,
        have: Option<&Held<Names>>,
    ) -> Result<(Held<Names>, Option<String>, Option<CellMapInSession>)> {
        let read = |bytes: Vec<u8>| {
            serde_json::from_slice::<Names>(&bytes)
                .map_err(|e| format!("the cells' names didn't read: {e}"))
        };
        if let Source::MadeUp(m) = &self.source {
            m.answer().await?;
            let (hash, positions) = (m.names_hash(), place.map(|p| m.positions_hash(p)));
            let object = place.map(|_| m.object());
            if let Some(have) = have.filter(|h| h.hash == hash) {
                return Ok((have.clone(), positions, object));
            }
            let made = m.now();
            return off_main(move || read(made.names()))
                .await
                .map(|names| (held(hash, names), positions, object));
        }
        let answer: CellMapNames = self
            .daemon()?
            .call(Call::CellmapNames {
                session: self.session().into(),
                path: self.path.clone(),
                place: place.cloned(),
            })
            .await
            .map_err(Failure::from_error)?;
        let (positions, object) = (answer.positions, answer.object);
        if let Some(have) = self.unchanged(have, &answer.hash, &answer.transfer) {
            return Ok((have, positions, object));
        }
        let bytes = self.transfer(&answer.transfer).await?;
        off_main(move || read(bytes))
            .await
            .map(|names| (held(answer.hash, names), positions, object))
    }

    /// The names of the files in the session's `folder`; none when it can't
    /// be listed (the daemon never writes over a file anyway).
    pub async fn files(&self, folder: &str) -> Vec<String> {
        if let Source::MadeUp(m) = &self.source {
            return m.files.borrow().clone();
        }
        let Ok(daemon) = self.daemon() else {
            return Vec::new();
        };
        let listed = daemon.call::<Vec<DirEntry>>(Call::ListDir {
            path: folder.into(),
            sizes: false,
            marks: false,
        });
        let listed = listed.await.unwrap_or_default();
        listed.into_iter().map(|e| e.name).collect()
    }

    /// Runs code about picked cells, or a figure, if the object still has
    /// the `positions` in `place`, the `names` and the values that it is
    /// about. The run's id.
    pub async fn send(
        &self,
        place: &CellMapPlace,
        (positions, names): (&str, &str),
        send: CellMapSend,
    ) -> Result<String> {
        if let Source::MadeUp(m) = &self.source {
            m.answer().await?;
            return m.send(place, (positions, names), send);
        }
        self.daemon()?
            .call_in_order::<RunStarted>(Call::CellmapSend {
                session: self.session().into(),
                path: self.path.clone(),
                place: place.clone(),
                positions: positions.into(),
                names: names.into(),
                send,
            })
            .await
            .map(|started| started.run)
            .map_err(Failure::from_error)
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
        assert!(matches!(read(CELLMAP_CHANGED), Failure::Changed));
        assert!(matches!(read(CELLMAP_NAME_USED), Failure::Used));
        assert!(matches!(read(CELLMAP_RECOLOURED), Failure::Recoloured));
    }
}
