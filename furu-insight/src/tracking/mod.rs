//! The only owner of match-local state. Apply complete frames in log order.
pub(crate) mod observation;
mod ownership;
mod poison;
#[cfg(test)]
mod tests;
mod visibility;

use crate::catalog::NORMAL_COUNT;
use crate::deck::DeckHistory;
use crate::inference::{Inference, Movement};
use crate::{CardSnapshot, CardZone, OpponentCards};
use observation::{Frame, GameEvent, LogCursor, Observations};
use ownership::OwnershipTracker;
use poison::Poisons;
use visibility::VisibilityTracker;

#[derive(Default)]
pub(crate) struct MatchTracker {
    cursor: LogCursor,
    ownership: OwnershipTracker,
    visibility: VisibilityTracker,
    poisons: Poisons,
    deck: DeckHistory,
    inference: Inference,
}

impl MatchTracker {
    fn on_event(&mut self, event: GameEvent, moves: &mut Vec<Movement>) {
        use GameEvent::*;
        match event {
            ReplayStart => self.poisons = Poisons::default(),
            Gap => {
                self.poisons.gap();
                moves.push(Movement::Gap);
            }
            InferenceGap => moves.push(Movement::Gap),
            FromBag(id, card, zone) => self.poisons.send(id, card, zone),
            ToBag(id) | Played(id) => self.poisons.remove(id),
            DeckMove { from, to } => {
                if to == Some(CardZone::Deck) {
                    self.poisons.shuffle();
                    if from == Some(CardZone::Hand) {
                        self.poisons.lose(CardZone::Hand);
                    }
                }
                if from == Some(CardZone::Deck) && to != Some(CardZone::Hand) {
                    self.poisons.lose(CardZone::Deck);
                }
            }
            Draw => {
                if !self.poisons.draw() {
                    moves.push(Movement::Draw);
                }
            }
            Cover => moves.push(Movement::Cover),
            LeaveHand => moves.push(Movement::LeaveHand),
            Return(id, zone) => {
                if !self.poisons.locate(id, zone) {
                    moves.push(Movement::Return(id, zone));
                }
            }
            Reshuffle => {
                self.poisons.shuffle();
                moves.push(Movement::Reshuffle);
            }
            Transferred(id) => {
                if !self.poisons.ids().any(|sent| sent == id) {
                    moves.push(Movement::Gap);
                }
            }
        }
    }
    pub(crate) fn cursor(&self) -> LogCursor {
        self.cursor
    }

    fn begin(&mut self, game: usize) {
        if self.cursor.game != game {
            *self = Self::default();
            self.cursor.game = game;
        }
    }

    pub(crate) fn observe(&mut self, frame: Frame) -> CardSnapshot {
        let Frame {
            cursor,
            mut observed,
            mut me,
            counts,
        } = frame;
        self.begin(cursor.game);
        let mut events = Vec::new();
        for event in observed.events.drain(..) {
            if let GameEvent::Transferred(id) = event {
                observed.transferred.insert(id);
            }
            self.on_event(event, &mut events);
        }
        observed.mine.before_deal &= counts
            .is_some_and(|z| z.deck == NORMAL_COUNT && z.hand == 0 && z.covered == 0)
            && me.hand.is_empty()
            && me.discard.is_empty()
            && me.covered.is_empty()
            && me.enhancements.is_empty()
            && observed.public.is_empty()
            && cursor.processed == 0;
        if cursor.log == 0
            || cursor.log != self.cursor.log
            || cursor.processed < self.cursor.processed
        {
            events.push(Movement::Gap);
        }
        let mut opponent = self.resolve_cards(&mut observed);
        self.cursor = cursor;
        me.initial_deck = self.deck.update(observed.mine);
        if let Some(counts) = counts {
            let (hand, deck) =
                self.poisons
                    .infer(&mut self.inference, &self.visibility.seen, counts, &events);
            opponent.hand = Some(hand);
            opponent.deck = Some(deck);
        } else {
            self.inference = Inference::default();
        }
        CardSnapshot { me, opponent }
    }

    fn resolve_cards(&mut self, observed: &mut Observations) -> OpponentCards {
        self.ownership
            .update(observed, self.deck.has_specials(), self.poisons.ids());
        if self.visibility.correct(&self.ownership, observed) {
            self.inference = Inference::default();
        }
        let mut result = self
            .visibility
            .observe(&self.ownership, observed, |id, zone| {
                self.poisons.locate(id, zone);
            });
        self.poisons.record(&mut result);
        result
    }
}
