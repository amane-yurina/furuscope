//! Inference over public observations only. Each bit is a local hypothesis
//! slot, never a game ID for an unrevealed card.
use crate::{Card, CardZone, KnownCard};
use std::collections::HashSet;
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
                    for i in 0..7 {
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
    ) -> HandPossibilities {
        let mut named = vec![];
        let mut ids = vec![];
        let mut excluded = 0u8;
        let mut extra = false;
        for (id, known) in seen {
            let key = &known.card.key;
            if key.contains("_s_") && !key.contains("_n_") {
                continue;
            }
            if !key.contains("_n_") || key.contains("_ex") {
                extra = true;
            }
            if !matches!(
                known.zone,
                CardZone::Unknown | CardZone::Hand | CardZone::Deck | CardZone::Covered
            ) && ids.len() < 7
            {
                excluded |= 1 << ids.len();
            }
            named.push(&known.card);
            ids.push(*id);
        }
        let size = counts.hand;
        let total = size + counts.deck + counts.covered + excluded.count_ones() as usize;
        if extra || total != 7 || ids.len() > 7 {
            self.worlds.clear();
            let mut possible = vec![];
            if size > 0 {
                for (_, known) in seen {
                    if matches!(known.zone, CardZone::Unknown | CardZone::Hand)
                        && (!known.card.key.contains("_s_") || known.card.key.contains("_n_"))
                        && !possible.contains(&known.card)
                    {
                        possible.push(known.card.clone());
                    }
                }
            }
            return HandPossibilities {
                hand_size: size,
                possible,
                guaranteed: vec![],
                unknown_min: size
                    .saturating_sub(named.len().saturating_sub(excluded.count_ones() as usize)),
                unknown_max: size,
            };
        }
        // Anonymous slots are interchangeable. On first reveal all possible
        // assignments of that identity to an anonymous bit are represented.
        if !ids.starts_with(&self.ids) {
            self.worlds.clear()
        }
        self.ids = ids;
        let available = 0x7f ^ excluded;
        for &event in events {
            self.advance(event, available)
        }
        self.worlds
            .retain(|w| w.matches(counts) && (w.hand | w.deck | w.covered) == available);
        if self.worlds.is_empty() {
            // Mid-game attach or a missed transition: rebuild from counts.
            for hand in 0u8..128 {
                if hand & excluded != 0 || hand.count_ones() as usize != size {
                    continue;
                }
                let rest = available ^ hand;
                let mut deck = rest;
                loop {
                    if deck.count_ones() as usize == counts.deck {
                        self.worlds.insert(World {
                            hand,
                            deck,
                            covered: rest ^ deck,
                        });
                    }
                    if deck == 0 {
                        break;
                    }
                    deck = (deck - 1) & rest;
                }
            }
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
        if self.worlds.iter().any(consistent) {
            self.worlds.retain(consistent);
        }
        let mut result = HandPossibilities {
            hand_size: size,
            possible: vec![],
            guaranteed: vec![],
            unknown_min: size,
            unknown_max: 0,
        };
        let anonymous = 0x7f << named.len();
        for w in &self.worlds {
            let n = (w.hand & anonymous).count_ones() as usize;
            result.unknown_min = result.unknown_min.min(n);
            result.unknown_max = result.unknown_max.max(n);
        }
        for &card in &named {
            if result.possible.contains(card) {
                continue;
            }
            let mut mask = 0;
            for (i, other) in named.iter().enumerate() {
                if *other == card {
                    mask |= 1 << i;
                }
            }
            if self.worlds.iter().any(|w| w.hand & mask != 0) {
                result.possible.push(card.clone())
            }
            if self.worlds.iter().all(|w| w.hand & mask != 0) {
                result.guaranteed.push(card.clone())
            }
        }
        result
    }
}
