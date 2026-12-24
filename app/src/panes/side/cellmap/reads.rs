//! What a map reads next, and which values it may show.
//!
//! A map shows one picture: positions and a colouring that were in the
//! object at the same moment. A run in the session may change either, so
//! every finished run starts a new round in which the map reads them again,
//! and nothing read in an earlier round is shown as if it were new: the
//! picture stays, said to be from before the last run, until its place is
//! taken. A new colouring takes the map over only once its values are read.
//! Nothing here asks the session or draws; `mod.rs` does what [`Reads::next`]
//! says, one read at a time, and brings back what came.

use sandhill_proto::{CellMapMatrix, CellMapPlace, CellMapSource};
use serde::{Deserialize, Serialize};

/// What the cells are coloured by.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Colouring {
    Column {
        name: String,
    },
    Gene {
        name: String,
        /// Which of the genes that share the name, from 1.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        nth: Option<u32>,
        matrix: CellMapMatrix,
    },
}

impl Colouring {
    pub fn of(source: &CellMapSource) -> Self {
        match source.clone() {
            CellMapSource::Column { name } => Colouring::Column { name },
            CellMapSource::Gene { name, nth, matrix } => Colouring::Gene { name, nth, matrix },
        }
    }

    pub fn column(name: impl Into<String>) -> Self {
        Colouring::Column { name: name.into() }
    }

    pub fn name(&self) -> &str {
        match self {
            Colouring::Column { name } | Colouring::Gene { name, .. } => name,
        }
    }

    pub fn is_gene(&self) -> bool {
        matches!(self, Colouring::Gene { .. })
    }

    pub fn source(&self) -> CellMapSource {
        match self.clone() {
            Colouring::Column { name } => CellMapSource::Column { name },
            Colouring::Gene { name, nth, matrix } => CellMapSource::Gene { name, nth, matrix },
        }
    }
}

/// The columns and genes read last, kept so that switching back is at once.
pub const KEPT_COLUMNS: usize = 4;
pub const KEPT_GENES: usize = 20;
/// And no more memory than 20 genes of 2 million cells take: past that a
/// larger map keeps fewer.
pub const KEPT_BYTES: usize = KEPT_GENES * 2_000_000 * 8;

/// Values kept since the last run, the newest last.
struct Kept<V> {
    colouring: Colouring,
    values: V,
    bytes: usize,
}

/// Why a colouring can't be read in this round.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The object doesn't have it.
    Gone,
    Other(String),
}

/// Why nothing is read for now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hold {
    /// The session is running code: the end of the run starts a new round.
    Waiting,
    Ended,
    /// The object is no longer in the session, until a run makes it again.
    Removed,
    /// The object itself couldn't be read, until the next run.
    Trouble(String),
}

/// The next read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    Describe,
    Points(CellMapPlace),
    /// A colouring's values, with the positions they belong to checked.
    Values(Colouring, CellMapPlace),
    Genes(CellMapMatrix),
    Names,
}

/// What the map shows: the positions of `place` (known by their `hash`)
/// coloured by `colouring`, as they were in round `round`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub place: CellMapPlace,
    pub hash: String,
    pub colouring: Option<Colouring>,
    pub round: u64,
}

/// Values that came back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Came {
    Kept,
    /// The cells moved in the object since their positions were read: both
    /// are read again.
    Moved,
    /// A run finished meanwhile, so they are let go of.
    Late,
}

pub struct Reads<V> {
    /// One more after each finished run, and for Read Again.
    round: u64,
    /// Read Again: also what takes long.
    all: bool,
    hold: Option<Hold>,
    /// A busy session is asked again whether it answers by now.
    probing: bool,
    described: Option<u64>,
    /// The embedding to show, and the positions held.
    place: Option<CellMapPlace>,
    placed: Option<(CellMapPlace, String, u64)>,
    /// The colouring to show.
    wanted: Option<Colouring>,
    /// The column whose values' names are written on the map.
    named: Option<Colouring>,
    refused: Vec<(Colouring, Refusal)>,
    kept: Vec<Kept<V>>,
    painted: Option<Picture>,
    /// Whether the painted colouring takes long to read.
    slow: bool,
    /// The matrix whose genes are offered, and the names held.
    matrix: Option<CellMapMatrix>,
    genes: Option<(CellMapMatrix, u64)>,
    names: Option<u64>,
    /// How often in a row the cells had moved under the values.
    moves: u32,
}

