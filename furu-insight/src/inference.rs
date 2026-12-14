//! Inference over public observations only. Each bit is a local hypothesis
//! slot, never a game ID for an unrevealed card.
use crate::catalog::{CardKind, NORMAL_COUNT};
const ALL_SLOTS: u8 = (1 << NORMAL_COUNT) - 1;
use crate::{Card, CardZone, KnownCard};
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckPossibilities {
    pub deck_size: usize,
    /// Union of named cards across compatible draw piles, including guaranteed.
    pub possible: Vec<Card>,
    /// Intersection across all compatible draw piles.
    pub guaranteed: Vec<Card>,
    pub unknown_min: usize,
    pub unknown_max: usize,
}

#[derive(Default)]
struct Summary {
    possible: Vec<Card>,
    guaranteed: Vec<Card>,
    unknown_min: usize,
    unknown_max: usize,
}

fn results(counts: Counts, hand: Summary, deck: Summary) -> (HandPossibilities, DeckPossibilities) {
    (
        HandPossibilities {
            hand_size: counts.hand,
            possible: hand.possible,
            guaranteed: hand.guaranteed,
            unknown_min: hand.unknown_min,
            unknown_max: hand.unknown_max,
        },
        DeckPossibilities {
            deck_size: counts.deck,
            possible: deck.possible,
            guaranteed: deck.guaranteed,
            unknown_min: deck.unknown_min,
            unknown_max: deck.unknown_max,
        },
    )
}

