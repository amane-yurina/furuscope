use super::{Board, CardOwner, CardZone, LogCursor, Observations, PublicZones, POISON};
use crate::offset::{
    action, array, card_data, card_move, confirm, game, list, play, record, show, state, zone,
};
use crate::tracking::observation::GameEvent;
use crate::{Card, KnownCard};
use std::io;

// ActionType wire values, also used by core/replay-codes.ts.
mod action_type {
    pub const MOVE_CARD: i32 = 1;
    pub const SHUFFLE_DECK: i32 = 3;
    pub const UPDATE_USING_CARD: i32 = 206;
}

impl Board<'_> {
    fn local_bag(&self) -> io::Result<Option<i32>> {
        let view = self.p.lookup(self.zones, POISON)?;
        if view == 0
            || self.p.flag(view + zone::IS_LOCAL)? != 1
            || self.p.int(view + zone::KIND)? != POISON
        {
            return Ok(None);
        }
        let id = self.p.int(view + zone::ID)?;
        Ok((id > 0).then_some(id))
    }

    fn movement(
        &self,
        z: PublicZones,
        payload: usize,
        bag: Option<i32>,
        observed: &mut Observations,
    ) -> io::Result<()> {
        let events = &mut observed.events;
        if !self.p.class_matches(payload, b"CardMovePayload\0")? {
            events.push(GameEvent::Gap);
            return Ok(());
        }
        let from = self.p.int(payload + card_move::FROM)?;
        let to = self.p.int(payload + card_move::TO)?;
        if Some(from) == bag {
            if let Some(zone @ (CardZone::Hand | CardZone::Deck)) = z.destination(to) {
                // The sender knows their own choice even for a face-down transfer.
                for id in self.p.ids(payload + card_move::CARD_IDS)? {
                    if id <= 0 {
                        continue;
                    }
                    let state = self.p.lookup(self.states, id)?;
                    if state == 0 || self.p.int(state + state::INSTANCE)? != id {
                        continue;
                    }
                    if let Some(card) = self.identity(id, state)? {
                        events.push(GameEvent::FromBag(id, card, zone));
                    }
                }
                return Ok(());
            }
        }
        if Some(to) == bag {
            for id in self.p.ids(payload + card_move::CARD_IDS)? {
                events.push(GameEvent::ToBag(id));
            }
            return Ok(());
        }

        if to == z.deck || from == z.deck {
            events.push(GameEvent::DeckMove {
                from: z.destination(from),
                to: z.destination(to),
            });
        }
        if (from == z.deck && to == z.hand) || from == z.hand {
            // Read only the number of moved cards, never the hidden IDs.
            let list = self.p.pointer(payload + card_move::CARD_IDS)?;
            let count = if list == 0 {
                0
            } else {
                self.p.int(list + list::SIZE)?
            };

            if (1..=256).contains(&count) {
                for _ in 0..count {
                    events.push(if from == z.deck {
                        GameEvent::Draw
                    } else if to == z.covered {
                        GameEvent::Cover
                    } else if z.destination(to).is_none() {
                        GameEvent::LeaveHand
                    } else {
                        GameEvent::InferenceGap
                    });
                }
            } else {
                events.push(GameEvent::Gap);
            }
        } else if (from == z.discard || from == z.enhancement)
            && self.p.flag(payload + card_move::FACE_UP)? == 1
        {
            if let Some(zone) = z.destination(to) {
                // Only the IDs already face up at the public source can be referenced.
                for id in self.p.ids(payload + card_move::CARD_IDS)? {
                    events.push(GameEvent::Return(id, zone));
                }
            }
        } else if z.destination(from).is_some() || z.destination(to).is_some() {
            events.push(GameEvent::InferenceGap)
        }
        Ok(())
    }

    // Look up UI card data only for the exact IDs in an explicit reveal.
    // Never follow the opponent's hand list or read its current location.
    fn shown_card(
        &self,
        instance: i32,
        observed: &mut Observations,
        public: bool,
    ) -> io::Result<()> {
        if instance <= 0 {
            return Ok(());
        }
        let data = self
            .p
            .lookup(self.p.pointer(self.game + game::CARD_DATA)?, instance)?;
        if data == 0 {
            return Ok(());
        }
        let id = self.p.int(data + card_data::ID)?;
        let state = self.p.lookup(self.states, instance)?;
        if id > 0 && state != 0 && self.p.int(state + state::INSTANCE)? == instance {
            let owner = self.players.owner(self.p.int(state + state::OWNER)?);
            observed.shown(instance, owner, Card::new(id as u32), public);
        }
        Ok(())
    }

    fn confirm_cards(&self, payload: usize, observed: &mut Observations) -> io::Result<()> {
        let ids = self.p.pointer(payload + confirm::CARD_IDS)?;
        if !self.p.class_matches(ids, b"Int32[]\0")? {
            return Ok(());
        }
        let len = self.p.pointer(ids + array::LENGTH)?;
        if len <= 256 {
            for i in 0..len {
                self.shown_card(
                    self.p.int(ids + array::DATA + size_of::<i32>() * i)?,
                    observed,
                    false,
                )?;
            }
        }
        Ok(())
    }

    pub(super) fn public_plays(
        &self,
        log: usize,
        cursor: LogCursor,
        observed: &mut Observations,
        zones: Option<PublicZones>,
    ) -> io::Result<usize> {
        if log == 0 {
            observed.events.push(GameEvent::Gap);
            return Ok(0);
        }
        let opponent = self.players.remote;
        let records = self.p.pointer(log + list::ITEMS)?;
        let count = self.p.int(log + list::SIZE)?;
        if opponent <= 0
            || records == 0
            || !(1..=32768).contains(&count)
            || count as usize > self.p.pointer(records + array::LENGTH)?
        {
            return Ok(0);
        }
        let count = count as usize;

        let start = cursor.start(self.game, log, count);
        if start == 0 {
            observed.events.push(GameEvent::ReplayStart);
        }
        let bag = if start < count {
            self.local_bag()?
        } else {
            None
        };
        for i in start..count {
            let record = self
                .p
                .pointer(records + array::DATA + i * size_of::<usize>())?;
            if record == 0 {
                observed.events.push(GameEvent::Gap);
                continue;
            }
            let action = self.p.pointer(record + record::ACTION)?;
            if action == 0 {
                observed.events.push(GameEvent::Gap);
                continue;
            }
            let private = self.p.int(action + action::PRIVATE_FOR)?;
            if private != 0 && self.players.owner(private) != CardOwner::Local {
                if matches!(
                    self.p.int(action + action::KIND)?,
                    action_type::MOVE_CARD | action_type::SHUFFLE_DECK
                ) {
                    observed.events.push(GameEvent::Gap);
                } else {
                    observed.events.push(GameEvent::InferenceGap);
                }
                continue;
            }
            let payload = self.p.pointer(action + action::PAYLOAD)?;
            if self
                .players
                .can_confirm(self.p.int(action + action::PLAYER)?, private)
                && self
                    .p
                    .class_matches(payload, b"RequestConfirmCardsPayload\0")?
            {
                self.confirm_cards(payload, observed)?;
            }
            let kind = self.p.int(action + action::KIND)?;
            if let Some(z) = zones {
                if kind == action_type::MOVE_CARD
                    && self.movement(z, payload, bag, observed).is_err()
                {
                    observed.events.push(GameEvent::Gap);
                }
                if kind == action_type::SHUFFLE_DECK
                    && self.p.int(action + action::PLAYER)? == opponent
                {
                    observed.events.push(GameEvent::Reshuffle)
                }
            }
            if private != 0 {
                observed.events.push(GameEvent::InferenceGap);
                continue;
            }
            if kind != action_type::UPDATE_USING_CARD {
                if kind == action_type::MOVE_CARD
                    && self.p.class_matches(payload, b"CardMovePayload\0")?
                    && self.p.flag(payload + card_move::CHANGE_OWNER)? == 1
                    && self.p.flag(payload + card_move::FACE_UP)? == 1
                {
                    for id in self.p.ids(payload + card_move::CARD_IDS)? {
                        observed.events.push(GameEvent::Transferred(id));
                    }
                }
                if self.p.class_matches(payload, b"ShowCardPayload\0")? {
                    let instance = self.p.int(payload + show::INSTANCE)?;
                    observed.mine.public.insert(instance);
                    self.shown_card(instance, observed, true)?;
                }
                continue;
            }
            if !self.p.class_matches(payload, b"CardPayload\0")?
                || self.p.int(payload + play::PROXY)? != 0
            {
                continue;
            }
            let instance = self.p.int(payload + play::INSTANCE)?;
            let id = self.p.int(payload + play::DATA_ID)?;
            if instance > 0 && id > 0 {
                observed.events.push(GameEvent::Played(instance));
                observed.public.push((
                    instance,
                    KnownCard {
                        card: Card::new(id as u32),
                        zone: CardZone::Unknown,
                        used: None,
                    },
                ));
            }
        }
        Ok(count)
    }
}
