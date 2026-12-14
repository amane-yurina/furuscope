use super::*;
use crate::{Card, CardZone::*, OpponentCards};
use GameEvent::*;

#[test]
fn only_unconsumed_moves_advance_normal_inference() {
    let mut rules = Mechanics::default();
    let mut moves = Vec::new();
    for event in [
        FromBag(1, Card::new(236), Deck),
        Transferred(1),
        Draw,
        Draw,
        Played(1),
        Return(1, Hand),
        ToBag(1),
        FromBag(1, Card::new(236), Deck),
        Reshuffle,
        Draw,
        Return(2, Deck),
        Transferred(2),
    ] {
        rules.on_event(event, &mut moves);
    }
    assert!(matches!(
        moves.as_slice(),
        [
            Movement::Draw,
            Movement::Reshuffle,
            Movement::Draw,
            Movement::Return(2, CardZone::Deck),
            Movement::Gap
        ]
    ));
    let mut opponent = OpponentCards::default();
    rules.additional().record(&mut opponent);
    assert_eq!(opponent.revealed.len(), 1);
    assert_eq!(opponent.revealed[0].zone, Unknown);
}

#[test]
fn replay_replaces_previous_extras_and_only_movement_gaps_forget_positions() {
    let mut rules = Mechanics::default();
    let mut moves = Vec::new();
    let zones = |rules: &Mechanics| {
        let mut opponent = OpponentCards::default();
        rules.additional().record(&mut opponent);
        opponent
            .revealed
            .into_iter()
            .map(|c| c.zone)
            .collect::<Vec<_>>()
    };
    rules.on_event(FromBag(1, Card::new(236), Hand), &mut moves);
    rules.on_event(InferenceGap, &mut moves);
    assert_eq!(zones(&rules), [Hand]);
    rules.on_event(Gap, &mut moves);
    assert_eq!(zones(&rules), [Unknown]);
    rules.on_event(ReplayStart, &mut moves);
    rules.on_event(FromBag(2, Card::new(472), Hand), &mut moves);
    assert!(zones(&rules).is_empty());
}
