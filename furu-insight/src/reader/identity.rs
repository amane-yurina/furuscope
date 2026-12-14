use super::Board;
use crate::offset::{card_data, game, state, text};
use crate::Card;
use std::io;
impl Board<'_> {
    pub(super) fn identity(&self, instance: i32, state: usize) -> io::Result<Option<Card>> {
        let id = self.p.int(state + state::DATA_ID)?;
        if id <= 0 {
            return Ok(None);
        }
        let mut card = Card::new(id as u32);
        if !card.has_catalog_id() {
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
}
