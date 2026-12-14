use super::Poisons;
use crate::inference::{Counts, Inference, Movement};
use crate::mechanics::additional::AdditionalCards;
use crate::{Card, CardZone::*, KnownCard};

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
    let (hand, deck) =
        AdditionalCards::new(p.cards()).infer(&mut inference, &seen, counts(6, 5, 0), &[]);
    assert_eq!(hand.guaranteed.len(), 4);
    assert_eq!(hand.unknown_max, 2);
    assert_eq!(deck.guaranteed, vec![Card::new(70)]);
    let (hand, _) = AdditionalCards::new(p.cards()).infer(
        &mut inference,
        &seen,
        counts(5, 5, 1),
        &[Movement::Cover],
    );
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
    let (_, deck) =
        AdditionalCards::new(p.cards()).infer(&mut inference, &[], counts(2, 7, 0), &[]);
    assert_eq!(deck.guaranteed.len(), 2);
    assert!(p.draw());
    let (hand, deck) =
        AdditionalCards::new(p.cards()).infer(&mut inference, &[], counts(3, 6, 0), &[]);
    assert_eq!(hand.guaranteed, vec![Card::new(237)]);
    assert_eq!(deck.guaranteed, vec![Card::new(236)]);
    p.remove(2);
    let (hand, _) =
        AdditionalCards::new(p.cards()).infer(&mut inference, &[], counts(2, 6, 0), &[]);
    assert!(hand.possible.is_empty());
    p.send(2, Card::new(237), Hand);
    assert_eq!(p.cards().count(), 2);
    p.shuffle();
    assert!(!p.draw());
    let (hand, deck) = AdditionalCards::new(p.cards()).infer(
        &mut inference,
        &[],
        counts(4, 5, 0),
        &[Movement::Draw],
    );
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
    let (hand, deck) =
        AdditionalCards::new(p.cards()).infer(&mut Inference::default(), &[], counts(2, 6, 0), &[]);
    assert!(hand.guaranteed.is_empty() && deck.guaranteed.is_empty());
    assert_eq!(hand.possible, vec![Card::new(237)]);
    assert_eq!(deck.possible, hand.possible);
    assert!(p.locate(1, Deck));
    assert!(!p.locate(9, Deck));
}
