mod poison;
use crate::deck::{DeckHistory, InitialDeck, Observation, SpecialStatus};
use crate::inference::{Counts, DeckPossibilities, HandPossibilities, Inference, Movement};
use crate::offset::{
    action, array, battle_log, card_data, card_move, class, confirm, dict, entry, face, game, list,
    manager, play, player, record, show, state, text, ui, unity, using_item, using_view, zone,
};
use crate::{process::Process, GameReader, OPPONENT};
use poison::Poisons;
use std::{
    collections::{HashMap, HashSet},
    io::{self, ErrorKind},
    sync::LazyLock,
};

static IDS: LazyLock<HashMap<u32, String>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../data/card-ids.json")).unwrap());
static NAMES: LazyLock<HashMap<String, Vec<String>>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../data/card-names.json")).unwrap());

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Card {
    pub id: u32,
    pub key: String,
}
impl Card {
    fn new(id: u32) -> Self {
        Self {
            id,
            key: IDS.get(&id).cloned().unwrap_or_else(|| format!("#{id}")),
        }
    }
    pub fn korean_name(&self) -> &str {
        NAMES
            .get(&self.key)
            .and_then(|n| n.first())
            .map_or(&self.key, String::as_str)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CardZone {
    Hand,
    Deck,
    Discard,
    Covered,
    Special,
    Enhancement,
    Playing,
    Outside,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownCard {
    pub card: Card,
    pub zone: CardZone,
    pub used: Option<bool>,
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct MyCards {
    /// Stable original selection, available after observing all seven and three cards.
    pub initial_deck: Option<InitialDeck>,
    pub hand: Vec<Card>,
    pub deck: Vec<Card>,
    pub unknown_deck_count: usize,
    pub specials: Vec<KnownCard>,
    pub discard: Vec<Card>,
    pub covered: Vec<Card>,
    pub enhancements: Vec<Card>,
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct OpponentCards {
    pub revealed: Vec<KnownCard>,
    pub hand: Option<HandPossibilities>,
    pub deck: Option<DeckPossibilities>,
}

/// Each None is a display placeholder, with no card identity or location.
/// Some with CardZone::Unknown means the name is public but its location is not.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct OpponentSlots<'a> {
    pub normal: [Option<&'a KnownCard>; 7],
    pub special: [Option<&'a KnownCard>; 3],
    pub other: Vec<&'a KnownCard>,
}

impl OpponentCards {
    /// None when the public hand count is unavailable.
    pub fn hand_possibilities(&self) -> Option<&HandPossibilities> {
        self.hand.as_ref()
    }

    /// Public draw-pile inference at the same observation as the hand.
    pub fn deck_possibilities(&self) -> Option<&DeckPossibilities> {
        self.deck.as_ref()
    }

    /// Group by first observation. Array indices never represent draw order.
    pub fn slots(&self) -> OpponentSlots<'_> {
        let mut slots = OpponentSlots::default();
        let mut normal = slots.normal.iter_mut();
        let mut special = slots.special.iter_mut();
        for known in &self.revealed {
            let key = &known.card.key;
            let slot = if key.contains("_ex") {
                None
            } else if key.contains("_n_") {
                normal.next()
            } else if key.contains("_s_") {
                special.next()
            } else {
                None
            };
            if let Some(slot) = slot {
                *slot = Some(known);
            } else {
                slots.other.push(known);
            }
        }
        slots
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardSnapshot {
    pub me: MyCards,
    pub opponent: OpponentCards,
}

#[derive(Default)]
pub(crate) struct History {
    poisons: Poisons,
    deck: DeckHistory,
    owners: HashMap<i32, CardOwner>,
    pending: Vec<(i32, KnownCard)>,
    inference: Inference,
    game: usize,
    seen: Vec<(i32, KnownCard)>,
    log: usize,
    processed: usize,
}
impl History {
    fn resolve(&mut self, game: usize, observed: &mut Observations) -> OpponentCards {
        if self.game != game {
            *self = Self {
                game,
                ..Self::default()
            };
        }
        // The original local selection overrides even an earlier incorrect sample.
        if !self.deck.has_specials() && observed.mine.specials.len() == 3 {
            for (id, _, _) in &observed.mine.specials {
                if !observed.transferred.contains(id)
                    && observed.owners.get(id) == Some(&CardOwner::Local)
                {
                    observed.selected.insert(*id);
                }
            }
        }
        // An outgoing poison is still from our bag even when the receiver plays it.
        for id in observed.poisons.ids() {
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
        let old_len = self.seen.len();
        self.seen.retain(|(id, _)| {
            if self.owners.get(id) == Some(&CardOwner::Local) {
                observed.mine.public.insert(*id);
                return false;
            }
            true
        });
        if old_len != self.seen.len() {
            self.inference = Inference::default();
        }
        let mut visible = Vec::new();
        for (id, mut card) in std::mem::take(&mut self.pending)
            .into_iter()
            .chain(observed.public.drain(..))
        {
            match self.owners.get(&id).copied().unwrap_or(CardOwner::Unknown) {
                CardOwner::Local => {
                    observed.mine.public.insert(id);
                    if card.zone != CardZone::Unknown {
                        observed.poisons.locate(id, card.zone);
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
        let mut result = self.record(visible);
        self.poisons = std::mem::take(&mut observed.poisons);
        self.poisons.record(&mut result);
        result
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

const DECK: i32 = 257;
const HAND: i32 = 258;
const POISON: i32 = 268;
const COVERED: i32 = 259;
const DISCARD: i32 = 260;
const SPECIAL: i32 = 261;
const ENHANCE: i32 = 262;
const USING: i32 = 263;

// ActionType wire values, also used by core/replay-codes.ts.
mod action_type {
    pub const MOVE_CARD: i32 = 1;
    pub const SHUFFLE_DECK: i32 = 3;
    pub const UPDATE_USING_CARD: i32 = 206;
}

impl Process {
    fn class_matches<const N: usize>(&self, obj: usize, name: &[u8; N]) -> io::Result<bool> {
        if obj == 0 {
            return Ok(false);
        }
        let class = self.pointer(obj)?;
        if class == 0 {
            return Ok(false);
        }
        let label = self.pointer(class + class::NAME)?;
        Ok(label != 0 && self.read::<N>(label)? == *name)
    }

    fn public_log(&self, fields: usize) -> io::Result<usize> {
        if fields == 0 {
            return Ok(0);
        }
        let ui = self.pointer(fields + manager::UI)?;
        if ui == 0 {
            return Ok(0);
        }
        let panels = self.pointer(ui + ui::PANELS)?;
        if panels == 0 {
            return Ok(0);
        }
        let entries = self.pointer(panels + dict::ENTRIES)?;
        let count = self.int(panels + dict::COUNT)?;
        if entries == 0
            || !(1..=256).contains(&count)
            || count as usize > self.pointer(entries + array::LENGTH)?
        {
            return Ok(0);
        }
        for i in 0..count as usize {
            let panel = self.pointer(entries + array::DATA + entry::SIZE * i + entry::VALUE)?;
            if self.class_matches(panel, b"UIBattleLogPanel\0")?
                && self.pointer(panel + unity::CACHED_PTR)? != 0
            {
                return self.pointer(panel + battle_log::RECORDS);
            }
        }
        Ok(0)
    }

    fn int(&self, a: usize) -> io::Result<i32> {
        Ok(i32::from_le_bytes(self.read(a)?))
    }
    fn flag(&self, a: usize) -> io::Result<u8> {
        Ok(self.read::<1>(a)?[0])
    }

    // Only follow a value pointer after its key matches the requested zone
    // or a card instance already obtained from an allowed source.
    fn lookup(&self, dict: usize, key: i32) -> io::Result<usize> {
        if dict == 0 {
            return Ok(0);
        }
        let entries = self.pointer(dict + dict::ENTRIES)?;
        let count = self.int(dict + dict::COUNT)?;
        if entries == 0 || count == 0 {
            return Ok(0);
        }
        if !(1..=1024).contains(&count) || count as usize > self.pointer(entries + array::LENGTH)? {
            return Err(ErrorKind::InvalidData.into());
        }
        for index in 0..count as usize {
            let entry = entries + array::DATA + index * entry::SIZE;
            if self.int(entry + entry::KEY)? == key && self.int(entry)? >= 0 {
                return self.pointer(entry + entry::VALUE);
            }
        }
        Ok(0)
    }

    fn list(&self, field: usize) -> io::Result<(usize, usize)> {
        let list = self.pointer(field)?;
        if list == 0 {
            return Ok((0, 0));
        }
        let size = self.int(list + list::SIZE)?;
        if size == 0 {
            return Ok((0, 0));
        }
        let array = self.pointer(list + list::ITEMS)?;
        if array == 0
            || !(1..=256).contains(&size)
            || size as usize > self.pointer(array + array::LENGTH)?
        {
            return Err(ErrorKind::InvalidData.into());
        }
        Ok((array + array::DATA, size as usize))
    }
    fn ids(&self, field: usize) -> io::Result<Vec<i32>> {
        let (items, len) = self.list(field)?;
        (0..len)
            .map(|i| self.int(items + i * size_of::<i32>()))
            .collect()
    }
}

fn zone_allowed(key: i32) -> bool {
    matches!(
        key,
        DECK | HAND | COVERED | DISCARD | SPECIAL | ENHANCE | USING
    ) || key == OPPONENT | DISCARD
        || key == OPPONENT | ENHANCE
}

struct Board<'a> {
    p: &'a Process,
    game: usize,
    zones: usize,
    states: usize,
    players: Players,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CardOwner {
    Local,
    Opponent,
    Unknown,
}

struct Players {
    local: i32,
    remote: i32,
}
impl Players {
    fn can_confirm(&self, player: i32, private: i32) -> bool {
        self.owner(player) == CardOwner::Local && (private == 0 || private == self.local)
    }

    fn owner(&self, id: i32) -> CardOwner {
        if id <= 0 || self.local == self.remote {
            CardOwner::Unknown
        } else if id == self.local {
            CardOwner::Local
        } else if self.local > 0 && id == self.remote {
            CardOwner::Opponent
        } else {
            CardOwner::Unknown
        }
    }
}

#[derive(Default)]
struct Observations {
    poisons: Poisons,
    mine: Observation,
    selected: HashSet<i32>,
    transferred: HashSet<i32>,
    owners: HashMap<i32, CardOwner>,
    public: Vec<(i32, KnownCard)>,
}
impl Observations {
    fn shown(&mut self, instance: i32, owner: CardOwner, card: Card, public: bool) {
        // Confirming our own cards does not show them to the other player.
        if !public && owner != CardOwner::Opponent {
            return;
        }
        self.owner(instance, owner);
        // A log entry proves identity, not current location. Live zones are read later.
        self.public.push((
            instance,
            KnownCard {
                card,
                zone: CardZone::Unknown,
                used: None,
            },
        ));
    }

    fn owner(&mut self, id: i32, owner: CardOwner) {
        if owner == CardOwner::Unknown {
            return;
        }
        self.owners
            .entry(id)
            .and_modify(|previous| {
                if *previous != owner {
                    *previous = CardOwner::Unknown
                }
            })
            .or_insert(owner);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct PublicZones {
    counts: Counts,
    hand: i32,
    deck: i32,
    covered: i32,
    discard: i32,
    enhancement: i32,
}

impl PublicZones {
    fn destination(&self, id: i32) -> Option<CardZone> {
        if id == self.hand {
            Some(CardZone::Hand)
        } else if id == self.deck {
            Some(CardZone::Deck)
        } else if id == self.covered {
            Some(CardZone::Covered)
        } else {
            None
        }
    }
}

impl Board<'_> {
    // Expose only the UI count and zone number. Never follow the list at zone::CARDS.
    fn public_counts(&self) -> io::Result<Option<PublicZones>> {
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
        events: &mut Vec<Movement>,
    ) -> io::Result<()> {
        if !self.p.class_matches(payload, b"CardMovePayload\0")? {
            observed.poisons.gap();
            events.push(Movement::Gap);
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
                        observed.poisons.send(id, card, zone);
                    }
                }
                return Ok(());
            }
        }
        if Some(to) == bag {
            for id in self.p.ids(payload + card_move::CARD_IDS)? {
                observed.poisons.remove(id);
            }
            return Ok(());
        }
        if to == z.deck {
            observed.poisons.shuffle();
        }
        if from == z.deck && to != z.hand {
            observed.poisons.lose(CardZone::Deck);
        }
        if from == z.hand && to == z.deck {
            observed.poisons.lose(CardZone::Hand);
        }
        if (from == z.deck && to == z.hand) || from == z.hand {
            // Read only the number of moved cards, never the hidden IDs.
            let list = self.p.pointer(payload + card_move::CARD_IDS)?;
            let count = if list == 0 {
                0
            } else {
                self.p.int(list + list::SIZE)?
            };
            let movement = if from == z.deck {
                Movement::Draw
            } else if to == z.covered {
                Movement::Cover
            } else if z.destination(to).is_none() {
                Movement::LeaveHand
            } else {
                Movement::Gap
            };
            if (1..=256).contains(&count) {
                for _ in 0..count {
                    if !matches!(movement, Movement::Draw) || !observed.poisons.draw() {
                        events.push(movement);
                    }
                }
            } else {
                observed.poisons.gap();
                events.push(Movement::Gap);
            }
        } else if (from == z.discard || from == z.enhancement)
            && self.p.flag(payload + card_move::FACE_UP)? == 1
        {
            if let Some(zone) = z.destination(to) {
                // Only the IDs already face up at the public source can be referenced.
                for id in self.p.ids(payload + card_move::CARD_IDS)? {
                    if !observed.poisons.locate(id, zone) {
                        events.push(Movement::Return(id, zone))
                    }
                }
            }
        } else if z.destination(from).is_some() || z.destination(to).is_some() {
            events.push(Movement::Gap)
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

    fn public_plays(
        &self,
        log: usize,
        history: &History,
        observed: &mut Observations,
        zones: Option<PublicZones>,
        events: &mut Vec<Movement>,
    ) -> io::Result<usize> {
        if history.game == self.game {
            observed.poisons = history.poisons.clone();
        }
        if log == 0 {
            observed.poisons.gap();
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
        let start = if history.game == self.game && history.log == log && history.processed <= count
        {
            history.processed
        } else {
            0
        };
        if start == 0 {
            observed.poisons = Poisons::default();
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
                observed.poisons.gap();
                events.push(Movement::Gap);
                continue;
            }
            let action = self.p.pointer(record + record::ACTION)?;
            if action == 0 {
                observed.poisons.gap();
                events.push(Movement::Gap);
                continue;
            }
            let private = self.p.int(action + action::PRIVATE_FOR)?;
            if private != 0 && self.players.owner(private) != CardOwner::Local {
                if matches!(
                    self.p.int(action + action::KIND)?,
                    action_type::MOVE_CARD | action_type::SHUFFLE_DECK
                ) {
                    observed.poisons.gap();
                }
                events.push(Movement::Gap);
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
                    && self.movement(z, payload, bag, observed, events).is_err()
                {
                    observed.poisons.gap();
                    events.push(Movement::Gap);
                }
                if kind == action_type::SHUFFLE_DECK
                    && self.p.int(action + action::PLAYER)? == opponent
                {
                    observed.poisons.shuffle();
                    events.push(Movement::Reshuffle)
                }
            }
            if private != 0 {
                events.push(Movement::Gap);
                continue;
            }
            if kind != action_type::UPDATE_USING_CARD {
                if kind == action_type::MOVE_CARD
                    && self.p.class_matches(payload, b"CardMovePayload\0")?
                    && self.p.flag(payload + card_move::CHANGE_OWNER)? == 1
                    && self.p.flag(payload + card_move::FACE_UP)? == 1
                {
                    for id in self.p.ids(payload + card_move::CARD_IDS)? {
                        observed.transferred.insert(id);
                        if !observed.poisons.ids().any(|sent| sent == id) {
                            events.push(Movement::Gap);
                        }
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
                observed.poisons.remove(instance);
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

    fn zone(&self, key: i32) -> io::Result<usize> {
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

    fn identity(&self, instance: i32, state: usize) -> io::Result<Option<Card>> {
        let id = self.p.int(state + state::DATA_ID)?;
        if id <= 0 {
            return Ok(None);
        }
        let mut card = Card::new(id as u32);
        if !IDS.contains_key(&card.id) {
            let data = self
                .p
                .lookup(self.p.pointer(self.game + game::CARD_DATA)?, instance)?;
            if data != 0 && self.p.int(data + card_data::ID)? == id {
                let code = self.p.pointer(data + card_data::CODE)?;
                if code != 0 {
                    let len = self.p.int(code + text::LENGTH)?;
                    if (1..=96).contains(&len) {
                        let mut units = Vec::with_capacity(len as usize);
                        for i in 0..len as usize {
                            units.push(u16::from_le_bytes(
                                self.p.read(code + text::CHARS + i * size_of::<u16>())?,
                            ));
                        }
                        let key = String::from_utf16_lossy(&units)
                            .to_ascii_lowercase()
                            .replace('-', "_");
                        if !key.is_empty() {
                            card.key = key
                        }
                    }
                }
            }
        }
        Ok(Some(card))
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
        obs.before_deal = count == 7;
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

    fn read(&self, observed: &mut Observations) -> io::Result<MyCards> {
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

impl GameReader {
    /// Public cards observed since attachment. Missing observations never imply a hidden location.
    pub fn cards(&mut self) -> io::Result<Option<CardSnapshot>> {
        if self.process.exited() {
            return Err(ErrorKind::BrokenPipe.into());
        }
        let game = self.game_zone()?;
        if game == 0 {
            self.history = History::default();
            return Ok(None);
        }
        let zones = self.process.pointer(game + game::CARD_ZONES)?;
        let states = self.process.pointer(game + game::CARD_STATES)?;
        if zones == 0 || states == 0 {
            return Ok(None);
        }
        let player_id = |offset, local: u8| -> io::Result<i32> {
            let view = self.process.pointer(game + offset)?;
            if view == 0 || self.process.flag(view + player::IS_LOCAL)? != local {
                return Ok(0);
            }
            self.process.int(view + player::OWNER)
        };
        let board = Board {
            players: Players {
                local: player_id(game::LOCAL_PLAYER, 1)?,
                remote: player_id(game::OPPONENT_PLAYER, 0)?,
            },
            p: &self.process,
            game,
            zones,
            states,
        };
        if board.zone(HAND)? == 0 {
            self.history = History::default();
            return Ok(None);
        }
        let fields = self.game_fields()?;
        if fields == 0 {
            return Ok(None);
        }
        let log = self.process.public_log(fields)?;
        let mut observed = Observations::default();
        let counts = board.public_counts().ok().flatten();
        let mut events = Vec::new();
        let processed =
            board.public_plays(log, &self.history, &mut observed, counts, &mut events)?;
        let result = board.read(&mut observed);
        if game != self.game_zone()?
            || zones != self.process.pointer(game + game::CARD_ZONES)?
            || states != self.process.pointer(game + game::CARD_STATES)?
        {
            return Ok(None);
        }
        let mut me = result?;
        observed.mine.before_deal &= counts
            .is_some_and(|z| z.counts.deck == 7 && z.counts.hand == 0 && z.counts.covered == 0)
            && me.hand.is_empty()
            && me.discard.is_empty()
            && me.covered.is_empty()
            && me.enhancements.is_empty()
            && observed.public.is_empty()
            && processed == 0;
        if log == 0 || log != self.history.log || processed < self.history.processed {
            events.push(Movement::Gap);
        }
        let mut opponent = self.history.resolve(game, &mut observed);
        self.history.log = log;
        self.history.processed = if counts.is_some() { processed } else { 0 };
        me.initial_deck = self.history.deck.update(observed.mine);
        if let Some(z) = counts.filter(|_| board.public_counts().ok().flatten() == counts) {
            let (hand, deck) = self.history.poisons.infer(
                &mut self.history.inference,
                &self.history.seen,
                z.counts,
                &events,
            );
            opponent.hand = Some(hand);
            opponent.deck = Some(deck);
        } else {
            self.history.inference = Inference::default();
        }
        Ok(Some(CardSnapshot { me, opponent }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    impl History {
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
    fn confirmation_only_for_the_local_viewer() {
        let players = Players {
            local: 1,
            remote: 2,
        };
        assert!(players.can_confirm(1, 0));
        assert!(players.can_confirm(1, 1));
        assert!(!players.can_confirm(2, 0));
        assert!(!players.can_confirm(1, 2));
        assert!(!players.can_confirm(2, 2));
        assert!(!players.can_confirm(0, 0));
    }

    #[test]
    fn shown_cards_survive_closing_the_dialog_without_assuming_hand_location() {
        let mut history = History::default();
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
        let mut history = History::default();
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
        assert_eq!(history.seen[0].0, 3);
        assert_eq!(observed.mine.public, HashSet::from([1, 2]));
        assert!(opponent.slots().special.iter().all(Option::is_none));
    }

    #[test]
    fn pending_plays_require_owner_evidence_and_reset_per_match() {
        let mut history = History::default();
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
        assert!(!history.owners.contains_key(&4));
        assert!(history.pending.is_empty());
    }

    #[test]
    fn transfer_preserves_original_owners_and_unresolved_transfers_wait() {
        let mut history = History::default();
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
        assert_eq!(history.seen[0].0, 2);
        assert_eq!(later.mine.public, HashSet::from([1]));
        assert_eq!(history.pending[0].0, 3);
    }

    #[test]
    fn correction_removes_a_false_positive_from_slots_and_both_predictions() {
        let mut history = History::default();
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
        let (hand, deck) = history.inference.observe(&history.seen, counts, &[]);
        assert_eq!((hand.possible.len(), deck.possible.len()), (1, 1));
        let mut correction = Observations::default();
        correction.selected.insert(5);
        let opponent = history.resolve(1, &mut correction);
        assert_eq!(opponent.slots(), OpponentSlots::default());
        assert!(correction.mine.public.contains(&5));
        let (hand, deck) = history.inference.observe(&history.seen, counts, &[]);
        assert!(hand.possible.is_empty() && deck.possible.is_empty());
        assert_eq!((hand.unknown_min, deck.unknown_min), (2, 5));
        assert!(history.update(1, vec![(5, play)]).revealed.is_empty());
    }

    #[test]
    fn allow_only_public_opponent_zones() {
        for kind in DECK..=USING {
            assert_eq!(
                zone_allowed(OPPONENT | kind),
                matches!(kind, DISCARD | ENHANCE)
            );
        }
    }
    #[test]
    fn remembers_instances_without_guessing_locations() {
        let mut h = History::default();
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
        let mut history = History::default();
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
}
