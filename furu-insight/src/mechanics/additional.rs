//! Combine additional instances before reducing public counts. Several rules
//! may report one instance, and two instances may have the same printed card.
use crate::inference::{Counts, Inference, Movement};
use crate::{CardZone, DeckPossibilities, HandPossibilities, KnownCard, OpponentCards};

pub(crate) struct AdditionalCards<'a> {
    cards: Vec<&'a (i32, KnownCard)>,
}

impl<'a> AdditionalCards<'a> {
    pub(super) fn new(instances: impl Iterator<Item = &'a (i32, KnownCard)>) -> Self {
        let mut cards: Vec<&(i32, KnownCard)> = Vec::new();
        for entry in instances {
            if !cards.iter().any(|existing| existing.0 == entry.0) {
                cards.push(entry);
            }
        }
        Self { cards }
    }

    pub(crate) fn record(&self, opponent: &mut OpponentCards) {
        opponent
            .revealed
            .extend(self.cards.iter().map(|(_, c)| c.clone()));
    }

    fn reduced_counts(&self, counts: Counts) -> Option<Counts> {
        let count = |zone| self.cards.iter().filter(|(_, c)| c.zone == zone).count();
        Some(Counts {
            hand: counts.hand.checked_sub(count(CardZone::Hand))?,
            deck: counts.deck.checked_sub(count(CardZone::Deck))?,
            ..counts
        })
    }

    pub(crate) fn infer(
        &self,
        inference: &mut Inference,
        seen: &[(i32, KnownCard)],
        counts: Counts,
        events: &[Movement],
    ) -> (HandPossibilities, DeckPossibilities) {
        if self.cards.is_empty() {
            return inference.observe(seen, counts, events);
        }
        let mut normal = std::borrow::Cow::Borrowed(seen);
        let Some(reduced) = self.reduced_counts(counts) else {
            // Log and board can update on different frames. Drop guarantees
            // for this observation only, retaining public identities.
            normal
                .to_mut()
                .extend(self.cards.iter().copied().cloned().map(|(id, mut card)| {
                    if matches!(card.zone, CardZone::Hand | CardZone::Deck) {
                        card.zone = CardZone::Unknown;
                    }
                    (id, card)
                }));
            return inference.observe(&normal, counts, events);
        };
        for &entry in &self.cards {
            if entry.1.zone == CardZone::Unknown {
                normal.to_mut().push(entry.clone());
            }
        }
        let (mut hand, mut deck) = inference.observe(&normal, reduced, events);
        self.merge_predictions(counts, &mut hand, &mut deck);
        (hand, deck)
    }

    fn merge_predictions(
        &self,
        counts: Counts,
        hand: &mut HandPossibilities,
        deck: &mut DeckPossibilities,
    ) {
        hand.hand_size = counts.hand;
        deck.deck_size = counts.deck;
        for (_, c) in &self.cards {
            let (possible, guaranteed) = match c.zone {
                CardZone::Hand => (&mut hand.possible, &mut hand.guaranteed),
                CardZone::Deck => (&mut deck.possible, &mut deck.guaranteed),
                _ => continue,
            };
            if !possible.contains(&c.card) {
                possible.push(c.card.clone());
            }
            if !guaranteed.contains(&c.card) {
                guaranteed.push(c.card.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Card;

    #[test]
    fn reduce_once_per_instance_even_when_two_rules_report_it() {
        let card = KnownCard {
            card: Card::new(236),
            zone: CardZone::Hand,
            used: None,
        };
        let first = (1, card.clone());
        let second = (2, card);
        let extra = AdditionalCards::new([&first, &first, &second].into_iter());
        let counts = Counts {
            hand: 4,
            deck: 5,
            covered: 0,
        };
        let (hand, deck) = extra.infer(&mut Inference::default(), &[], counts, &[]);
        assert_eq!(hand.hand_size, 4);
        assert_eq!((hand.unknown_min, hand.unknown_max), (2, 2));
        assert_eq!(hand.guaranteed, [Card::new(236)]);
        assert_eq!(deck.unknown_min, 5);
        let mut opponent = OpponentCards::default();
        extra.record(&mut opponent);
        assert_eq!(opponent.revealed.len(), 2);
    }

    #[test]
    fn contradictory_counts_do_not_underflow_or_persist_as_guarantees() {
        let cards = [(
            10,
            KnownCard {
                card: Card::new(236),
                zone: CardZone::Hand,
                used: None,
            },
        )];
        let extra = AdditionalCards::new(cards.iter());
        let mut inference = Inference::default();
        let counts = Counts {
            hand: 0,
            deck: 7,
            covered: 0,
        };
        let (hand, deck) = extra.infer(&mut inference, &[], counts, &[]);
        assert!(hand.guaranteed.is_empty() && deck.guaranteed.is_empty());
        assert_eq!(deck.possible, [Card::new(236)]);
        let (hand, deck) = extra.infer(&mut inference, &[], Counts { hand: 1, ..counts }, &[]);
        assert_eq!(hand.guaranteed, [Card::new(236)]);
        assert!(deck.possible.is_empty());
    }
}