/// After this many values in a row whose cells had moved, the map stops
/// asking until the next run.
const MOVES: u32 = 3;

impl<V> Default for Reads<V> {
    fn default() -> Self {
        Reads {
            round: 0,
            all: false,
            hold: None,
            probing: false,
            described: None,
            place: None,
            placed: None,
            wanted: None,
            named: None,
            refused: Vec::new(),
            kept: Vec::new(),
            painted: None,
            slow: false,
            matrix: None,
            genes: None,
            names: None,
            moves: 0,
        }
    }
}

impl<V: Clone> Reads<V> {
    pub fn round(&self) -> u64 {
        self.round
    }

    pub fn hold(&self) -> Option<&Hold> {
        self.hold.as_ref()
    }

    pub fn wanted(&self) -> Option<&Colouring> {
        self.wanted.as_ref()
    }

    pub fn place(&self) -> Option<&CellMapPlace> {
        self.place.as_ref()
    }

    pub fn painted(&self) -> Option<&Picture> {
        self.painted.as_ref()
    }

    /// The session finished a run, or Read Again (`all`) was pressed.
    pub fn begin(&mut self, all: bool) {
        if self.hold == Some(Hold::Ended) {
            return;
        }
        self.round += 1;
        self.all = all;
        self.hold = None;
        self.probing = false;
        self.kept.clear();
        self.refused.clear();
        self.moves = 0;
    }

    pub fn end(&mut self) {
        self.probing = false;
        self.hold = Some(Hold::Ended);
    }

    /// A read found the session busy, or couldn't read the object.
    pub fn stop(&mut self, hold: Hold) {
        self.probing = false;
        if self.hold != Some(Hold::Ended) {
            self.hold = Some(hold);
        }
    }

    /// A session that was busy is asked again. The map waits until it has
    /// [`Self::answered`], unless what it waited for is wanted no more.
    pub fn probe(&mut self) {
        self.probing = self.hold == Some(Hold::Waiting);
        if self.probing && self.next().is_none() {
            self.probing = false;
            self.hold = None;
        }
    }

    /// The session answered a read.
    pub fn answered(&mut self) {
        self.probing = false;
        if self.hold == Some(Hold::Waiting) {
            self.hold = None;
        }
    }

    /// Colours the cells by `colouring`. False, changing nothing, when the
    /// session has ended and its values aren't kept.
    pub fn pick(&mut self, colouring: Colouring) -> bool {
        let shown = self.shows(&colouring);
        if self.hold == Some(Hold::Ended) && !shown && self.kept(&colouring).is_none() {
            return false;
        }
        // Asked for again, it is tried again; at hand, it is the last to go.
        self.refused.retain(|(c, _)| *c != colouring);
        if let Some(i) = self.kept.iter().position(|k| k.colouring == colouring) {
            let kept = self.kept.remove(i);
            self.kept.push(kept);
        }
        self.wanted = Some(colouring);
        true
    }

    /// Nothing more is asked for than what the map shows.
    pub fn give_up(&mut self) {
        if let Some(painted) = &self.painted {
            self.wanted = painted.colouring.clone();
            self.place = Some(painted.place.clone());
        }
    }

    pub fn show_place(&mut self, place: CellMapPlace) {
        self.place = Some(place);
    }

    pub fn write_names_of(&mut self, column: Option<String>) {
        self.named = column.map(Colouring::column);
    }

    pub fn offer_genes_of(&mut self, matrix: Option<CellMapMatrix>) {
        self.matrix = matrix;
    }

    /// The object was described in round `round`: what to show of it, as
    /// `mod.rs` chose it.
    pub fn described(
        &mut self,
        round: u64,
        place: Option<CellMapPlace>,
        wanted: Option<Colouring>,
    ) {
        if round != self.round {
            return;
        }
        self.described = Some(round);
        self.place = place;
        self.wanted = wanted;
    }

