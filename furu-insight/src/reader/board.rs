use super::{
    zone_allowed, Board, CardOwner, CardZone, Counts, Observations, PublicZones, COVERED, DECK,
    DISCARD, ENHANCE, HAND, OPPONENT, SPECIAL, USING,
};
use crate::offset::{face, game, play, state, unity, using_item, using_view, zone};
use crate::{catalog::NORMAL_COUNT, Card, KnownCard, MyCards, SpecialStatus};
use std::io::{self, ErrorKind};

impl Board<'_> {
    // Expose only the UI count and zone number. Never follow the list at zone::CARDS.
    pub(super) fn public_counts(&self) -> io::Result<Option<PublicZones>> {
        let mut headers = [(0, 0); 5];
        for (slot, kind) in headers
            .iter_mut()
            .zip([HAND, DECK, COVERED, DISCARD, ENHANCE])
        {
            let view = self.p.lookup(self.zones, OPPONENT | kind)?;
            if view == 0
                || self.p.pointer(view + unity::CACHED_PTR)? == 0
                || self.p.flag(view + zone::IS_LOCAL)? != 0
                || self.p.int(view + zone::KIND)? != kind
            {
                return Ok(None);
            }
            let count = self.p.int(view + zone::COUNT)?;
            let id = self.p.int(view + zone::ID)?;
            if !(0..=256).contains(&count) || id <= 0 {
                return Ok(None);
            }
            *slot = (id, count as usize);
        }
        let [(hand, h), (deck, d), (covered, c), (discard, _), (enhancement, _)] = headers;
        Ok(Some(PublicZones {
            counts: Counts {
                hand: h,
                deck: d,
                covered: c,
            },
            hand,
            deck,
            covered,
            discard,
            enhancement,
        }))
    }

    pub(super) fn zone(&self, key: i32) -> io::Result<usize> {
        if !zone_allowed(key) {
            return Err(ErrorKind::PermissionDenied.into());
        }
        let view = self.p.lookup(self.zones, key)?;
        if view == 0
            || self.p.pointer(view + unity::CACHED_PTR)? == 0
            || self.p.flag(view + zone::IS_LOCAL)? != u8::from(key & OPPONENT == 0)
            || self.p.int(view + zone::KIND)? != key & !OPPONENT
        {
            return Ok(0);
        }
        Ok(view)
    }

    fn read_deck(&self, me: &mut MyCards, observed: &mut Observations) -> io::Result<()> {
        let obs = &mut observed.mine;
        let selected = self.p.ids(self.game + game::SELECTED_CARDS)?;
        observed
            .selected
            .extend(selected.iter().copied().filter(|id| *id > 0));
        let deck = self.zone(DECK)?;
        if deck == 0 {
            return Ok(());
        }
        let count = self.p.int(deck + zone::COUNT)?;
        if !(0..=256).contains(&count) {
            return Err(ErrorKind::InvalidData.into());
        }
        let owner = self.players.local;
        if owner <= 0 {
            me.unknown_deck_count = count as usize;
            return Ok(());
        }
        let zone_id = self.p.int(deck + zone::ID)?;
        obs.before_deal = count as usize == NORMAL_COUNT;
        // The selection list contains local instance IDs. Never walk the draw pile.
        for instance in selected {
            let state = self.p.lookup(self.states, instance)?;
            if state != 0 && owner > 0 && self.p.int(state + state::OWNER)? == owner {
                if let Some(card) = self.identity(instance, state)? {
                    if self.p.int(state + state::ZONE)? == zone_id {
                        obs.zones.insert(instance, CardZone::Deck);
                        me.deck.push(card.clone());
                    }
                    obs.selected.push((instance, card));
                }
            }
        }
        // Resolve ambiguous faces only within the known local selection.
        for (id, card) in &obs.selected {
            if obs
                .selected
                .iter()
                .any(|(other, c)| other != id && c.id == card.id)
            {
                if let Ok(Some(printed)) = self.printed_card(*id, None) {
                    observed.printed.insert(*id, printed);
                }
            }
        }
        if me.deck.len() > count as usize {
            me.deck.clear();
            obs.zones.clear();
        }
        me.deck.sort_by_key(|c| c.id);
        me.unknown_deck_count = count as usize - me.deck.len();
        Ok(())
    }

    fn read_playing(&self, observed: &mut Observations) -> io::Result<()> {
        let view = self.zone(USING)?;
        if view == 0 {
            return Ok(());
        }
        let (items, len) = self.p.list(view + using_view::ITEMS)?;
        for i in 0..len {
            let item = self.p.pointer(items + i * size_of::<usize>())?;
            if item == 0 || self.p.flag(item + using_item::IS_EFFECT)? != 0 {
                continue;
            }
            let face = self.p.pointer(item + using_item::FACE)?;
            if face == 0 || self.p.flag(face + face::FACE_UP)? != 1 {
                continue;
            }
            let declaration = self.p.pointer(item + using_item::DECLARATION)?;
            if declaration != 0 && self.p.int(declaration + play::PROXY)? != 0 {
                continue;
            }
            // Only use the rendered front. A declaration can have a separate proxy.
            let id = self.p.int(face + face::DATA_ID)?;
            let instance = self.p.int(item + using_item::INSTANCE)?;
            let owner = self.p.int(item + using_item::OWNER)?;
            if id > 0
                && instance > 0
                && self.p.flag(face + face::FACE_UP)? == 1
                && self.p.pointer(item + using_item::FACE)? == face
                && self.p.int(item + using_item::INSTANCE)? == instance
                && self.p.int(face + face::DATA_ID)? == id
                && self.p.int(item + using_item::OWNER)? == owner
            {
                // Cross-check the public play area before trusting a recycled UI item.
                let state = self.p.lookup(self.states, instance)?;
                if state == 0
                    || self.p.int(state + state::INSTANCE)? != instance
                    || self.p.int(state + state::ZONE)? != self.p.int(view + zone::ID)?
                    || self.p.int(state + state::DATA_ID)? != id
                    || self.p.int(state + state::OWNER)? != owner
                {
                    continue;
                }
                observed.owner(instance, self.players.owner(owner));
                observed.public.push((
                    instance,
                    KnownCard {
                        card: Card::new(id as u32),
                        zone: CardZone::Playing,
                        used: None,
                    },
                ));
            }
        }
        Ok(())
    }

    pub(super) fn read(&self, observed: &mut Observations) -> io::Result<MyCards> {
        let mut me = MyCards::default();
        self.read_deck(&mut me, observed)?;
        self.read_playing(observed)?;
        for key in [
            HAND,
            COVERED,
            DISCARD,
            SPECIAL,
            ENHANCE,
            OPPONENT | DISCARD,
            OPPONENT | ENHANCE,
        ] {
            let view = self.zone(key)?;
            if view == 0 {
                continue;
            }
            let zone_id = self.p.int(view + zone::ID)?;
            for instance in self.p.ids(view + zone::CARDS)? {
                let state = self.p.lookup(self.states, instance)?;
                if state == 0 || self.p.int(state + state::ZONE)? != zone_id {
                    continue;
                }
                let Some(card) = self.identity(instance, state)? else {
                    continue;
                };
                let owner = self.players.owner(self.p.int(state + state::OWNER)?);
                if self.p.int(state + state::INSTANCE)? != instance
                    || self.p.int(state + state::ZONE)? != zone_id
                {
                    continue;
                }
                if matches!(key, HAND | COVERED | SPECIAL) && owner == CardOwner::Local {
                    observed.owner(instance, owner);
                }
                if matches!(key & !OPPONENT, DISCARD | ENHANCE) {
                    observed.owner(instance, owner);
                    let zone = if key & !OPPONENT == DISCARD {
                        CardZone::Discard
                    } else {
                        CardZone::Enhancement
                    };
                    observed.public.push((
                        instance,
                        KnownCard {
                            card: card.clone(),
                            zone,
                            used: None,
                        },
                    ));
                }
                match key {
                    HAND | COVERED | DISCARD | ENHANCE => {
                        let (zone, cards) = match key {
                            HAND => (CardZone::Hand, &mut me.hand),
                            COVERED => (CardZone::Covered, &mut me.covered),
                            DISCARD => (CardZone::Discard, &mut me.discard),
                            _ => (CardZone::Enhancement, &mut me.enhancements),
                        };
                        observed.mine.zones.insert(instance, zone);
                        cards.push(card);
                    }
                    SPECIAL => {
                        let (status, used) = match self.p.int(state + state::STATUS)? {
                            0 => (SpecialStatus::Unused, Some(false)),
                            2 => (SpecialStatus::Used, Some(true)),
                            _ => (SpecialStatus::Unknown, None),
                        };
                        observed
                            .mine
                            .specials
                            .push((instance, card.clone(), status));
                        me.specials.push(KnownCard {
                            card,
                            zone: CardZone::Special,
                            used,
                        });
                    }
                    _ => {}
                }
            }
        }
        Ok(me)
    }
}
