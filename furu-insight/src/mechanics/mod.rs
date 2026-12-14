//! Compose match rules here. Consume a movement at most once before ordinary inference.
mod additional;
mod chikage;
mod hagane;
use crate::inference::Movement;
use crate::tracking::observation::GameEvent;
use crate::CardZone;
use additional::AdditionalCards;
use chikage::Poisons;

#[derive(Default)]
pub(crate) struct Mechanics {
    chikage: Poisons,
}

#[cfg(test)]
mod tests;

impl Mechanics {
    pub fn reconcile_selection(observed: &mut crate::tracking::observation::Observations) {
        hagane::reconcile(&mut observed.mine, &observed.printed);
    }

    /// The original owner remains local even when the receiving player uses the card.
    pub fn local_instances(&self) -> impl Iterator<Item = i32> + '_ {
        self.chikage.cards().map(|(id, _)| *id)
    }

    pub fn locate(&mut self, id: i32, zone: CardZone) -> bool {
        self.chikage.locate(id, zone)
    }

    pub fn additional(&self) -> AdditionalCards<'_> {
        AdditionalCards::new(self.chikage.cards())
    }

    pub fn on_event(&mut self, event: GameEvent, moves: &mut Vec<Movement>) {
        use GameEvent::*;
        match event {
            ReplayStart => *self = Self::default(),
            Gap => {
                self.chikage.gap();
                moves.push(Movement::Gap);
            }
            InferenceGap => moves.push(Movement::Gap),
            FromBag(id, card, zone) => self.chikage.send(id, card, zone),
            ToBag(id) | Played(id) => self.chikage.remove(id),
            DeckMove { from, to } => self.chikage.deck_move(from, to),
            Draw => {
                if !self.chikage.draw() {
                    moves.push(Movement::Draw);
                }
            }
            Cover => moves.push(Movement::Cover),
            LeaveHand => moves.push(Movement::LeaveHand),
            Return(id, zone) => {
                if !self.locate(id, zone) {
                    moves.push(Movement::Return(id, zone));
                }
            }
            Reshuffle => {
                self.chikage.shuffle();
                moves.push(Movement::Reshuffle);
            }
            Transferred(id) => {
                if !self.local_instances().any(|sent| sent == id) {
                    moves.push(Movement::Gap);
                }
            }
        }
    }
}
