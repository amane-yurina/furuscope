use super::*;

fn card(id: i32) -> Card {
    Card {
        id: id as u32,
        key: format!("card_{id}"),
    }
}
fn deal() -> Observation {
    Observation {
        before_deal: true,
        selected: (1..=7).rev().map(|i| (i, card(i))).collect(),
        specials: (8..=10)
            .map(|i| (i, card(i), SpecialStatus::Unused))
            .collect(),
        ..Default::default()
    }
}

#[test]
fn hagane_extra_does_not_count_toward_the_seven_starting_cards() {
    let mut obs = deal();
    obs.selected.insert(
        0,
        (
            51,
            Card {
                id: 779,
                key: "re_08_hagane_a1_s_1_ex1".into(),
            },
        ),
    );
    let mut history = DeckHistory::default();
    let mut partial = deal();
    partial.selected.pop();
    partial.selected.push(obs.selected[0].clone());
    assert!(history.update(partial).is_none());
    let deck = history.update(obs).unwrap();
    assert_eq!(deck.normal.len(), 7);
    assert!(deck.normal.iter().all(|row| row.card.id != 779));
    assert_eq!(deck.special.len(), 3);
}

#[test]
fn opening_selection_and_overlay_contract_survive_missing_zones() {
    let mut history = DeckHistory::default();
    let mut opening = deal();
    opening.zones.insert(1, CardZone::Deck);
    opening.specials[0].2 = SpecialStatus::Used;
    let deck = history.update(opening).unwrap();
    let payload = serde_json::to_value(&deck).unwrap();
    assert_eq!(
        payload["normal"][0],
        serde_json::json!({
            "card": {"id": 1, "key": "card_1"}, "zone": "deck",
            "deckStatus": "inDeck", "visibility": "hidden"
        })
    );
    assert_eq!(
        payload["special"][1],
        serde_json::json!({
            "card": {"id": 8, "key": "card_8"}, "status": "used", "visibility": "revealed"
        })
    );
    let later = history.update(Observation::default()).unwrap();
    assert_eq!(later.normal.len(), 7);
    assert_eq!(later.special.len(), 3);
    assert_eq!(later.normal[0].deck_status, DeckStatus::Possible);
    assert_eq!(later.special[0].status, SpecialStatus::Unknown);
    assert_eq!(later.special[1].visibility, CardVisibility::Revealed);
}

#[test]
fn public_history_survives_reshuffle_and_special_reuse() {
    let mut history = DeckHistory::default();
    let mut first = deal();
    first.zones.insert(1, CardZone::Covered);
    let deck = history.update(first).unwrap();
    assert_eq!(deck.normal[0].visibility, CardVisibility::Hidden);
    assert!(!deck.normal[0].can_be_in_deck());
    let mut second = deal();
    second.zones.insert(1, CardZone::Discard);
    second.specials[0].2 = SpecialStatus::Used;
    second.public.insert(2);
    history.update(second);
    let mut third = deal();
    third.zones.insert(1, CardZone::Deck);
    third.selected.push((19, card(19)));
    let deck = history.update(third).unwrap();
    assert_eq!(deck.normal.len(), 7);
    assert!(deck.normal[0].is_revealed() && deck.normal[0].can_be_in_deck());
    assert!(deck.normal[1].is_revealed());
    let special = deck.special.iter().find(|s| s.card.id == 8).unwrap();
    assert!(special.is_revealed() && !special.is_used());
    let json = serde_json::to_value(deck).unwrap();
    assert_eq!(json["normal"][0]["deckStatus"], "inDeck");
    assert_eq!(json["normal"][0]["visibility"], "revealed");
}

#[test]
fn late_attach_never_assumes_hidden_and_incomplete_decks_wait() {
    let mut history = DeckHistory::default();
    let mut partial = deal();
    partial.before_deal = false;
    partial.selected.pop();
    assert!(history.update(partial).is_none());
    let deck = history.update(deal()).unwrap();
    assert_eq!(deck.normal[0].visibility, CardVisibility::Unknown);
    assert_eq!(deck.normal[0].deck_status, DeckStatus::Possible);
    let reset = DeckHistory::default().update(deal()).unwrap();
    assert_eq!(reset.normal[0].visibility, CardVisibility::Hidden);
}