    /// Positions came. True when they differ from those held.
    pub fn points(&mut self, round: u64, place: CellMapPlace, hash: &str) -> bool {
        let new = !matches!(&self.placed, Some((p, h, _)) if *p == place && h == hash);
        if new {
            // Values kept belong to the cells' old order.
            self.kept.clear();
            self.names = None;
        }
        self.placed = Some((place, hash.to_string(), round));
        new
    }

    /// Values came, read in `round` beside positions of hash `positions`.
    pub fn values(
        &mut self,
        round: u64,
        colouring: Colouring,
        values: V,
        bytes: usize,
        positions: Option<&str>,
    ) -> Came {
        if round != self.round {
            return Came::Late;
        }
        let here = self.placed.as_ref().map(|(_, hash, _)| hash.as_str());
        if positions.is_none() || positions != here {
            self.moves += 1;
            if self.moves >= MOVES {
                self.refuse(
                    round,
                    colouring,
                    Refusal::Other("the cells keep changing places".into()),
                );
            } else {
                self.described = None;
                if let Some((_, _, checked)) = &mut self.placed {
                    *checked = u64::MAX;
                }
            }
            return Came::Moved;
        }
        self.moves = 0;
        self.keep(colouring, values, bytes);
        Came::Kept
    }

    pub fn refuse(&mut self, round: u64, colouring: Colouring, why: Refusal) {
        if round == self.round {
            self.refused.retain(|(c, _)| *c != colouring);
            self.refused.push((colouring, why));
        }
    }

    pub fn genes(&mut self, round: u64, matrix: CellMapMatrix) {
        self.genes = Some((matrix, round));
    }

    pub fn names(&mut self, round: u64) {
        self.names = Some(round);
    }

    fn keep(&mut self, colouring: Colouring, values: V, bytes: usize) {
        self.kept.retain(|k| k.colouring != colouring);
        self.kept.push(Kept {
            colouring,
            values,
            bytes,
        });
        for (genes, most) in [(true, KEPT_GENES), (false, KEPT_COLUMNS)] {
            let of_kind = |k: &Kept<V>| k.colouring.is_gene() == genes;
            while self.kept.iter().filter(|k| of_kind(k)).count() > most
                && self.drop_oldest(Some(genes))
            {}
        }
        while self.kept.iter().map(|k| k.bytes).sum::<usize>() > KEPT_BYTES
            && self.drop_oldest(None)
        {}
    }

    /// Lets go of the values used longest ago, never of those still to be
    /// shown.
    fn drop_oldest(&mut self, genes: Option<bool>) -> bool {
        let last = self.kept.len().saturating_sub(1);
        let oldest = self.kept.iter().enumerate().position(|(i, k)| {
            i != last
                && genes.is_none_or(|g| k.colouring.is_gene() == g)
                && Some(&k.colouring) != self.wanted.as_ref()
                && Some(&k.colouring) != self.named.as_ref()
        });
        match oldest {
            Some(i) => {
                self.kept.remove(i);
                true
            }
            None => false,
        }
    }

    /// The values of `colouring` read since the last run.
    pub fn kept(&self, colouring: &Colouring) -> Option<V> {
        self.kept
            .iter()
            .find(|k| k.colouring == *colouring)
            .map(|k| k.values.clone())
    }

    /// The colourings kept, the newest first.
    #[cfg(test)]
    pub fn at_hand(&self) -> impl Iterator<Item = &Colouring> {
        self.kept.iter().rev().map(|k| &k.colouring)
    }

    pub fn refusal(&self, colouring: &Colouring) -> Option<&Refusal> {
        self.refused
            .iter()
            .find(|(c, _)| c == colouring)
            .map(|(_, why)| why)
    }

    /// Whether the map is coloured by `colouring` now.
    pub fn shows(&self, colouring: &Colouring) -> bool {
        self.painted
            .as_ref()
            .is_some_and(|p| p.colouring.as_ref() == Some(colouring))
    }

