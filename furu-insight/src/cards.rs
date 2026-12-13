use crate::{process::Process, GameReader, OPPONENT};
use std::{
    collections::HashMap,
    io::{self, ErrorKind},
    sync::LazyLock,
};

static IDS: LazyLock<HashMap<u32, String>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../data/card-ids.json")).unwrap());
static NAMES: LazyLock<HashMap<String, Vec<String>>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../data/card-names.json")).unwrap());

#[derive(Debug, Clone, PartialEq, Eq)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardSnapshot {
    pub me: MyCards,
    pub opponent: OpponentCards,
}

#[derive(Default)]
pub(crate) struct History {
    game: usize,
    seen: Vec<(i32, KnownCard)>,
    log: usize,
    processed: usize,
}
impl History {
    fn update(&mut self, game: usize, visible: Vec<(i32, KnownCard)>) -> OpponentCards {
        if self.game != game {
            self.seen.clear();
            self.game = game;
        }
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
        }
    }
}

const DECK: i32 = 257;
const HAND: i32 = 258;
const COVERED: i32 = 259;
const DISCARD: i32 = 260;
const SPECIAL: i32 = 261;
const ENHANCE: i32 = 262;
const USING: i32 = 263;

impl Process {
    fn class_matches<const N: usize>(&self, obj: usize, name: &[u8; N]) -> io::Result<bool> {
        if obj == 0 {
            return Ok(false);
        }
        let class = self.pointer(obj)?;
        if class == 0 {
            return Ok(false);
        }
        let label = self.pointer(class + 16)?;
        Ok(label != 0 && self.read::<N>(label)? == *name)
    }