fn fallback(seen: &[(i32, KnownCard)], zone: CardZone, size: usize) -> Summary {
    let mut summary = Summary {
        unknown_max: size,
        ..Default::default()
    };
    if size == 0 {
        return summary;
    }
    let mut eligible = 0;
    for (_, known) in seen {
        let metadata = known.card.metadata();
        if metadata.special_family {
            continue;
        }
        if known.zone == CardZone::Unknown || known.zone == zone {
            eligible += 1;
            if !summary.possible.contains(&known.card) {
                summary.possible.push(known.card.clone());
            }
        }
    }
    summary.unknown_min = size.saturating_sub(eligible);
    summary
}
#[cfg(test)]
mod tests;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandPossibilities {
    pub hand_size: usize,
    /// Union of named cards across all compatible hands, including guaranteed.
    pub possible: Vec<Card>,
    /// Intersection across all compatible hands.
    pub guaranteed: Vec<Card>,
    pub unknown_min: usize,
    pub unknown_max: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Counts {
    pub hand: usize,
    pub deck: usize,
    pub covered: usize,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Movement {
    Draw,
    Cover,
    Return(i32, CardZone),
    LeaveHand,
    Reshuffle,
    Gap,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
struct World {
    hand: u8,
    deck: u8,
    covered: u8,
}

impl World {
    fn matches(self, counts: Counts) -> bool {
        self.hand.count_ones() as usize == counts.hand
            && self.deck.count_ones() as usize == counts.deck
            && self.covered.count_ones() as usize == counts.covered
    }
}

#[derive(Default)]
pub(crate) struct Inference {
    ids: Vec<i32>,
    worlds: HashSet<World>,
}

impl Inference {
    fn advance(&mut self, movement: Movement, available: u8) {
        use Movement::*;
        if matches!(movement, Gap) {
            self.worlds.clear();
            return;
        }
        let mut next = HashSet::new();
        for &w in &self.worlds {
            match movement {
                Draw | Cover | LeaveHand => {
                    let source = if matches!(movement, Draw) {
                        w.deck
                    } else {
                        w.hand
                    };
                    for i in 0..NORMAL_COUNT {
                        let bit = 1 << i;
                        if source & bit == 0 {
                            continue;
                        }
                        let mut v = w;
                        if matches!(movement, Draw) {
                            v.deck &= !bit;
                            v.hand |= bit;
                        } else {
                            v.hand &= !bit;
                            if matches!(movement, Cover) {
                                v.covered |= bit;
                            }
                        }
                        next.insert(v);
                    }
                }
                Return(id, zone) => {
                    let Some(index) = self.ids.iter().position(|&n| n == id) else {
                        continue;
                    };
                    let bit = 1 << index;
                    let mut v = w;
                    v.hand &= !bit;
                    v.deck &= !bit;
                    v.covered &= !bit;
                    match zone {
                        CardZone::Hand => v.hand |= bit,
                        CardZone::Deck => v.deck |= bit,
                        CardZone::Covered => v.covered |= bit,
                        _ => {}
                    }
                    next.insert(v);
                }
                Reshuffle => {
                    next.insert(World {
                        hand: w.hand,
                        deck: available & !w.hand,
                        covered: 0,
                    });
                }
                Gap => unreachable!(),
            }
        }
        self.worlds = next;
    }

    pub fn observe(
        &mut self,
        seen: &[(i32, KnownCard)],
        counts: Counts,
        events: &[Movement],
    ) -> (HandPossibilities, DeckPossibilities) {
        let mut named = vec![];
        let mut ids = vec![];
        let mut excluded = 0u8;
        let mut extra = false;
        for (id, known) in seen {
            let metadata = known.card.metadata();
            if metadata.special_family {
                continue;
            }
            if metadata.kind != CardKind::Normal {
                extra = true;
            }
            if !matches!(
                known.zone,
                CardZone::Unknown | CardZone::Hand | CardZone::Deck | CardZone::Covered
            ) && ids.len() < NORMAL_COUNT
            {
                excluded |= 1 << ids.len();
            }
            named.push(&known.card);
            ids.push(*id);
        }
        let size = counts.hand;
        let total = size + counts.deck + counts.covered + excluded.count_ones() as usize;
        let fallback_results = || {
            results(
                counts,
                fallback(seen, CardZone::Hand, counts.hand),
                fallback(seen, CardZone::Deck, counts.deck),
            )
        };
        if extra || total != NORMAL_COUNT || ids.len() > NORMAL_COUNT {
            self.worlds.clear();
            return fallback_results();
        }
        // Anonymous slots are interchangeable. On first reveal all possible
        // assignments of that identity to an anonymous bit are represented.
        if !ids.starts_with(&self.ids) {
            self.worlds.clear()
        }
        self.ids = ids;
        let available = ALL_SLOTS ^ excluded;
        for &event in events {
            self.advance(event, available)
        }
        let consistent = |w: &World| {
            seen.iter().all(|(id, known)| {
                let Some(i) = self.ids.iter().position(|n| n == id) else {
                    return true;
                };
                match known.zone {
                    CardZone::Hand => w.hand & (1 << i) != 0,
                    CardZone::Deck => w.deck & (1 << i) != 0,
                    CardZone::Covered => w.covered & (1 << i) != 0,
                    _ => true,
                }
            })
        };
        self.worlds.retain(|w| {
            w.matches(counts) && (w.hand | w.deck | w.covered) == available && consistent(w)
        });
        if self.worlds.is_empty() {
            // Mid-game attach or a missed transition: rebuild from counts.
            for hand in 0u8..=ALL_SLOTS {
                if hand & excluded != 0 || hand.count_ones() as usize != size {
                    continue;
                }
                let rest = available ^ hand;
                let mut deck = rest;
                loop {
                    if deck.count_ones() as usize == counts.deck {
                        let world = World {
                            hand,
                            deck,
                            covered: rest ^ deck,
                        };
                        if consistent(&world) {
                            self.worlds.insert(world);
                        }
                    }
                    if deck == 0 {
                        break;
                    }
                    deck = (deck - 1) & rest;
                }
            }
        }
        if self.worlds.is_empty() {
            return fallback_results();
        }
        results(
            counts,
            self.summarize(&named, counts.hand, |w| w.hand),
            self.summarize(&named, counts.deck, |w| w.deck),
        )
    }

    fn summarize(&self, named: &[&Card], size: usize, mask_for: fn(&World) -> u8) -> Summary {
        let mut result = Summary {
            unknown_min: size,
            ..Default::default()
        };
        let anonymous = ALL_SLOTS << named.len();
        for w in &self.worlds {
            let n = (mask_for(w) & anonymous).count_ones() as usize;
            result.unknown_min = result.unknown_min.min(n);
            result.unknown_max = result.unknown_max.max(n);
        }
        for &card in named {
            if result.possible.contains(card) {
                continue;
            }
            let mut mask = 0;
            for (i, other) in named.iter().enumerate() {
                if *other == card {
                    mask |= 1 << i;
                }
            }
            if self.worlds.iter().any(|w| mask_for(w) & mask != 0) {
                result.possible.push(card.clone())
            }
            if self.worlds.iter().all(|w| mask_for(w) & mask != 0) {
                result.guaranteed.push(card.clone())
            }
        }
        result
    }
}