    /// The positions held, when they were checked in this round.
    fn placed_now(&self) -> Option<&(CellMapPlace, String, u64)> {
        self.placed
            .as_ref()
            .filter(|(place, _, round)| Some(place) == self.place.as_ref() && *round == self.round)
    }

    /// Whether the painted colouring is left as it was before the last run,
    /// as reading it again takes long.
    fn left(&self, colouring: &Colouring) -> bool {
        self.slow
            && !self.all
            && self.painted.as_ref().is_some_and(|p| {
                p.colouring.as_ref() == Some(colouring)
                    && self
                        .placed_now()
                        .is_some_and(|(place, hash, _)| *place == p.place && *hash == p.hash)
            })
    }

    /// Whether the picture is from before the last run.
    pub fn old(&self) -> bool {
        self.painted.as_ref().is_some_and(|p| p.round != self.round)
    }

    /// Whether it is so by choice: only Read Again reads it again.
    pub fn left_old(&self) -> bool {
        self.old() && self.wanted.as_ref().is_some_and(|w| self.left(w))
    }

    /// What to read next, if anything can be and is wanted.
    pub fn next(&self) -> Option<Next> {
        if self.hold.is_some() && !self.probing {
            return None;
        }
        if self.described != Some(self.round) {
            return Some(Next::Describe);
        }
        let place = self.place.clone()?;
        if self.placed_now().is_none() {
            return Some(Next::Points(place));
        }
        for colouring in [&self.wanted, &self.named].into_iter().flatten() {
            if self.kept(colouring).is_none()
                && self.refusal(colouring).is_none()
                && !self.left(colouring)
            {
                return Some(Next::Values(colouring.clone(), place));
            }
        }
        if let Some(matrix) = &self.matrix
            && self.genes.as_ref() != Some(&(matrix.clone(), self.round))
        {
            return Some(Next::Genes(matrix.clone()));
        }
        (self.names != Some(self.round)).then_some(Next::Names)
    }

    /// The picture to paint now, when it isn't the one shown.
    pub fn due(&self) -> Option<Picture> {
        let (place, hash, _) = self.placed_now()?;
        let here = self
            .painted
            .as_ref()
            .is_some_and(|p| p.place == *place && p.hash == *hash);
        let colouring = match &self.wanted {
            None => None,
            Some(wanted) if self.kept(wanted).is_some() => Some(wanted.clone()),
            Some(wanted) => match self.refusal(wanted) {
                // What went from the object can't be shown any more; nor
                // can old values on cells that have moved.
                Some(Refusal::Gone) if self.shows(wanted) => None,
                Some(_) if !here => None,
                _ => return None,
            },
        };
        let picture = Picture {
            place: place.clone(),
            hash: hash.clone(),
            colouring,
            round: self.round,
        };
        (self.painted.as_ref() != Some(&picture)).then_some(picture)
    }

    /// `picture` is on the screen; `slow` when its colouring took long to
    /// read.
    pub fn painted_now(&mut self, picture: Picture, slow: bool) {
        self.slow = slow;
        self.painted = Some(picture);
    }