    fn public_log(&self, fields: usize) -> io::Result<usize> {
        if fields == 0 {
            return Ok(0);
        }
        let ui = self.pointer(fields + 24)?;
        if ui == 0 {
            return Ok(0);
        }
        let panels = self.pointer(ui + 16)?;
        if panels == 0 {
            return Ok(0);
        }
        let entries = self.pointer(panels + 24)?;
        let count = self.int(panels + 32)?;
        if entries == 0
            || !(1..=256).contains(&count)
            || count as usize > self.pointer(entries + 24)?
        {
            return Ok(0);
        }
        for i in 0..count as usize {
            let panel = self.pointer(entries + 32 + 24 * i + 16)?;
            if self.class_matches(panel, b"UIBattleLogPanel\0")? && self.pointer(panel + 16)? != 0 {
                return self.pointer(panel + 112);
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
        let entries = self.pointer(dict + 24)?;
        let count = self.int(dict + 32)?;
        if entries == 0 || count == 0 {
            return Ok(0);
        }
        if !(1..=1024).contains(&count) || count as usize > self.pointer(entries + 24)? {
            return Err(ErrorKind::InvalidData.into());
        }
        for index in 0..count as usize {
            let entry = entries + 32 + index * 24;
            if self.int(entry + 8)? == key && self.int(entry)? >= 0 {
                return self.pointer(entry + 16);
            }
        }
        Ok(0)
    }

    fn list(&self, field: usize) -> io::Result<(usize, usize)> {
        let list = self.pointer(field)?;
        if list == 0 {
            return Ok((0, 0));
        }
        let size = self.int(list + 24)?;
        if size == 0 {
            return Ok((0, 0));
        }
        let array = self.pointer(list + 16)?;
        if array == 0 || !(1..=256).contains(&size) || size as usize > self.pointer(array + 24)? {
            return Err(ErrorKind::InvalidData.into());
        }
        Ok((array + 32, size as usize))
    }
    fn ids(&self, field: usize) -> io::Result<Vec<i32>> {
        let (items, len) = self.list(field)?;
        (0..len).map(|i| self.int(items + i * 4)).collect()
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
}

impl Board<'_> {
    // Only confirmed public plays in the battle UI log. Never resolve a
    // historical instance against its current (potentially private) state.
    fn public_plays(
        &self,
        log: usize,
        history: &History,
        visible: &mut Vec<(i32, KnownCard)>,
    ) -> io::Result<usize> {
        if log == 0 {
            return Ok(0);
        }
        let remote = self.p.pointer(self.game + 32)?;
        if remote == 0 || self.p.flag(remote + 32)? != 0 {
            return Ok(0);
        }
        let opponent = self.p.int(remote + 132)?;
        let records = self.p.pointer(log + 16)?;
        let count = self.p.int(log + 24)?;
        if opponent <= 0
            || records == 0
            || !(1..=32768).contains(&count)
            || count as usize > self.p.pointer(records + 24)?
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
        for i in start..count {
            let record = self.p.pointer(records + 32 + i * 8)?;
            if record == 0 {
                continue;
            }
            let action = self.p.pointer(record + 32)?;
            if action == 0 || self.p.int(action + 36)? != 0 || self.p.int(action + 20)? != 206 {
                continue;
            }
            let payload = self.p.pointer(action + 40)?;
            if !self.p.class_matches(payload, b"CardPayload\0")?
                || self.p.int(payload + 64)? != opponent
                || self.p.int(payload + 20)? != 0
            {
                continue;
            }
            let instance = self.p.int(payload + 16)?;
            let id = self.p.int(payload + 24)?;
            if instance > 0 && id > 0 {
                visible.push((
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
            || self.p.pointer(view + 16)? == 0
            || self.p.flag(view + 32)? != u8::from(key & OPPONENT == 0)
            || self.p.int(view + 44)? != key & !OPPONENT
        {
            return Ok(0);
        }
        Ok(view)
    }

    fn identity(&self, instance: i32, state: usize) -> io::Result<Option<Card>> {
        let id = self.p.int(state + 28)?;
        if id <= 0 {
            return Ok(None);
        }
        let mut card = Card::new(id as u32);
        if !IDS.contains_key(&card.id) {
            let data = self.p.lookup(self.p.pointer(self.game + 72)?, instance)?;
            if data != 0 && self.p.int(data + 16)? == id {
                let code = self.p.pointer(data + 24)?;
                if code != 0 {
                    let len = self.p.int(code + 16)?;
                    if (1..=96).contains(&len) {
                        let mut units = Vec::with_capacity(len as usize);
                        for i in 0..len as usize {
                            units.push(u16::from_le_bytes(self.p.read(code + 20 + i * 2)?));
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

    fn read_deck(&self, me: &mut MyCards) -> io::Result<()> {
        let deck = self.zone(DECK)?;
        if deck == 0 {
            return Ok(());
        }
        let count = self.p.int(deck + 36)?;
        if !(0..=256).contains(&count) {
            return Err(ErrorKind::InvalidData.into());
        }
        let player = self.p.pointer(self.game + 24)?;
        if player == 0 || self.p.flag(player + 32)? != 1 {
            me.unknown_deck_count = count as usize;
            return Ok(());
        }
        let owner = self.p.int(player + 132)?;
        let zone_id = self.p.int(deck + 40)?;
        // The selection list contains local instance IDs. Never walk the draw pile.
        for instance in self.p.ids(self.game + 96)? {
            let state = self.p.lookup(self.states, instance)?;
            if state != 0
                && owner > 0
                && self.p.int(state + 20)? == owner
                && self.p.int(state + 24)? == zone_id
            {
                if let Some(card) = self.identity(instance, state)? {
                    me.deck.push(card)
                }
            }
        }
        if me.deck.len() > count as usize {
            me.deck.clear()
        }
        me.deck.sort_by_key(|c| c.id);
        me.unknown_deck_count = count as usize - me.deck.len();
        Ok(())
    }

    fn read_playing(&self, visible: &mut Vec<(i32, KnownCard)>) -> io::Result<()> {
        let view = self.zone(USING)?;
        if view == 0 {
            return Ok(());
        }
        let (items, len) = self.p.list(view + 72)?;
        for i in 0..len {
            let item = self.p.pointer(items + i * 8)?;
            if item == 0 || self.p.flag(item + 176)? != 0 || self.p.flag(item + 177)? != 0 {
                continue;
            }
            let face = self.p.pointer(item + 64)?;
            if face == 0 || self.p.flag(face + 68)? != 1 {
                continue;
            }
            let declaration = self.p.pointer(item + 192)?;
            if declaration != 0 && self.p.int(declaration + 20)? != 0 {
                continue;
            }
            // Only use the rendered front. A declaration can have a separate proxy.
            let id = self.p.int(face + 64)?;
            let instance = self.p.int(item + 168)?;
            if id > 0 && instance > 0 && self.p.flag(face + 68)? == 1 {
                visible.push((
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

    fn read(&self) -> io::Result<(MyCards, Vec<(i32, KnownCard)>)> {
        let mut me = MyCards::default();
        let mut visible = vec![];
        self.read_deck(&mut me)?;
        self.read_playing(&mut visible)?;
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
            let zone_id = self.p.int(view + 40)?;
            for instance in self.p.ids(view + 48)? {
                let state = self.p.lookup(self.states, instance)?;
                if state == 0 || self.p.int(state + 24)? != zone_id {
                    continue;
                }
                let Some(card) = self.identity(instance, state)? else {
                    continue;
                };
                match key {
                    HAND => me.hand.push(card),
                    COVERED => me.covered.push(card),
                    DISCARD => me.discard.push(card),
                    ENHANCE => me.enhancements.push(card),
                    SPECIAL => me.specials.push(KnownCard {
                        card,
                        zone: CardZone::Special,
                        used: match self.p.int(state + 44)? {
                            0 => Some(false),
                            2 => Some(true),
                            _ => None,
                        },
                    }),
                    _ => {
                        let zone = if key == OPPONENT | DISCARD {
                            CardZone::Discard
                        } else {
                            CardZone::Enhancement
                        };
                        visible.push((
                            instance,
                            KnownCard {
                                card,
                                zone,
                                used: None,
                            },
                        ));
                    }
                }
            }
        }
        Ok((me, visible))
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
        let zones = self.process.pointer(game + 40)?;
        let states = self.process.pointer(game + 80)?;
        if zones == 0 || states == 0 {
            return Ok(None);
        }
        let board = Board {
            p: &self.process,
            game,
            zones,
            states,
        };
        if board.zone(HAND)? == 0 {
            self.history = History::default();
            return Ok(None);
        }
        let log = self.process.public_log(self.game_fields()?)?;
        let mut revealed = Vec::new();
        let processed = board.public_plays(log, &self.history, &mut revealed)?;
        let result = board.read();
        if game != self.game_zone()?
            || zones != self.process.pointer(game + 40)?
            || states != self.process.pointer(game + 80)?
        {
            return Ok(None);
        }
        let (me, visible) = result?;
        revealed.extend(visible);
        self.history.log = log;
        self.history.processed = processed;
        Ok(Some(CardSnapshot {
            me,
            opponent: self.history.update(game, revealed),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
}
