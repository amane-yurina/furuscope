//! The only owner of match-local state. Apply complete frames in log order.
pub(crate) mod observation;
mod ownership;
#[cfg(test)]
mod tests;
mod visibility;

use crate::catalog::NORMAL_COUNT;
use crate::deck::DeckHistory;
use crate::inference::{Inference, Movement};
use crate::mechanics::Mechanics;
use crate::{CardSnapshot, OpponentCards};
use observation::{Frame, GameEvent, LogCursor, Observations};
use ownership::OwnershipTracker;
use visibility::VisibilityTracker;

#[derive(Default)]
pub(crate) struct MatchTracker {
    cursor: LogCursor,
    ownership: OwnershipTracker,
    visibility: VisibilityTracker,
    mechanics: Mechanics,
    deck: DeckHistory,
    inference: Inference,
}

impl MatchTracker {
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
            self.mechanics.on_event(event, &mut events);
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
        Mechanics::reconcile_selection(&mut observed);
        self.cursor = cursor;
        me.initial_deck = self.deck.update(observed.mine);
        let additional = self.mechanics.additional();
        additional.record(&mut opponent);
        if let Some(counts) = counts {
            let (hand, deck) =
                additional.infer(&mut self.inference, &self.visibility.seen, counts, &events);
            opponent.hand = Some(hand);
            opponent.deck = Some(deck);
        } else {
            self.inference = Inference::default();
        }
        CardSnapshot { me, opponent }
    }

    fn resolve_cards(&mut self, observed: &mut Observations) -> OpponentCards {
        self.ownership.update(
            observed,
            self.deck.has_specials(),
            self.mechanics.local_instances(),
        );
        if self.visibility.correct(&self.ownership, observed) {
            self.inference = Inference::default();
        }
        self.visibility
            .observe(&self.ownership, observed, |id, zone| {
                self.mechanics.locate(id, zone);
            })
    }
}
