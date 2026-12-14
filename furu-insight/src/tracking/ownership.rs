//! Currently holding a transferred card does not establish its original owner.
use super::observation::{CardOwner, Observations};
use crate::catalog::SPECIAL_COUNT;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct OwnershipTracker {
    owners: HashMap<i32, CardOwner>,
}

impl OwnershipTracker {
    pub fn owner(&self, id: i32) -> CardOwner {
        self.owners.get(&id).copied().unwrap_or(CardOwner::Unknown)
    }

    pub fn update(
        &mut self,
        observed: &mut Observations,
        has_specials: bool,
        local_extras: impl Iterator<Item = i32>,
    ) {
        // The original local selection overrides even an earlier incorrect sample.
        if !has_specials && observed.mine.specials.len() == SPECIAL_COUNT {
            for (id, _, _) in &observed.mine.specials {
                if !observed.transferred.contains(id)
                    && observed.owners.get(id) == Some(&CardOwner::Local)
                {
                    observed.selected.insert(*id);
                }
            }
        }

        for id in local_extras {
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
    }
}
