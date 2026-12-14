use super::*;
use crate::CardZone::{self, Hand};
use crate::{inference::Counts, Card, KnownCard, OpponentSlots, SpecialStatus};
use observation::CardOwner;
use std::collections::HashSet;

impl MatchTracker {
    fn resolve(&mut self, game: usize, observed: &mut Observations) -> OpponentCards {
        self.begin(game);
        self.resolve_cards(observed)
    }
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
    let mut history = MatchTracker::default();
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
    let mut history = MatchTracker::default();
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
    assert_eq!(history.visibility.seen[0].0, 3);
    assert_eq!(observed.mine.public, HashSet::from([1, 2]));
    assert!(opponent.slots().special.iter().all(Option::is_none));
}

#[test]
fn pending_plays_require_owner_evidence_and_reset_per_match() {
    let mut history = MatchTracker::default();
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
    assert_eq!(history.ownership.owner(4), CardOwner::Unknown);
    assert!(history.visibility.pending.is_empty());
}

#[test]
fn transfer_preserves_original_owners_and_unresolved_transfers_wait() {
    let mut history = MatchTracker::default();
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
    assert_eq!(history.visibility.seen[0].0, 2);
    assert_eq!(later.mine.public, HashSet::from([1]));
    assert_eq!(history.visibility.pending[0].0, 3);
}

#[test]
fn correction_removes_a_false_positive_from_slots_and_both_predictions() {
    let mut history = MatchTracker::default();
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
    let (hand, deck) = history
        .inference
        .observe(&history.visibility.seen, counts, &[]);
    assert_eq!((hand.possible.len(), deck.possible.len()), (1, 1));
    let mut correction = Observations::default();
    correction.selected.insert(5);
    let opponent = history.resolve(1, &mut correction);
    assert_eq!(opponent.slots(), OpponentSlots::default());
    assert!(correction.mine.public.contains(&5));
    let (hand, deck) = history
        .inference
        .observe(&history.visibility.seen, counts, &[]);
    assert!(hand.possible.is_empty() && deck.possible.is_empty());
    assert_eq!((hand.unknown_min, deck.unknown_min), (2, 5));
    assert!(history.update(1, vec![(5, play)]).revealed.is_empty());
}

