//! Keep public identity across frames. Only fresh evidence establishes a location.
use super::{
    observation::{CardOwner, Observations},
    ownership::OwnershipTracker,
};
use crate::{CardZone, KnownCard, OpponentCards};

#[derive(Default)]
pub(super) struct VisibilityTracker {
    pub(super) seen: Vec<(i32, KnownCard)>,
    pub(super) pending: Vec<(i32, KnownCard)>,
}

impl VisibilityTracker {
    /// A correction changes inference slot indices. Tell the caller to reset predictions.
    pub fn correct(&mut self, owners: &OwnershipTracker, observed: &mut Observations) -> bool {
        let old_len = self.seen.len();
        self.seen.retain(|(id, _)| {
            if owners.owner(*id) == CardOwner::Local {
                observed.mine.public.insert(*id);
                return false;
            }
            true
        });

        old_len != self.seen.len()
    }

    pub fn observe(
        &mut self,
        owners: &OwnershipTracker,
        observed: &mut Observations,
        mut locate_local: impl FnMut(i32, CardZone),
    ) -> OpponentCards {
        let mut visible = Vec::new();
        for (id, mut card) in std::mem::take(&mut self.pending)
            .into_iter()
            .chain(observed.public.drain(..))
        {
            match owners.owner(id) {
                CardOwner::Local => {
                    observed.mine.public.insert(id);
                    if card.zone != CardZone::Unknown {
                        locate_local(id, card.zone);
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

        self.record(visible)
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
