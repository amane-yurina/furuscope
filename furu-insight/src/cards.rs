mod poison;
use crate::catalog::{CardKind, NORMAL_COUNT, SPECIAL_COUNT};
use crate::deck::{DeckHistory, InitialDeck};
use crate::inference::{Counts, DeckPossibilities, HandPossibilities, Inference, Movement};
use crate::tracking::observation::{CardOwner, Frame, GameEvent, LogCursor, Observations};
use poison::Poisons;
use std::collections::HashMap;
#[cfg(test)]
use {crate::SpecialStatus, std::collections::HashSet};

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

#[derive(Default)]
pub(crate) struct History {
    poisons: Poisons,
    deck: DeckHistory,
    owners: HashMap<i32, CardOwner>,
    pending: Vec<(i32, KnownCard)>,
    inference: Inference,

    cursor: LogCursor,
    seen: Vec<(i32, KnownCard)>,
}
impl History {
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
        let mut opponent = self.resolve(cursor.game, &mut observed);
        self.cursor = cursor;
        me.initial_deck = self.deck.update(observed.mine);
        if let Some(counts) = counts {
            let (hand, deck) = self
                .poisons
                .infer(&mut self.inference, &self.seen, counts, &events);
            opponent.hand = Some(hand);
            opponent.deck = Some(deck);
        } else {
            self.inference = Inference::default();
        }
        CardSnapshot { me, opponent }
    }
    fn resolve(&mut self, game: usize, observed: &mut Observations) -> OpponentCards {
        self.begin(game);
        // The original local selection overrides even an earlier incorrect sample.
        if !self.deck.has_specials() && observed.mine.specials.len() == SPECIAL_COUNT {
            for (id, _, _) in &observed.mine.specials {
                if !observed.transferred.contains(id)
                    && observed.owners.get(id) == Some(&CardOwner::Local)
                {
                    observed.selected.insert(*id);
                }
            }
        }
        // An outgoing poison is still from our bag even when the receiver plays it.
        for id in self.poisons.ids() {
            self.owners.insert(id, CardOwner::Local);
        }
        for &id in &observed.selected {
            self.owners.insert(id, CardOwner::Local);
        }
        for &id in &observed.transferred {
            self.owners.entry(id).or_insert(CardOwner::Unknown);
        }
        for (&id, &owner) in &observed.owners {
            if owner != CardOwner::Unknown {
                self.owners.entry(id).or_insert(owner);
            }
        }
        let old_len = self.seen.len();
        self.seen.retain(|(id, _)| {
            if self.owners.get(id) == Some(&CardOwner::Local) {
                observed.mine.public.insert(*id);
                return false;
            }
            true
        });
        if old_len != self.seen.len() {
            self.inference = Inference::default();
        }
        let mut visible = Vec::new();
        for (id, mut card) in std::mem::take(&mut self.pending)
            .into_iter()
            .chain(observed.public.drain(..))
        {
            match self.owners.get(&id).copied().unwrap_or(CardOwner::Unknown) {
                CardOwner::Local => {
                    observed.mine.public.insert(id);
                    if card.zone != CardZone::Unknown {
                        self.poisons.locate(id, card.zone);
                        observed.mine.zones.insert(id, card.zone);
                    }
                }
                CardOwner::Opponent => visible.push((id, card)),
                CardOwner::Unknown => {
                    // Remember the disclosure, never a stale position.
                    card.zone = CardZone::Unknown;
                    if !self.pending.iter().any(|(n, _)| *n == id) {
                        self.pending.push((id, card));
                    }
                }
            }
        }
        let mut result = self.record(visible);

        self.poisons.record(&mut result);
        result
    }

    fn record(&mut self, visible: Vec<(i32, KnownCard)>) -> OpponentCards {
        for (_, known) in &mut self.seen {
            known.zone = CardZone::Unknown;
            known.used = None;
        }
        for (id, card) in visible {
            if let Some((_, previous)) = self.seen.iter_mut().find(|(n, _)| *n == id) {
                *previous = card;
            } else {
                self.seen.push((id, card));
            }
        }
        OpponentCards {
            revealed: self.seen.iter().map(|(_, card)| card.clone()).collect(),
            hand: None,
            deck: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    impl History {
        fn update(&mut self, game: usize, public: Vec<(i32, KnownCard)>) -> OpponentCards {
            let owners = public
                .iter()
                .map(|(id, _)| (*id, CardOwner::Opponent))
                .collect();
            self.resolve(
                game,
                &mut Observations {
                    public,
                    owners,
                    ..Default::default()
                },
            )
        }
    }

    #[test]
    fn shown_cards_survive_closing_the_dialog_without_assuming_hand_location() {
        let mut history = History::default();
        let mut obs = Observations::default();
        obs.shown(1, CardOwner::Local, Card::new(70), false);
        obs.shown(2, CardOwner::Opponent, Card::new(70), false);
        obs.shown(3, CardOwner::Opponent, Card::new(71), false);
        obs.shown(2, CardOwner::Opponent, Card::new(70), true);
        obs.shown(4, CardOwner::Local, Card::new(72), true);
        let cards = history.resolve(1, &mut obs).revealed;
        assert_eq!(obs.mine.public, HashSet::from([4]));
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[0].card.id, 70);
        assert_eq!(cards[1].card.id, 71);
        assert!(cards.iter().all(|c| c.zone == CardZone::Unknown));
        assert_eq!(history.update(1, vec![]).revealed, cards);
        assert!(history.update(2, vec![]).revealed.is_empty());
    }

    #[test]
    fn local_selection_wins_even_if_both_players_use_the_same_card() {
        let mut history = History::default();
        let mut observed = Observations::default();
        for (instance, id) in [(1, 70), (2, 47), (3, 70)] {
            observed.public.push((
                instance,
                KnownCard {
                    card: Card::new(id),
                    zone: CardZone::Playing,
                    used: None,
                },
            ));
            observed.owner(instance, CardOwner::Opponent);
        }
        observed.selected.insert(1);
        observed.mine.specials = (2..=4)
            .map(|i| (i * 10, Card::new(47), SpecialStatus::Unused))
            .collect();
        observed.mine.specials[0].0 = 2;
        observed.owners.insert(2, CardOwner::Local);
        let opponent = history.resolve(1, &mut observed);
        assert_eq!(opponent.revealed.len(), 1);
        assert_eq!(history.seen[0].0, 3);
        assert_eq!(observed.mine.public, HashSet::from([1, 2]));
        assert!(opponent.slots().special.iter().all(Option::is_none));
    }

    #[test]
    fn pending_plays_require_owner_evidence_and_reset_per_match() {
        let mut history = History::default();
        let mut observed = Observations::default();
        let play = KnownCard {
            card: Card::new(70),
            zone: CardZone::Playing,
            used: None,
        };
        observed.public.push((4, play.clone()));
        observed.owner(4, CardOwner::Opponent);
        observed.owner(4, CardOwner::Local);
        observed.public.push((5, play));
        assert!(history.resolve(1, &mut observed).revealed.is_empty());
        let mut later = Observations::default();
        later.owner(4, CardOwner::Opponent);
        let result = history.resolve(1, &mut later);
        assert_eq!(result.revealed.len(), 1);
        assert_eq!(result.revealed[0].zone, CardZone::Unknown);
        let mut new_game = Observations::default();
        new_game.owner(5, CardOwner::Opponent);
        assert!(history.resolve(2, &mut new_game).revealed.is_empty());
        assert!(!history.owners.contains_key(&4));
        assert!(history.pending.is_empty());
    }

    #[test]
    fn transfer_preserves_original_owners_and_unresolved_transfers_wait() {
        let mut history = History::default();
        let mut initial = Observations::default();
        initial.selected.insert(1);
        initial.owner(2, CardOwner::Opponent);
        history.resolve(1, &mut initial);
        let mut later = Observations::default();
        for (id, new_owner) in [
            (1, CardOwner::Opponent),
            (2, CardOwner::Local),
            (3, CardOwner::Opponent),
        ] {
            later.transferred.insert(id);
            later.owner(id, new_owner);
            later.public.push((
                id,
                KnownCard {
                    card: Card::new(70),
                    zone: CardZone::Playing,
                    used: None,
                },
            ));
        }
        let opponent = history.resolve(1, &mut later);
        assert_eq!(opponent.revealed.len(), 1);
        assert_eq!(history.seen[0].0, 2);
        assert_eq!(later.mine.public, HashSet::from([1]));
        assert_eq!(history.pending[0].0, 3);
    }

    #[test]
    fn correction_removes_a_false_positive_from_slots_and_both_predictions() {
        let mut history = History::default();
        let play = KnownCard {
            card: Card::new(70),
            zone: CardZone::Unknown,
            used: None,
        };
        history.update(1, vec![(5, play.clone())]);
        let counts = Counts {
            hand: 2,
            deck: 5,
            covered: 0,
        };
        let (hand, deck) = history.inference.observe(&history.seen, counts, &[]);
        assert_eq!((hand.possible.len(), deck.possible.len()), (1, 1));
        let mut correction = Observations::default();
        correction.selected.insert(5);
        let opponent = history.resolve(1, &mut correction);
        assert_eq!(opponent.slots(), OpponentSlots::default());
        assert!(correction.mine.public.contains(&5));
        let (hand, deck) = history.inference.observe(&history.seen, counts, &[]);
        assert!(hand.possible.is_empty() && deck.possible.is_empty());
        assert_eq!((hand.unknown_min, deck.unknown_min), (2, 5));
        assert!(history.update(1, vec![(5, play)]).revealed.is_empty());
    }

    #[test]
    fn remembers_instances_without_guessing_locations() {
        let mut h = History::default();
        let mut card = KnownCard {
            card: Card::new(70),
            zone: CardZone::Playing,
            used: None,
        };
        assert_eq!(card.card.korean_name(), "무게추");
        h.update(1, vec![(5, card.clone())]);
        card.zone = CardZone::Discard;
        assert_eq!(
            h.update(1, vec![(5, card.clone())]).revealed,
            vec![card.clone()]
        );
        assert_eq!(h.update(1, vec![]).revealed[0].zone, CardZone::Unknown);
        assert_eq!(h.update(1, vec![(6, card)]).revealed.len(), 2);
        assert!(h.update(2, vec![]).revealed.is_empty());
    }

    #[test]
    fn hidden_slots_are_distinct_from_public_cards_with_unknown_location() {
        let mut history = History::default();
        let empty = history.update(1, vec![]);
        assert_eq!(empty.slots().normal, [None; 7]);
        assert_eq!(empty.slots().special, [None; 3]);
        let known = |id| KnownCard {
            card: Card::new(id),
            zone: CardZone::Playing,
            used: None,
        };
        history.update(1, vec![(1, known(47)), (2, known(70))]);
        let next = history.update(1, vec![(3, known(70))]);
        let slots = next.slots();
        assert_eq!(slots.special[0].unwrap().card.id, 47);
        assert_eq!(slots.normal[0].unwrap().zone, CardZone::Unknown);
        assert_eq!(slots.normal[1].unwrap().zone, CardZone::Playing);
        assert!(slots.normal[2].is_none());
        assert_eq!(history.update(2, vec![]).slots(), OpponentSlots::default());
    }

    #[test]
    fn extras_and_overflow_do_not_replace_deck_slots() {
        let mut extra = KnownCard {
            card: Card::new(47),
            zone: CardZone::Unknown,
            used: None,
        };
        extra.card.key = "na_05_oboro_a1_s_4_ex1".into();
        let mut cards = OpponentCards {
            revealed: vec![extra],
            ..Default::default()
        };
        assert_eq!(cards.slots().special, [None; 3]);
        for _ in 0..4 {
            cards.revealed.push(KnownCard {
                card: Card::new(47),
                zone: CardZone::Special,
                used: Some(true),
            });
        }
        let slots = cards.slots();
        assert_eq!(slots.other, vec![&cards.revealed[0], &cards.revealed[4]]);
    }
}
