//! Match-local deck tracking. Only the reader retains game instance IDs.
use crate::catalog::{CardKind, NORMAL_COUNT, SPECIAL_COUNT};
use crate::{Card, CardZone};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CardVisibility {
    Hidden,
    Revealed,
    /// The reader did not observe the full history.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DeckStatus {
    InDeck,
    Possible,
    NotInDeck,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SpecialStatus {
    Unused,
    Used,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NormalCard {
    pub card: Card,
    pub zone: CardZone,
    pub deck_status: DeckStatus,
    pub visibility: CardVisibility,
}

impl NormalCard {
    pub fn can_be_in_deck(&self) -> bool {
        self.deck_status != DeckStatus::NotInDeck
    }
    pub fn is_revealed(&self) -> bool {
        self.visibility == CardVisibility::Revealed
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SpecialCard {
    pub card: Card,
    pub status: SpecialStatus,
    pub visibility: CardVisibility,
}
impl SpecialCard {
    pub fn is_used(&self) -> bool {
        self.status == SpecialStatus::Used
    }
    pub fn is_revealed(&self) -> bool {
        self.visibility == CardVisibility::Revealed
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct InitialDeck {
    pub normal: Vec<NormalCard>,
    pub special: Vec<SpecialCard>,
}

#[derive(Default)]
pub(crate) struct Observation {
    pub selected: Vec<(i32, Card)>,
    pub specials: Vec<(i32, Card, SpecialStatus)>,
    pub zones: HashMap<i32, CardZone>,
    pub public: HashSet<i32>,
    pub before_deal: bool,
}

#[derive(Default)]
pub(crate) struct DeckHistory {
    normal: Vec<(i32, Card)>,
    special: Vec<(i32, Card)>,
    public: HashSet<i32>,
    from_start: Option<bool>,
}

impl DeckHistory {
    pub fn has_specials(&self) -> bool {
        !self.special.is_empty()
    }

    fn visibility(&self, id: i32) -> CardVisibility {
        if self.public.contains(&id) {
            CardVisibility::Revealed
        } else if self.from_start == Some(true) {
            CardVisibility::Hidden
        } else {
            CardVisibility::Unknown
        }
    }

    pub fn update(&mut self, mut obs: Observation) -> Option<InitialDeck> {
        self.from_start.get_or_insert(obs.before_deal);
        self.public.extend(obs.public);
        for (&id, &zone) in &obs.zones {
            if matches!(
                zone,
                CardZone::Discard | CardZone::Enhancement | CardZone::Playing
            ) {
                self.public.insert(id);
            }
        }
        for (id, _, status) in &obs.specials {
            if *status == SpecialStatus::Used {
                self.public.insert(*id);
            }
        }
        if self.normal.is_empty() {
            // The selection list can also contain generated cards such as Tempered Attack.
            obs.selected.retain(|(_, card)| {
                matches!(card.metadata().kind, CardKind::Normal | CardKind::Unknown)
            });
            if obs.selected.len() == NORMAL_COUNT {
                self.normal = obs.selected;
                self.normal.sort_by(|a, b| a.1.key.cmp(&b.1.key));
            }
        }
        if self.special.is_empty() && obs.specials.len() == SPECIAL_COUNT {
            self.special = obs
                .specials
                .iter()
                .map(|(id, card, _)| (*id, card.clone()))
                .collect();
            self.special.sort_by(|a, b| a.1.key.cmp(&b.1.key));
        }
        if self.normal.is_empty() || self.special.is_empty() {
            return None;
        }
        let normal = self
            .normal
            .iter()
            .map(|(id, card)| {
                let zone = obs.zones.get(id).copied().unwrap_or(CardZone::Unknown);
                let deck_status = match zone {
                    CardZone::Deck => DeckStatus::InDeck,
                    CardZone::Unknown => DeckStatus::Possible,
                    _ => DeckStatus::NotInDeck,
                };
                NormalCard {
                    card: card.clone(),
                    zone,
                    deck_status,
                    visibility: self.visibility(*id),
                }
            })
            .collect();
        let special = self
            .special
            .iter()
            .map(|(id, card)| {
                let status = obs
                    .specials
                    .iter()
                    .find(|(instance, _, _)| instance == id)
                    .map(|(_, _, status)| *status)
                    .unwrap_or(SpecialStatus::Unknown);
                SpecialCard {
                    card: card.clone(),
                    status,
                    visibility: self.visibility(*id),
                }
            })
            .collect();
        Some(InitialDeck { normal, special })
    }
}
