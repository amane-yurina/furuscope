//! Public view of local cards and observed opponent cards.
use crate::catalog::{CardKind, NORMAL_COUNT, SPECIAL_COUNT};
use crate::{DeckPossibilities, HandPossibilities, InitialDeck};
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Card {
    pub id: u32,
    pub key: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CardZone {
    Hand,
    Deck,
    Discard,
    Covered,
    Special,
    Enhancement,
    Playing,
    Outside,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownCard {
    pub card: Card,
    pub zone: CardZone,
    pub used: Option<bool>,
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct MyCards {
    /// Stable original selection, available after observing all seven and three cards.
    pub initial_deck: Option<InitialDeck>,
    pub hand: Vec<Card>,
    pub deck: Vec<Card>,
    pub unknown_deck_count: usize,
    pub specials: Vec<KnownCard>,
    pub discard: Vec<Card>,
    pub covered: Vec<Card>,
    pub enhancements: Vec<Card>,
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct OpponentCards {
    pub revealed: Vec<KnownCard>,
    pub hand: Option<HandPossibilities>,
    pub deck: Option<DeckPossibilities>,
}

/// Each None is a display placeholder, with no card identity or location.
/// Some with CardZone::Unknown means the name is public but its location is not.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct OpponentSlots<'a> {
    pub normal: [Option<&'a KnownCard>; NORMAL_COUNT],
    pub special: [Option<&'a KnownCard>; SPECIAL_COUNT],
    pub other: Vec<&'a KnownCard>,
}

impl OpponentCards {
    /// None when the public hand count is unavailable.
    pub fn hand_possibilities(&self) -> Option<&HandPossibilities> {
        self.hand.as_ref()
    }

    /// Public draw-pile inference at the same observation as the hand.
    pub fn deck_possibilities(&self) -> Option<&DeckPossibilities> {
        self.deck.as_ref()
    }

    /// Group by first observation. Array indices never represent draw order.
    pub fn slots(&self) -> OpponentSlots<'_> {
        let mut slots = OpponentSlots::default();
        let mut normal = slots.normal.iter_mut();
        let mut special = slots.special.iter_mut();
        for known in &self.revealed {
            let slot = match known.card.metadata().kind {
                CardKind::Normal => normal.next(),
                CardKind::Special => special.next(),
                _ => None,
            };
            if let Some(slot) = slot {
                *slot = Some(known);
            } else {
                slots.other.push(known);
            }
        }
        slots
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardSnapshot {
    pub me: MyCards,
    pub opponent: OpponentCards,
}
