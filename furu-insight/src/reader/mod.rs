//! Translate the supported game's views and log into observations.
mod board;
mod identity;
mod log;
use crate::inference::Counts;
use crate::offset::{
    array, battle_log, class, dict, entry, game, list, manager, player, ui, unity,
};
use crate::tracking::observation::{CardOwner, Frame, LogCursor, Observations};
use crate::{process::Process, CardSnapshot, CardZone, GameReader, OPPONENT};
use std::io::{self, ErrorKind};

const DECK: i32 = 257;
const HAND: i32 = 258;
const POISON: i32 = 268;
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

impl GameReader {
    /// Public cards observed since attachment. Missing observations never imply a hidden location.
    pub fn cards(&mut self) -> io::Result<Option<CardSnapshot>> {
        if self.process.exited() {
            return Err(ErrorKind::BrokenPipe.into());
        }
        let game = self.game_zone()?;
        if game == 0 {
            self.history = Default::default();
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
            self.history = Default::default();
            return Ok(None);
        }
        let fields = self.game_fields()?;
        if fields == 0 {
            return Ok(None);
        }
        let log = self.process.public_log(fields)?;
        let mut observed = Observations::default();
        let counts = board.public_counts().ok().flatten();

        let processed = board.public_plays(log, self.history.cursor(), &mut observed, counts)?;
        let result = board.read(&mut observed);
        let stable_counts = counts.filter(|_| board.public_counts().ok().flatten() == counts);
        if game != self.game_zone()?
            || zones != self.process.pointer(game + game::CARD_ZONES)?
            || states != self.process.pointer(game + game::CARD_STATES)?
        {
            return Ok(None);
        }

        let me = result?;
        Ok(Some(self.history.observe(Frame {
            cursor: LogCursor {
                game,
                log,
                processed: if counts.is_some() { processed } else { 0 },
            },
            observed,
            me,
            counts: stable_counts.map(|zones| zones.counts),
        })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn allow_only_public_opponent_zones() {
        for kind in DECK..=USING {
            assert_eq!(
                zone_allowed(OPPONENT | kind),
                matches!(kind, DISCARD | ENHANCE)
            );
        }
    }
}
