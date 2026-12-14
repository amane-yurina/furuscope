//! After Tempered Attack changes face, both it and the displaced original
//! can appear in the local selection with the same current data ID.
use crate::{catalog::CardKind, deck::Observation, Card};
use std::collections::HashMap;

pub(super) fn reconcile(mine: &mut Observation, printed: &HashMap<i32, Card>) {
    for (&extra_id, original) in printed {
        let meta = original.metadata();
        if (meta.goddess, meta.variant, meta.kind)
            != (Some("hagane"), Some("a1"), CardKind::Additional)
        {
            continue;
        }
        let Some((_, face)) = mine.selected.iter().find(|(id, _)| *id == extra_id) else {
            continue;
        };
        if face.metadata().kind != CardKind::Normal {
            continue;
        }
        let mut matches = mine
            .selected
            .iter()
            .filter(|(id, card)| *id != extra_id && card.id == face.id);
        let Some(&(slot, _)) = matches.next() else {
            continue;
        };
        if matches.next().is_some() || !printed.get(&slot).is_some_and(|card| card.id == face.id) {
            continue;
        }
        mine.selected.retain(|(id, _)| *id != extra_id);
        // The original slot is stable even when a different instance is in play.
        // Never transfer old disclosures of the EX itself to the normal card.
        if let Some(&zone) = mine.zones.get(&extra_id) {
            mine.zones.entry(slot).or_insert(zone);
        }
    }
}

#[test]
fn duplicate_names_alone_are_not_enough_to_merge_two_instances() {
    let face = Card::new(226);
    let mut mine = Observation {
        selected: vec![(1, face.clone()), (2, face.clone())],
        ..Default::default()
    };
    let mut printed = HashMap::from([(
        1,
        Card {
            id: 779,
            key: "re_08_hagane_a1_s_1_ex1".into(),
        },
    )]);
    reconcile(&mut mine, &printed);
    assert_eq!(mine.selected.len(), 2);
    printed.insert(2, face.clone());
    mine.selected.push((3, face.clone()));
    reconcile(&mut mine, &printed);
    assert_eq!(mine.selected.len(), 3);
    mine.selected.pop();
    printed.insert(1, face);
    reconcile(&mut mine, &printed);
    assert_eq!(mine.selected.len(), 2);
}
