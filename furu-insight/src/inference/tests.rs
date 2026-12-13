use super::*;
use CardZone::*;
use Movement::*;

fn normal(id: i32, zone: CardZone) -> (i32, KnownCard) {
    (
        id,
        KnownCard {
            card: Card {
                id: id as u32,
                key: format!("test_n_{id}"),
            },
            zone,
            used: None,
        },
    )
}
fn counts(hand: usize, deck: usize, covered: usize) -> Counts {
    Counts {
        hand,
        deck,
        covered,
    }
}

#[test]
fn anonymous_and_midgame_hands() {
    let mut inference = Inference::default();
    let hand = inference.observe(&[], counts(3, 4, 0), &[]);
    assert_eq!(inference.worlds.len(), 35);
    assert!(hand.possible.is_empty());
    assert_eq!((hand.unknown_min, hand.unknown_max), (3, 3));
    let seen = [
        normal(1, Unknown),
        normal(2, Unknown),
        normal(3, Discard),
        normal(4, Enhancement),
    ];
    let hand = inference.observe(&seen, counts(2, 2, 1), &[Gap]);
    assert_eq!(hand.possible.len(), 2);
    assert!(hand.guaranteed.is_empty());
    assert_eq!((hand.unknown_min, hand.unknown_max), (0, 2));
}

#[test]
fn public_return_draw_cover_and_missing_event() {
    let mut inference = Inference::default();
    let mut seen = [normal(1, Discard), normal(2, Unknown)];
    inference.observe(&seen, counts(0, 6, 0), &[]);
    seen[0].1.zone = Unknown;
    let returned = inference.observe(&seen, counts(1, 6, 0), &[Return(1, Hand)]);
    assert_eq!(returned.guaranteed, vec![seen[0].1.card.clone()]);
    assert_eq!(returned.possible, returned.guaranteed);
    let draw = inference.observe(&seen, counts(2, 5, 0), &[Draw]);
    assert_eq!(draw.guaranteed, returned.guaranteed);
    assert_eq!(draw.possible.len(), 2);
    assert_eq!((draw.unknown_min, draw.unknown_max), (0, 1));
    let cover = inference.observe(&seen, counts(1, 5, 1), &[Cover]);
    assert!(cover.guaranteed.is_empty());
    assert_eq!(cover.possible.len(), 2);
    let missed = inference.observe(&seen, counts(1, 6, 0), &[Gap]);
    assert!(missed.guaranteed.is_empty());
    assert_eq!(missed.unknown_max, 1);
}

#[test]
fn play_reshuffle_and_reuse_preserve_enhancements() {
    let mut inference = Inference::default();
    let mut seen = [normal(1, Hand), normal(2, Enhancement)];
    inference.observe(&seen, counts(1, 4, 1), &[]);
    seen[0].1.zone = Discard;
    let played = inference.observe(&seen, counts(0, 4, 1), &[LeaveHand]);
    assert!(played.possible.is_empty());
    seen[0].1.zone = Unknown;
    let shuffled = inference.observe(&seen, counts(1, 5, 0), &[Reshuffle, Draw]);
    assert_eq!(shuffled.possible, vec![seen[0].1.card.clone()]);
    seen[0].1.zone = Playing;
    assert!(inference
        .observe(&seen, counts(0, 5, 0), &[LeaveHand])
        .possible
        .is_empty());
}

#[test]
fn all_known_and_nonstandard_effect() {
    let mut inference = Inference::default();
    let mut seen: Vec<_> = (1..=7)
        .map(|i| normal(i, if i <= 2 { Unknown } else { Discard }))
        .collect();
    let full = inference.observe(&seen, counts(2, 0, 0), &[]);
    assert_eq!(full.guaranteed.len(), 2);
    assert_eq!(full.unknown_max, 0);
    seen.push(normal(8, Unknown));
    let widened = inference.observe(&seen, counts(2, 1, 0), &[]);
    assert!(widened.guaranteed.is_empty());
    assert_eq!(widened.possible.len(), 3);
}
