//! Read board counters, local cards and public card observations on Windows x64.
#[cfg(not(all(windows, target_arch = "x86_64")))]
compile_error!("furu-insight requires Windows x64");

mod cards;
mod catalog;
mod deck;
pub use deck::{CardVisibility, DeckStatus, InitialDeck, NormalCard, SpecialCard, SpecialStatus};
mod inference;
pub use inference::{DeckPossibilities, HandPossibilities};
mod mechanics;
mod process;
mod reader;
mod tracking;
pub use cards::{Card, CardSnapshot, CardZone, KnownCard, MyCards, OpponentCards, OpponentSlots};

use process::Process;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, Error, ErrorKind};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub distance: i32,
    pub my_aura: i32,
    pub my_life: i32,
    pub opponent_aura: i32,
    pub opponent_life: i32,
}

pub struct GameReader {
    process: Process,
    tracker: tracking::MatchTracker,
}

fn check_hash(path: &Path, expected: &str) -> io::Result<()> {
    let mut hash = Sha256::new();
    io::copy(&mut File::open(path)?, &mut hash)?;
    if format!("{:X}", hash.finalize()) != expected {
        return Err(Error::new(
            ErrorKind::Unsupported,
            "지원하지 않는 게임 버전입니다.",
        ));
    }
    Ok(())
}

mod offset;
use offset::{array, class, dict, entry, game, manager, token, unity, GAME_MANAGER_CLASS};

const LIFE: i32 = 513;
const AURA: i32 = 514;
const DISTANCE: i32 = 517;
const OPPONENT: i32 = 1 << 30;
const KEYS: [i32; 5] = [DISTANCE, AURA, LIFE, AURA | OPPONENT, LIFE | OPPONENT];

impl GameReader {
    pub fn pid(&self) -> u32 {
        self.process.pid
    }

    pub fn attach() -> io::Result<Self> {
        let process = Process::open()?;
        check_hash(
            &process.path,
            "81252AC3E0CB1DD0FFAD66607B7B7023BD7AE8867A96E1D0FDF96DB1CF2B104C",
        )?;
        let metadata = process
            .path
            .with_file_name("furuyoni_digital_Data")
            .join("il2cpp_data/Metadata/global-metadata.dat");
        check_hash(
            &metadata,
            "673EF518B4AC8C3928C6FEFB1A6EC0977B86A2A042DD16A8D9DED61773F29C57",
        )?;
        Ok(Self {
            process,
            tracker: Default::default(),
        })
    }

    fn game_fields(&self) -> io::Result<usize> {
        let p = &self.process;
        let class = p.pointer(p.base + GAME_MANAGER_CLASS)?;
        // Before IL2CPP initializes the class, the slot holds an odd metadata token.
        if class == 0 || class & 1 != 0 {
            return Ok(0);
        }
        p.pointer(class + class::STATIC_FIELDS)
    }

    fn game_zone(&self) -> io::Result<usize> {
        let fields = self.game_fields()?;
        if fields == 0 {
            return Ok(0);
        }
        self.process.pointer(fields + manager::GAME_ZONE)
    }

    /// Returns None while waiting for a complete board, and BrokenPipe on game exit.
    pub fn snapshot(&self) -> io::Result<Option<Snapshot>> {
        if self.process.exited() {
            return Err(ErrorKind::BrokenPipe.into());
        }
        let zone = self.game_zone()?;
        if zone == 0 {
            return Ok(None);
        }
        let result = self.read_board(zone);
        if zone != self.game_zone()? {
            return Ok(None);
        }
        result
    }

    fn read_board(&self, zone: usize) -> io::Result<Option<Snapshot>> {
        let p = &self.process;
        let dict = p.pointer(zone + game::TOKEN_ZONES)?;
        if dict == 0 {
            return Ok(None);
        }
        // Dictionary<int, TokenZoneView>: entries array, used slots and version.
        let header = p.read::<{ dict::HEADER_SIZE }>(dict + dict::ENTRIES)?;
        let entries = usize::from_le_bytes(header[..size_of::<usize>()].try_into().unwrap());
        let count = i32::from_le_bytes(
            header[dict::COUNT_INDEX..dict::COUNT_INDEX + size_of::<i32>()]
                .try_into()
                .unwrap(),
        );
        if entries == 0 || count == 0 {
            return Ok(None);
        }
        if !(1..=128).contains(&count) || count as usize > p.pointer(entries + array::LENGTH)? {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "영역 목록을 확인할 수 없습니다.",
            ));
        }
        let mut values = [None; 5];
        for index in 0..count as usize {
            let entry = p.read::<{ entry::SIZE }>(entries + array::DATA + index * entry::SIZE)?;
            let key = i32::from_le_bytes(
                entry[entry::KEY..entry::KEY + size_of::<i32>()]
                    .try_into()
                    .unwrap(),
            );
            let Some(slot) = KEYS.iter().position(|&k| k == key) else {
                continue;
            };
            let view = usize::from_le_bytes(
                entry[entry::VALUE..entry::VALUE + size_of::<usize>()]
                    .try_into()
                    .unwrap(),
            );
            if view == 0 {
                continue;
            }
            // Unity clears m_CachedPtr when the scene destroys the component.
            if p.pointer(view + unity::CACHED_PTR)? == 0 {
                return Ok(None);
            }
            let data = p.read::<{ token::SIZE }>(view + token::LOCAL)?;
            values[slot] = counter(key, data);
        }
        if header != p.read::<{ dict::HEADER_SIZE }>(dict + dict::ENTRIES)?
            || dict != p.pointer(zone + game::TOKEN_ZONES)?
        {
            return Ok(None);
        }
        let [Some(distance), Some(my_aura), Some(my_life), Some(opponent_aura), Some(opponent_life)] =
            values
        else {
            return Ok(None);
        };
        Ok(Some(Snapshot {
            distance,
            my_aura,
            my_life,
            opponent_aura,
            opponent_life,
        }))
    }
}

fn counter(key: i32, data: [u8; token::SIZE]) -> Option<i32> {
    let local_or_global = data[0];
    let kind = i32::from_le_bytes(
        data[token::KIND_INDEX..token::KIND_INDEX + size_of::<i32>()]
            .try_into()
            .unwrap(),
    );
    let value = i32::from_le_bytes(data[token::VALUE_INDEX..token::SIZE].try_into().unwrap());
    let expected_local = u8::from(key & OPPONENT == 0);
    (local_or_global == expected_local && kind == key & !OPPONENT && value >= 0).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_side_and_zone_even_for_zero_values() {
        // Pin the fixture to the supported build independently of the reader layout.
        let mut data = [0; 12];
        data[4..8].copy_from_slice(&AURA.to_le_bytes());
        assert_eq!(counter(AURA | OPPONENT, data), Some(0));
        assert_eq!(counter(AURA, data), None);
        assert_eq!(counter(LIFE | OPPONENT, data), None);
        data[0] = 1;
        data[8] = 4;
        assert_eq!(counter(AURA, data), Some(4));
    }
}