    /// The map shows nothing any more (the object has no embedding left).
    pub fn cleared(&mut self) {
        self.painted = None;
        self.placed = None;
        self.kept.clear();
        self.names = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn gene(name: &str) -> Colouring {
        Colouring::Gene {
            name: name.into(),
            nth: None,
            matrix: CellMapMatrix::Raw,
        }
    }

    fn umap() -> CellMapPlace {
        CellMapPlace {
            embedding: "X_umap".into(),
            components: [1, 2],
        }
    }

    /// An object as it stands: which layout its cells are in, and which
    /// version its values are; some genes come and go.
    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Object {
        layout: u64,
        version: u64,
        has_cd3e: bool,
    }

    /// Values as a session answers them: of which gene, and from which
    /// state of the object.
    type Read = (Colouring, Object);

    /// A session and a map over it. Reads take a while: one is asked for,
    /// answered from the object as it is then, and arrives later.
    struct World {
        object: Object,
        running: bool,
        ended: bool,
        /// Runs that finished and that the map hasn't heard of.
        unheard: u32,
        reads: Reads<Read>,
        flight: Option<(u64, Next, Answer)>,
        /// The values and the layout on the screen.
        screen: Option<(Option<Read>, u64)>,
        layout_held: u64,
        /// The last colouring picked that the map took.
        asked: Colouring,
    }

    #[derive(Clone, Debug)]
    enum Answer {
        Busy,
        Ended,
        Gone,
        Object(Object),
    }

    impl World {
        fn new() -> Self {
            World {
                object: Object {
                    layout: 1,
                    version: 1,
                    has_cd3e: true,
                },
                running: false,
                ended: false,
                unheard: 0,
                reads: Reads::default(),
                flight: None,
                screen: None,
                layout_held: 0,
                asked: Colouring::column("leiden"),
            }
        }

        fn ask(&mut self) -> bool {
            if self.flight.is_some() {
                return false;
            }
            let Some(next) = self.reads.next() else {
                return false;
            };
            let answer = if self.ended {
                Answer::Ended
            } else if self.running {
                Answer::Busy
            } else if matches!(&next, Next::Values(c, _) if *c == gene("CD3E") && !self.object.has_cd3e)
            {
                Answer::Gone
            } else {
                Answer::Object(self.object)
            };
            self.flight = Some((self.reads.round(), next, answer));
            true
        }

        fn arrive(&mut self) {
            let Some((round, next, answer)) = self.flight.take() else {
                return;
            };
            let object = match (answer, &next) {
                (Answer::Busy, _) if round == self.reads.round() => {
                    return self.reads.stop(Hold::Waiting);
                }
                (Answer::Ended, _) => return self.reads.end(),
                (Answer::Gone, Next::Values(c, _)) => {
                    self.reads.refuse(round, c.clone(), Refusal::Gone);
                    if round == self.reads.round() {
                        self.reads.answered();
                    }
                    return self.paint();
                }
                (Answer::Object(object), _) => object,
                _ => return,
            };
            match next {
                Next::Describe => {
                    let wanted = Some(self.asked.clone());
                    self.reads.described(round, Some(umap()), wanted);
                }
                Next::Points(place) => {
                    if round == self.reads.round() {
                        self.reads.points(round, place, &object.layout.to_string());
                        self.layout_held = object.layout;
                    }
                }
                Next::Values(c, _) => {
                    let hash = object.layout.to_string();
                    self.reads
                        .values(round, c.clone(), (c, object), 8, Some(&hash));
                }
                Next::Genes(matrix) => self.reads.genes(round, matrix),
                Next::Names => self.reads.names(round),
            }
            if round == self.reads.round() {
                self.reads.answered();
            }
            self.paint();
        }

        fn paint(&mut self) {
            if let Some(picture) = self.reads.due() {
                let values = picture.colouring.as_ref().map(|c| {
                    let read = self.reads.kept(c).expect("a colouring due is at hand");
                    assert_eq!(read.0, *c, "the values are of the colouring named");
                    read
                });
                self.screen = Some((values, self.layout_held));
                self.reads.painted_now(picture, false);
            }
        }

        fn hear(&mut self) {
            if self.unheard > 0 {
                self.unheard -= 1;
                self.reads.begin(false);
            }
        }

        /// Whatever happened, the screen is one picture that says what it is.
        fn check(&self) {
            if let Some((values, layout)) = &self.screen {
                let picture = self.reads.painted().unwrap();
                assert_eq!(picture.hash, layout.to_string());
                assert_eq!(values.as_ref().map(|v| &v.0), picture.colouring.as_ref());
                if let Some((_, object)) = values {
                    assert_eq!(
                        object.layout, *layout,
                        "colours belong to the cells' places"
                    );
                }
            }
            let genes = self.reads.at_hand().filter(|c| c.is_gene()).count();
            assert!(genes <= KEPT_GENES);
            assert!(self.reads.at_hand().count() - genes <= KEPT_COLUMNS);
        }

        /// Everything asked for is read and every run heard of.
        fn settle(&mut self) {
            for _ in 0..200 {
                self.hear();
                if self.flight.is_some() {
                    self.arrive();
                } else if !self.ask() && self.unheard == 0 {
                    if self.running || self.reads.hold() != Some(&Hold::Waiting) {
                        return;
                    }
                    // It was busy with something else than a run.
                    self.reads.probe();
                }
                self.check();
            }
            panic!("the map never stops reading");
        }
    }

    #[derive(Clone, Debug)]
    enum Event {
        Pick(u8),
        Ask,
        Arrive,
        RunStarts,
        /// A run ends, having changed the values, moved the cells, or taken
        /// or brought back a gene.
        RunEnds {
            values: bool,
            moves: bool,
            gene: bool,
        },
        /// It was busy with something else, and no longer is.
        Frees,
        Probe,
        Hear,
        ReadAgain,
        Ends,
    }

    fn event() -> impl Strategy<Value = Event> {
        prop_oneof![
            5 => (0u8..30).prop_map(Event::Pick),
            8 => Just(Event::Ask),
            8 => Just(Event::Arrive),
            3 => Just(Event::RunStarts),
            4 => any::<(bool, bool, bool)>().prop_map(|(values, moves, gene)| Event::RunEnds {
                values, moves, gene
            }),
            1 => Just(Event::Frees),
            2 => Just(Event::Probe),
            4 => Just(Event::Hear),
            1 => Just(Event::ReadAgain),
            1 => prop::bool::weighted(0.1).prop_map(|e| if e { Event::Ends } else { Event::Ask }),
        ]
    }

    fn colouring(k: u8) -> Colouring {
        match k {
            0..=1 => gene("CD3E"),
            2..=6 => Colouring::column(format!("column {k}")),
            _ => gene(&format!("gene {k}")),
        }
    }

    proptest! {
        /// Whatever is picked, run, read and heard in whatever order, the
        /// map shows colours with the cells they belong to and names what
        /// it shows; and once all is quiet it shows what was asked for as
        /// the object is now, or says that the picture is old.
        #[test]
        fn a_map_never_shows_old_colours_as_new(events in prop::collection::vec(event(), 0..80)) {
            let mut world = World::new();
            for event in events {
                match event {
                    Event::Pick(k) => {
                        let c = colouring(k);
                        if world.reads.pick(c.clone()) {
                            world.asked = c;
                            world.paint();
                        } else {
                            prop_assert_eq!(world.reads.hold(), Some(&Hold::Ended));
                        }
                    }
                    Event::Ask => { world.ask(); }
                    Event::Arrive => world.arrive(),
                    Event::RunStarts => world.running = !world.ended,
                    Event::RunEnds { values, moves, gene } => if world.running {
                        world.running = false;
                        world.unheard += 1;
                        world.object.version += u64::from(values || moves);
                        world.object.layout += u64::from(moves);
                        world.object.has_cd3e ^= gene;
                    },
                    Event::Frees => world.running = false,
                    Event::Probe => world.reads.probe(),
                    Event::Hear => world.hear(),
                    Event::ReadAgain => world.reads.begin(true),
                    Event::Ends => { world.ended = true; world.running = false; }
                }
                world.check();
            }
            world.settle();
            if world.ended {
                return Ok(());
            }
            if world.running {
                // It waits, and says so if what it shows is from before.
                let (reads, asked) = (&world.reads, &world.asked);
                prop_assert!(
                    reads.hold() == Some(&Hold::Waiting) || (reads.shows(asked) && !reads.old())
                        || matches!(reads.refusal(asked), Some(Refusal::Gone))
                );
                return Ok(());
            }
            let gone = world.asked == gene("CD3E") && !world.object.has_cd3e;
            let (values, layout) = world.screen.clone().expect("a map with positions shows them");
            if gone {
                prop_assert_ne!(values.map(|v| v.0), Some(world.asked.clone()), "a gene that went");
            } else {
                prop_assert_eq!(layout, world.object.layout);
                prop_assert_eq!(values, Some((world.asked.clone(), world.object)));
                prop_assert!(!world.reads.old());
            }
        }

        /// The last 20 genes and 4 columns stay at hand, the one shown and
        /// the one whose names are written among them, within the memory
        /// allowed.
        #[test]
        fn the_genes_read_last_stay_at_hand(
            picks in prop::collection::vec(0u8..60, 1..120),
            bytes in prop_oneof![Just(8usize), Just(KEPT_BYTES / 7), Just(KEPT_BYTES * 2)],
        ) {
            let mut reads: Reads<Read> = Reads::default();
            let object = Object { layout: 1, version: 1, has_cd3e: true };
            reads.described(0, Some(umap()), None);
            reads.points(0, umap(), "1");
            reads.write_names_of(Some("column 2".into()));
            let named = Colouring::column("column 2");
            reads.values(0, named.clone(), (named.clone(), object), 8, Some("1"));
            let mut newest: Vec<Colouring> = Vec::new();
            for k in picks {
                let c = colouring(k);
                reads.pick(c.clone());
                if reads.kept(&c).is_none() {
                    reads.values(0, c.clone(), (c.clone(), object), bytes, Some("1"));
                }
                newest.retain(|n| *n != c);
                newest.push(c.clone());
                prop_assert!(reads.kept(&c).is_some(), "the one picked");
                prop_assert!(reads.kept(&named).is_some(), "the one whose names are written");
                let at_hand: Vec<_> = reads.at_hand().cloned().collect();
                prop_assert!(at_hand.iter().filter(|c| c.is_gene()).count() <= KEPT_GENES);
                prop_assert!(at_hand.iter().filter(|c| !c.is_gene()).count() <= KEPT_COLUMNS);
                if bytes == 8 {
                    // Room for all: exactly the 20 genes picked last.
                    let mut last: Vec<_> = newest.iter().rev().filter(|c| c.is_gene()).collect();
                    last.truncate(KEPT_GENES);
                    let genes: Vec<_> = at_hand.iter().filter(|c| c.is_gene()).collect();
                    prop_assert_eq!(genes, last);
                } else {
                    prop_assert!(at_hand.len() <= 9, "a large map keeps fewer");
                }
            }
        }
    }

    /// A map that shows `colouring`, read and painted.
    fn showing(colouring: &Colouring, slow: bool) -> Reads<u32> {
        let mut reads: Reads<u32> = Reads::default();
        reads.described(0, Some(umap()), Some(colouring.clone()));
        reads.points(0, umap(), "a");
        reads.values(0, colouring.clone(), 7, 8, Some("a"));
        let due = reads.due().unwrap();
        reads.painted_now(due, slow);
        reads
    }

    #[test]
    fn a_gene_picked_meanwhile_is_not_taken_over_by_one_that_comes_late() {
        let mut reads = showing(&gene("CD3E"), false);
        // MS4A1 is asked for, then CD3E again before it comes.
        reads.pick(gene("MS4A1"));
        assert_eq!(reads.next(), Some(Next::Values(gene("MS4A1"), umap())));
        reads.pick(gene("CD3E"));
        assert_eq!(
            reads.values(0, gene("MS4A1"), 8, 8, Some("a")),
            Came::Kept,
            "kept for later"
        );
        assert_eq!(reads.due(), None, "the map stays on CD3E");
        reads.pick(gene("MS4A1"));
        assert_eq!(reads.due().unwrap().colouring, Some(gene("MS4A1")));
    }

    #[test]
    fn after_the_session_ends_only_what_was_read_can_be_picked() {
        let mut reads = showing(&gene("CD3E"), false);
        reads.end();
        assert!(!reads.pick(gene("MS4A1")));
        assert_eq!(reads.wanted(), Some(&gene("CD3E")), "the map keeps its own");
        assert!(reads.pick(gene("CD3E")));
        assert_eq!(reads.next(), None);
        reads.begin(false);
        assert_eq!(reads.hold(), Some(&Hold::Ended), "it stays ended");
    }

    #[test]
    fn a_busy_session_is_asked_again_and_waited_for_until_it_answers() {
        let mut reads = showing(&gene("CD3E"), false);
        reads.pick(gene("MS4A1"));
        let next = reads.next();
        reads.stop(Hold::Waiting);
        assert_eq!(reads.next(), None);
        // Asked again, and still busy: it waits all the while.
        reads.probe();
        assert_eq!(
            (reads.next(), reads.hold()),
            (next.clone(), Some(&Hold::Waiting))
        );
        reads.stop(Hold::Waiting);
        assert_eq!(reads.next(), None);
        reads.probe();
        reads.values(0, gene("MS4A1"), 8, 8, Some("a"));
        reads.answered();
        assert_eq!(reads.hold(), None);
        assert_eq!(reads.due().unwrap().colouring, Some(gene("MS4A1")));
    }

    /// Found by the property test above (a gene is shown, a run starts, a
    /// column is picked and the map asks for it, the gene is picked again,
    /// the session is free again): the map said that it waited for the
    /// session, and asked it over and over for nothing.
    #[test]
    fn a_map_that_wants_nothing_more_stops_waiting() {
        let mut reads = showing(&gene("CD3E"), false);
        reads.genes(0, CellMapMatrix::X);
        reads.names(0);
        assert_eq!(reads.next(), None, "it has all it wants");
        reads.pick(Colouring::column("column 2"));
        assert!(reads.next().is_some());
        reads.stop(Hold::Waiting);
        reads.pick(gene("CD3E"));
        reads.probe();
        assert_eq!((reads.next(), reads.hold()), (None, None));
    }

    /// Found by the property test above (a run starts, the map asks, the
    /// session is free again and then ends): the map went on asking a
    /// session that had ended while it was being asked again.
    #[test]
    fn a_session_that_ends_while_it_is_asked_again_is_left_alone() {
        let mut reads = showing(&gene("CD3E"), false);
        reads.pick(gene("MS4A1"));
        reads.stop(Hold::Waiting);
        reads.probe();
        reads.end();
        assert_eq!((reads.next(), reads.hold()), (None, Some(&Hold::Ended)));
        reads.probe();
        assert_eq!(reads.next(), None);
    }

    #[test]
    fn a_gene_that_takes_long_is_left_until_asked_for_again() {
        let mut reads = showing(&gene("CD3E"), true);
        reads.names(0);
        reads.begin(false);
        assert!(reads.old());
        reads.described(1, Some(umap()), Some(gene("CD3E")));
        assert_eq!(reads.next(), Some(Next::Points(umap())));
        reads.points(1, umap(), "a");
        assert!(
            reads.left_old(),
            "the same cells: the old colours stay, and are said to be old"
        );
        assert_eq!(reads.next(), Some(Next::Names));
        // Read Again reads it, and so does a run that moves the cells.
        let mut again = showing(&gene("CD3E"), true);
        again.begin(true);
        again.described(1, Some(umap()), Some(gene("CD3E")));
        again.points(1, umap(), "a");
        assert_eq!(again.next(), Some(Next::Values(gene("CD3E"), umap())));
        reads.points(1, umap(), "b");
        assert!(!reads.left_old());
        assert_eq!(reads.next(), Some(Next::Values(gene("CD3E"), umap())));
    }

    #[test]
    fn cells_that_never_stay_put_are_not_asked_for_forever() {
        let mut reads = showing(&gene("CD3E"), false);
        reads.pick(gene("LYZ"));
        for k in 0..MOVES {
            assert_eq!(
                reads.values(0, gene("LYZ"), 1, 8, Some(&format!("moved {k}"))),
                Came::Moved
            );
            if k + 1 < MOVES {
                assert_eq!(reads.next(), Some(Next::Describe));
                reads.described(0, Some(umap()), Some(gene("LYZ")));
                assert_eq!(reads.next(), Some(Next::Points(umap())));
                reads.points(0, umap(), "a");
            }
        }
        assert!(matches!(
            reads.refusal(&gene("LYZ")),
            Some(Refusal::Other(_))
        ));
    }
}