#[test]
fn remembers_instances_without_guessing_locations() {
    let mut h = MatchTracker::default();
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
    let mut history = MatchTracker::default();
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

#[test]
fn mirror_match_keeps_instances_distinct_and_resets() {
    let mut history = MatchTracker::default();
    let mut frame = sample(
        1,
        3,
        5,
        vec![
            GameEvent::FromBag(1, Card::new(236), Hand),
            GameEvent::FromBag(3, Card::new(70), Hand),
        ],
    );
    for id in [1, 2] {
        frame
            .observed
            .shown(id, CardOwner::Opponent, Card::new(236), true);
    }
    let result = history.observe(frame).opponent;
    assert_eq!(history.visibility.seen.len(), 1);
    assert_eq!(history.visibility.seen[0].0, 2);
    assert_eq!(result.slots().other.len(), 2);
    assert!(result.slots().normal.iter().all(Option::is_none));
    assert!(history
        .resolve(2, &mut Observations::default())
        .revealed
        .is_empty());
}

fn sample(processed: usize, hand: usize, deck: usize, events: Vec<GameEvent>) -> Frame {
    Frame {
        cursor: LogCursor {
            game: 1,
            log: 10,
            processed,
        },
        observed: Observations {
            events,
            ..Default::default()
        },
        me: Default::default(),
        counts: Some(Counts {
            hand,
            deck,
            covered: 0,
        }),
    }
}

#[test]
fn mixed_match_keeps_starting_slots_and_resets_all_state_on_game_change() {
    use GameEvent::*;
    let mut tracker = MatchTracker::default();
    let poison = Card::new(236);
    let mut frame = sample(
        2,
        2,
        6,
        vec![
            ReplayStart,
            FromBag(40, poison.clone(), CardZone::Deck),
            Transferred(40),
        ],
    );
    let mine = &mut frame.observed.mine;
    mine.selected = [209, 226, 227, 231, 232, 774, 775]
        .into_iter()
        .map(|id| (id as i32, Card::new(id)))
        .collect();
    mine.selected.push((
        51,
        Card {
            id: 779,
            key: "re_08_hagane_a1_s_1_ex1".into(),
        },
    ));
    mine.specials = [220, 241, 778]
        .into_iter()
        .map(|id| (id as i32, Card::new(id), SpecialStatus::Unused))
        .collect();
    frame
        .observed
        .shown(20, CardOwner::Opponent, Card::new(70), true);
    let current = tracker.observe(frame);
    let initial = current.me.initial_deck.unwrap();
    assert_eq!((initial.normal.len(), initial.special.len()), (7, 3));
    assert!(initial.normal.iter().all(|slot| slot.card.id != 779));
    assert_eq!(
        current.opponent.deck.unwrap().guaranteed,
        std::slice::from_ref(&poison)
    );
    let drawn = tracker.observe(sample(3, 3, 5, vec![Draw]));
    let later = drawn.me.initial_deck.unwrap();
    assert_eq!(later.normal, initial.normal);
    assert!(later
        .special
        .iter()
        .all(|s| s.status == SpecialStatus::Unknown));
    assert_eq!(drawn.opponent.hand.unwrap().guaranteed, [poison]);
    let mut next = sample(0, 0, 7, vec![]);
    next.cursor.game = 2;
    let next = tracker.observe(next);
    assert!(next.me.initial_deck.is_none());
    assert!(next.opponent.revealed.is_empty());
    assert!(next.opponent.deck.unwrap().possible.is_empty());
    assert_eq!(tracker.ownership.owner(40), CardOwner::Unknown);
}

#[test]
fn missing_counts_suspend_predictions_without_losing_disclosures() {
    let mut tracker = MatchTracker::default();
    let mut frame = sample(1, 2, 5, vec![]);
    frame
        .observed
        .shown(1, CardOwner::Opponent, Card::new(70), true);
    tracker.observe(frame);
    let mut missing = sample(0, 0, 0, vec![GameEvent::Gap]);
    missing.counts = None;
    let opponent = tracker.observe(missing).opponent;
    assert!(opponent.hand.is_none() && opponent.deck.is_none());
    assert_eq!(opponent.revealed.len(), 1);
    let resumed = tracker.observe(sample(2, 2, 5, vec![GameEvent::ReplayStart]));
    let hand = resumed.opponent.hand.unwrap();
    assert_eq!(hand.possible, [Card::new(70)]);
    assert!(hand.guaranteed.is_empty());
}

#[test]
fn late_attach_after_tempering_tracks_the_active_face_in_the_original_slot() {
    let mut tracker = MatchTracker::default();
    let rapid = Card {
        id: 94,
        key: "na_03_himika_o_n_2_s4".into(),
    };
    let mut frame = sample(12, 1, 1, vec![]);
    frame.observed.printed.insert(
        51,
        Card {
            id: 779,
            key: "re_08_hagane_a1_s_1_ex1".into(),
        },
    );
    frame.observed.printed.insert(86, rapid.clone());
    let mine = &mut frame.observed.mine;
    mine.selected = vec![(51, rapid.clone()), (86, rapid.clone())];
    mine.selected.extend(
        [209, 226, 227, 231, 232, 774]
            .into_iter()
            .map(|id| (id as i32, Card::new(id))),
    );
    mine.specials = [220, 241, 778]
        .into_iter()
        .map(|id| (id as i32, Card::new(id), SpecialStatus::Unused))
        .collect();
    mine.zones.insert(51, CardZone::Deck);
    mine.public.insert(51);
    let deck = tracker.observe(frame).me.initial_deck.unwrap();
    let found: Vec<_> = deck.normal.iter().filter(|row| row.card == rapid).collect();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].deck_status, crate::DeckStatus::InDeck);
    assert_eq!(found[0].visibility, crate::CardVisibility::Unknown);
    let mut next = sample(13, 1, 1, vec![]);
    next.observed.mine.zones.insert(86, CardZone::Discard);
    let deck = tracker.observe(next).me.initial_deck.unwrap();
    let row = deck.normal.iter().find(|row| row.card == rapid).unwrap();
    assert_eq!(row.deck_status, crate::DeckStatus::NotInDeck);
    assert!(row.is_revealed());
}
