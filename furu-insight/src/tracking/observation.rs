//! One coherent board sample. No live process references cross this boundary.
use crate::deck::Observation;
use crate::inference::Counts;
use crate::{Card, CardZone, KnownCard, MyCards};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Default)]
pub(crate) struct LogCursor {
    // Identity tokens only. Reader owns all address interpretation.
    pub game: usize,
    pub log: usize,
    pub processed: usize,
}

#[test]
fn log_resume_requires_the_same_game_log_and_continuous_count() {
    let cursor = LogCursor {
        game: 1,
        log: 42,
        processed: 9,
    };
    assert_eq!(cursor.start(1, 42, 10), 9);
    assert_eq!(cursor.start(1, 42, 9), 9);
    assert_eq!(cursor.start(1, 42, 8), 0);
    assert_eq!(cursor.start(1, 43, 10), 0);
    assert_eq!(cursor.start(2, 42, 10), 0);
}
impl LogCursor {
    pub fn start(self, game: usize, log: usize, count: usize) -> usize {
        if self.game == game && self.log == log && self.processed <= count {
            self.processed
        } else {
            0
        }
    }
}

pub(crate) struct Frame {
    pub cursor: LogCursor,
    pub observed: Observations,
    pub me: MyCards,
    pub counts: Option<Counts>,
}

#[derive(Debug)]
pub(crate) enum GameEvent {
    ReplayStart,
    /// A movement may be missing. Also invalidate known additional-card positions.
    Gap,
    /// Ordinary inference lost continuity, but no additional-card move is implied.
    InferenceGap,
    FromBag(i32, Card, CardZone),
    ToBag(i32),
    DeckMove {
        from: Option<CardZone>,
        to: Option<CardZone>,
    },
    Draw,
    Cover,
    LeaveHand,
    Return(i32, CardZone),
    Reshuffle,
    Transferred(i32),
    Played(i32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CardOwner {
    Local,
    Opponent,
    Unknown,
}

#[derive(Default)]
pub(crate) struct Observations {
    pub events: Vec<GameEvent>,
    pub mine: Observation,
    pub selected: HashSet<i32>,
    /// Printed identities for repeated faces in the local selection.
    pub printed: HashMap<i32, Card>,
    pub transferred: HashSet<i32>,
    pub owners: HashMap<i32, CardOwner>,
    pub public: Vec<(i32, KnownCard)>,
}
impl Observations {
    pub fn shown(&mut self, instance: i32, owner: CardOwner, card: Card, public: bool) {
        // Confirming our own cards does not show them to the other player.
        if !public && owner != CardOwner::Opponent {
            return;
        }
        self.owner(instance, owner);
        // A log entry proves identity, not current location. Live zones are read later.
        self.public.push((
            instance,
            KnownCard {
                card,
                zone: CardZone::Unknown,
                used: None,
            },
        ));
    }

    pub fn owner(&mut self, id: i32, owner: CardOwner) {
        if owner == CardOwner::Unknown {
            return;
        }
        self.owners
            .entry(id)
            .and_modify(|previous| {
                if *previous != owner {
                    *previous = CardOwner::Unknown
                }
            })
            .or_insert(owner);
    }
}
