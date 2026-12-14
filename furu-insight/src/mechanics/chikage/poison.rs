//! Poisons sent from our bag are additional cards, separate from the seven
//! original normal cards. Never inspect the contents of the receiving zone.
use crate::catalog::CardKind;

use crate::{Card, CardZone, KnownCard};
#[derive(Default)]
pub struct Poisons {
    cards: Vec<(i32, KnownCard)>,
    top: Vec<i32>,
}

impl Poisons {
    pub fn cards(&self) -> impl Iterator<Item = &(i32, KnownCard)> {
        self.cards.iter()
    }

    pub fn deck_move(&mut self, from: Option<CardZone>, to: Option<CardZone>) {
        if to == Some(CardZone::Deck) {
            self.shuffle();
            if from == Some(CardZone::Hand) {
                self.lose(CardZone::Hand);
            }
        }
        if from == Some(CardZone::Deck) && to != Some(CardZone::Hand) {
            self.lose(CardZone::Deck);
        }
    }

    pub fn send(&mut self, id: i32, card: Card, zone: CardZone) {
        if id <= 0 || card.metadata().kind != CardKind::Poison {
            return;
        }
        self.top.retain(|&n| n != id);
        self.cards.retain(|(n, _)| *n != id);
        if zone == CardZone::Deck {
            self.top.push(id);
        }
        self.cards.push((
            id,
            KnownCard {
                card,
                zone,
                used: None,
            },
        ));
    }

    pub fn remove(&mut self, id: i32) {
        self.locate(id, CardZone::Outside);
    }

    pub fn locate(&mut self, id: i32, zone: CardZone) -> bool {
        if let Some((_, card)) = self.cards.iter_mut().find(|(n, _)| *n == id) {
            self.top.retain(|&n| n != id);
            card.zone = zone;
            return true;
        }
        false
    }

    pub fn gap(&mut self) {
        self.lose(CardZone::Hand);
        self.lose(CardZone::Deck);
    }

    pub fn shuffle(&mut self) {
        self.top.clear();
    }

    fn lose(&mut self, zone: CardZone) {
        if zone == CardZone::Deck {
            self.shuffle();
        }
        for (_, card) in &mut self.cards {
            if card.zone == zone {
                card.zone = CardZone::Unknown;
            }
        }
    }

    pub fn draw(&mut self) -> bool {
        if let Some(id) = self.top.pop() {
            if let Some((_, card)) = self.cards.iter_mut().find(|(n, _)| *n == id) {
                card.zone = CardZone::Hand;
                return true;
            }
        }
        self.lose(CardZone::Deck);
        false
    }
}
