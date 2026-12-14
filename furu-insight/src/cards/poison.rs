//! Poisons sent from our bag are additional cards, separate from the seven
//! original normal cards. Never inspect the contents of the receiving zone.
use super::*;
use crate::inference::Inference;

#[derive(Clone, Default)]
pub(super) struct Poisons {
    cards: Vec<(i32, KnownCard)>,
    top: Vec<i32>,
}

impl Poisons {
    pub(super) fn ids(&self) -> impl Iterator<Item = i32> + '_ {
        self.cards.iter().map(|(id, _)| *id)
    }

    pub(super) fn send(&mut self, id: i32, card: Card, zone: CardZone) {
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

    pub(super) fn remove(&mut self, id: i32) {
        self.locate(id, CardZone::Outside);
    }

    pub(super) fn locate(&mut self, id: i32, zone: CardZone) -> bool {
        if let Some((_, card)) = self.cards.iter_mut().find(|(n, _)| *n == id) {
            self.top.retain(|&n| n != id);
            card.zone = zone;
            return true;
        }
        false
    }

    pub(super) fn gap(&mut self) {
        self.lose(CardZone::Hand);
        self.lose(CardZone::Deck);
    }

    pub(super) fn shuffle(&mut self) {
        self.top.clear();
    }

    pub(super) fn lose(&mut self, zone: CardZone) {
        if zone == CardZone::Deck {
            self.shuffle();
        }
        for (_, card) in &mut self.cards {
            if card.zone == zone {
                card.zone = CardZone::Unknown;
            }
        }
    }

    pub(super) fn draw(&mut self) -> bool {
        if let Some(id) = self.top.pop() {
            if let Some((_, card)) = self.cards.iter_mut().find(|(n, _)| *n == id) {
                card.zone = CardZone::Hand;
                return true;
            }
        }
        self.lose(CardZone::Deck);
        false
    }

    pub(super) fn record(&self, opponent: &mut OpponentCards) {
        opponent
            .revealed
            .extend(self.cards.iter().map(|(_, c)| c.clone()));
    }

    pub(super) fn infer(
        &self,
        inference: &mut Inference,
        seen: &[(i32, KnownCard)],
        counts: Counts,
        events: &[Movement],
    ) -> (HandPossibilities, DeckPossibilities) {
        if self.cards.is_empty() {
            return inference.observe(seen, counts, events);
        }
        let mut normal = seen.to_vec();
        let mut reduced = counts;
        for zone in [CardZone::Hand, CardZone::Deck] {
            let size = if zone == CardZone::Hand {
                &mut reduced.hand
            } else {
                &mut reduced.deck
            };
            let n = self.cards.iter().filter(|(_, c)| c.zone == zone).count();
            if n > *size {
                // Log and board can update on different frames.
                normal.extend(self.cards.iter().cloned().map(|(id, mut c)| {
                    if matches!(c.zone, CardZone::Hand | CardZone::Deck) {
                        c.zone = CardZone::Unknown;
                    }
                    (id, c)
                }));
                return inference.observe(&normal, counts, events);
            }
            *size -= n;
        }
        normal.extend(
            self.cards
                .iter()
                .filter(|(_, c)| c.zone == CardZone::Unknown)
                .cloned(),
        );
        let (mut hand, mut deck) = inference.observe(&normal, reduced, events);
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
        (hand, deck)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use CardZone::*;

    fn counts(hand: usize, deck: usize, covered: usize) -> Counts {
        Counts {
            hand,
            deck,
            covered,
        }
    }

    #[test]
    fn four_poisons_are_extra_and_cannot_be_covered() {
        let mut p = Poisons::default();
        let mut inference = Inference::default();
        let seen = [(
            90,
            KnownCard {
                card: Card::new(70),
                zone: Deck,
                used: None,
            },
        )];
        for (i, id) in [781, 236, 237, 238].into_iter().enumerate() {
            p.send(i as i32 + 1, Card::new(id), Hand);
        }
        let (hand, deck) = p.infer(&mut inference, &seen, counts(6, 5, 0), &[]);
        assert_eq!(hand.guaranteed.len(), 4);
        assert_eq!(hand.unknown_max, 2);
        assert_eq!(deck.guaranteed, vec![Card::new(70)]);
        let (hand, _) = p.infer(&mut inference, &seen, counts(5, 5, 1), &[Movement::Cover]);
        assert_eq!(hand.hand_size, 5);
        assert_eq!(hand.guaranteed.len(), 4);
        assert_eq!(hand.unknown_max, 1);
    }

    #[test]
    fn draw_return_resend_and_shuffle() {
        let mut p = Poisons::default();
        let mut inference = Inference::default();
        p.send(1, Card::new(236), Deck);
        p.send(2, Card::new(237), Deck);
        let (_, deck) = p.infer(&mut inference, &[], counts(2, 7, 0), &[]);
        assert_eq!(deck.guaranteed.len(), 2);
        assert!(p.draw());
        let (hand, deck) = p.infer(&mut inference, &[], counts(3, 6, 0), &[]);
        assert_eq!(hand.guaranteed, vec![Card::new(237)]);
        assert_eq!(deck.guaranteed, vec![Card::new(236)]);
        p.remove(2);
        let (hand, _) = p.infer(&mut inference, &[], counts(2, 6, 0), &[]);
        assert!(hand.possible.is_empty());
        p.send(2, Card::new(237), Hand);
        assert_eq!(p.cards.len(), 2);
        p.shuffle();
        assert!(!p.draw());
        let (hand, deck) = p.infer(&mut inference, &[], counts(4, 5, 0), &[Movement::Draw]);
        assert_eq!(hand.guaranteed, vec![Card::new(237)]);
        assert!(deck.guaranteed.is_empty());
        assert!(hand.possible.contains(&Card::new(236)));
        assert!(deck.possible.contains(&Card::new(236)));
    }

    #[test]
    fn public_zone_and_missing_events_override_old_guarantees() {
        let mut p = Poisons::default();
        p.send(1, Card::new(238), Hand);
        p.send(2, Card::new(237), Deck);
        assert!(p.locate(1, Discard));
        p.gap();
        assert!(!p.draw());
        let (hand, deck) = p.infer(&mut Inference::default(), &[], counts(2, 6, 0), &[]);
        assert!(hand.guaranteed.is_empty() && deck.guaranteed.is_empty());
        assert_eq!(hand.possible, vec![Card::new(237)]);
        assert_eq!(deck.possible, hand.possible);
        assert!(p.locate(1, Deck));
        assert!(!p.locate(9, Deck));
    }

    #[test]
    fn mirror_match_keeps_instances_distinct_and_resets() {
        let mut history = History::default();
        let mut obs = Observations::default();
        history.begin(1);
        history.poisons.send(1, Card::new(236), Hand);
        history.poisons.send(3, Card::new(70), Hand);
        for id in [1, 2] {
            obs.shown(id, CardOwner::Opponent, Card::new(236), true);
        }
        let result = history.resolve(1, &mut obs);
        assert_eq!(history.seen.len(), 1);
        assert_eq!(history.seen[0].0, 2);
        assert_eq!(result.slots().other.len(), 2);
        assert!(result.slots().normal.iter().all(Option::is_none));
        assert!(history
            .resolve(2, &mut Observations::default())
            .revealed
            .is_empty());
    }
}
