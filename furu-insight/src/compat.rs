//! Offline Windows x64 IL2CPP v31 layout verification for unlisted game builds.
use crate::offset;
use std::io::{self, ErrorKind};
use std::path::Path;
use std::sync::Mutex;

struct Layout {
    name: &'static str,
    module: &'static str,
    // Field name, IL2CPP type tag, expected byte offset.
    fields: &'static [(&'static str, u8, usize)],
}

macro_rules! layout {
    ($name:literal, $module:ident, $($key:ident => ($field:literal, $tag:literal),)+) => {
        Layout {
            name: $name,
            module: stringify!($module),
            fields: &[$(($field, $tag, offset::$module::$key),)+],
        }
    };
}

// Boolean=2, Int32=8, String=14, Class=18, GenericInst=21, IntPtr=24, SZArray=29.
const LAYOUTS: &[Layout] = &[
    layout!("FuruyoniUI.BattleScene.GameManager", manager,
        UI => ("UIManager", 18),
        GAME_ZONE => ("GameZone", 18),
    ),
    layout!("FuruyoniUI.BattleScene.GameZoneManager", game,
        LOCAL_PLAYER => ("_localPlayer", 18),
        OPPONENT_PLAYER => ("_remotePlayer", 18),
        CARD_ZONES => ("_cardZones", 21),
        TOKEN_ZONES => ("_tokenZones", 21),
        CARD_DATA => ("_cardIdData", 21),
        CARD_STATES => ("_cardStateDict", 21),
        SELECTED_CARDS => ("_selectedCardDataIds", 21),
    ),
    layout!("FuruyoniUI.BattleScene.UI.PlayerView", player,
        IS_LOCAL => ("IsLocal", 2),
        OWNER => ("Owner", 8),
    ),
    layout!("Nekonabe.Framework.UI.UIManager", ui,
        PANELS => ("_panels", 21),
    ),
    layout!("FuruyoniUI.BattleScene.Panel.UIBattleLogPanel", battle_log,
        RECORDS => ("_logList", 21),
    ),
    layout!("Furuyoni.Core.ReplayRecord", record,
        ACTION => ("Action", 18),
    ),
    layout!("Furuyoni.Core.ActionMessage", action,
        PLAYER => ("PlayerId", 8),
        KIND => ("ActionType", 8),
        PRIVATE_FOR => ("PrivateRecordForPlayer", 8),
        PAYLOAD => ("Payload", 18),
    ),
    layout!("Furuyoni.Core.CardMovePayload", card_move,
        FROM => ("OriginZoneId", 8),
        TO => ("TargetZoneId", 8),
        CARD_IDS => ("CardIds", 21),
        FACE_UP => ("FrontBeforeMove", 2),
        CHANGE_OWNER => ("IsChangeOwner", 2),
    ),
    layout!("Furuyoni.Core.CardPayload", play,
        INSTANCE => ("CardId", 8),
        PROXY => ("ProxyCardId", 8),
        DATA_ID => ("CardDataId", 8),
    ),
    layout!("Furuyoni.Core.ShowCardPayload", show,
        INSTANCE => ("CardId", 8),
    ),
    layout!("Furuyoni.Core.RequestConfirmCardsPayload", confirm,
        CARD_IDS => ("CardIds", 29),
    ),
    layout!("FuruyoniUI.BattleScene.CardZone.CardZoneView", zone,
        IS_LOCAL => ("IsLocalOrGlobal", 2),
        COUNT => ("Count", 8),
        ID => ("ZoneId", 8),
        KIND => ("ZoneType", 8),
        CARDS => ("_cards", 21),
    ),
    layout!("Furuyoni.Core.CardStateMessage", state,
        INSTANCE => ("ID", 8),
        OWNER => ("OwnerId", 8),
        ZONE => ("Zone", 8),
        DATA_ID => ("CardTextId", 8),
        STATUS => ("Status", 8),
    ),
    layout!("FuruyoniUI.UICardData", card_data,
        ID => ("Id", 8),
        CODE => ("CardNumber", 14),
    ),
    layout!("FuruyoniUI.BattleScene.CardZone.UsingCardView", using_view,
        ITEMS => ("_cardItems", 21),
    ),
    layout!("FuruyoniUI.BattleScene.GameItem.UsingCardItem", using_item,
        FACE => ("cardBase", 18),
        INSTANCE => ("networkId", 8),
        IS_EFFECT => ("isEffect", 2),
        OWNER => ("OwnerId", 8),
        DECLARATION => ("DeclareState", 18),
    ),
    layout!("FuruyoniUI.BattleScene.GameItem.CardBase", face,
        DATA_ID => ("_cardDataId", 8),
        FACE_UP => ("_front", 2),
    ),
    layout!("FuruyoniUI.BattleScene.TokenZone.TokenZoneView", token,
        LOCAL => ("IsLocalOrGlobal", 2),
        KIND => ("ZoneType", 8),
        VALUE => ("Value", 8),
    ),
    layout!("UnityEngine.Object", unity,
        CACHED_PTR => ("m_CachedPtr", 24),
    ),
];

#[derive(Clone, Copy)]
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn word(self, i: usize) -> Option<usize> {
        Some(u16::from_le_bytes(self.0.get(i..i + 2)?.try_into().ok()?) as usize)
    }
    fn dword(self, i: usize) -> Option<usize> {
        Some(u32::from_le_bytes(self.0.get(i..i + 4)?.try_into().ok()?) as usize)
    }
    fn address(self, i: usize) -> Option<usize> {
        Some(usize::from_le_bytes(self.0.get(i..i + 8)?.try_into().ok()?))
    }
    fn table(self, header: usize, stride: usize) -> Option<Self> {
        let start = self.dword(header)?;
        let size = self.dword(header + 4)?;
        if size == 0 || size % stride != 0 {
            return None;
        }
        Some(Self(self.0.get(start..start + size)?))
    }
    fn name(self, index: usize) -> Option<&'a str> {
        let tail = self.0.get(index..)?;
        let end = tail.iter().take(4096).position(|&b| b == 0)?;
        std::str::from_utf8(&tail[..end]).ok()
    }
}

struct Section {
    start: usize,
    size: usize,
    rva: usize,
    writable: bool,
}

struct Image<'a> {
    data: Bytes<'a>,
    base: usize,
    sections: Vec<Section>,
}

impl<'a> Image<'a> {
    fn parse(data: Bytes<'a>) -> Option<Self> {
        let pe = data.dword(60)?;
        let optional = pe + 24;
        if data.word(0)? != 0x5a4d
            || data.dword(pe)? != 0x4550
            || data.word(pe + 4)? != 0x8664
            || data.word(optional)? != 0x20b
        {
            return None;
        }
        let base = data.address(optional + 24)?;
        let mut sections = Vec::new();
        let count = data.word(pe + 6)?;
        if count > 96 {
            return None;
        }
        for i in 0..count {
            let s = optional + data.word(pe + 20)? + 40 * i;
            let flags = data.dword(s + 36)?;
            if flags & 0x40 == 0 || flags & 0x20000000 != 0 {
                continue;
            }
            let start = data.dword(s + 20)?;
            let size = data.dword(s + 16)?.min(data.dword(s + 8)?);
            data.0.get(start..start + size)?;
            sections.push(Section {
                start,
                size,
                rva: data.dword(s + 12)?,
                writable: flags & 0x80000000 != 0,
            });
        }
        Some(Self {
            data,
            base,
            sections,
        })
    }

    fn pointer(&self, at: usize, size: usize) -> Option<usize> {
        let rva = self.data.address(at)?.checked_sub(self.base)?;
        let end = rva.checked_add(size)?;
        let s = self
            .sections
            .iter()
            .find(|s| rva >= s.rva && end <= s.rva + s.size)?;
        Some(s.start + rva - s.rva)
    }

    // The registration has two adjacent count/pointer pairs with the same
    // count. The encoded TypeInfo slot is in writable data and must be unique.
    fn unique(&self, value: usize, writable: bool) -> Option<(usize, usize)> {
        let mut found = None;
        for s in self.sections.iter().filter(|s| s.writable == writable) {
            let section = &self.data.0[s.start..s.start + s.size];
            for (i, chunk) in section.chunks_exact(8).enumerate() {
                if chunk != value.to_le_bytes() {
                    continue;
                }
                let j = 8 * i;
                if !writable
                    && (j < 32 || j + 32 > s.size || Bytes(section).address(j + 16)? != value)
                {
                    continue;
                }
                if found.is_some() {
                    return None;
                }
                found = Some((s.start + j, s.rva + j));
            }
        }
        found
    }
}

#[derive(serde::Serialize)]
pub struct Inspection {
    pub rva: usize,
    pub fields: usize,
    pub changes: Vec<String>,
}

pub fn inspect_game(dll: &[u8], metadata: &[u8]) -> Option<Inspection> {
    let m = Bytes(metadata);
    if m.dword(0)? != 0xfab11baf || m.dword(4)? != 31 {
        return None;
    }
    let strings = m.table(24, 1)?;
    let fields = m.table(96, 12)?;
    let types = m.table(160, 88)?;
    let count = types.0.len() / 88;
    let image = Image::parse(Bytes(dll))?;
    let (reg, _) = image.unique(count, false)?;
    let offsets = image.pointer(reg + 8, count * 8)?;
    let type_count = image.data.dword(reg - 32)?;
    let type_table = image.pointer(reg - 24, type_count * 8)?;
    let mut seen = [false; LAYOUTS.len()];
    let mut result = Inspection {
        rva: 0,
        fields: 0,
        changes: Vec::new(),
    };
    for (index, raw) in types.0.chunks_exact(88).enumerate() {
        let t = Bytes(raw);
        let name = strings.name(t.dword(0)?)?;
        let namespace = strings.name(t.dword(4)?)?;
        let Some(pos) = LAYOUTS
            .iter()
            .position(|l| l.name.rsplit_once('.') == Some((namespace, name)))
        else {
            continue;
        };
        if seen[pos] {
            return None;
        }
        seen[pos] = true;
        let layout = &LAYOUTS[pos];
        let is_static = layout.module == "manager";
        if is_static {
            let byval = t.dword(8)?;
            if byval >= type_count || byval >= 0x10000000 {
                return None;
            }
            result.rva = image.unique(0x20000001 + 2 * byval, true)?.1;
        }
        let first = t.dword(32)?;
        let n = t.word(68)?;
        let table = image.pointer(offsets + 8 * index, 4 * n)?;
        let mut matched = vec![false; layout.fields.len()];
        for j in 0..n {
            let f = 12 * (first + j);
            let raw_name = strings.name(fields.dword(f)?)?;
            let field = raw_name
                .strip_prefix('<')
                .and_then(|v| v.strip_suffix(">k__BackingField"))
                .unwrap_or(raw_name);
            let Some(k) = layout.fields.iter().position(|v| v.0 == field) else {
                continue;
            };
            if matched[k] {
                return None;
            }
            matched[k] = true;
            let (_, tag, expected) = layout.fields[k];
            let type_index = fields.dword(f + 4)?;
            if type_index >= type_count {
                return None;
            }
            let info = image.pointer(type_table + 8 * type_index, 12)?;
            let flags = image.data.dword(info + 8)?;
            if (flags >> 16) as u8 != tag || (flags & 16 != 0) != is_static {
                return None;
            }
            let actual = image.data.dword(table + 4 * j)?;
            if actual != expected {
                result
                    .changes
                    .push(format!("{}.{field}: {expected} -> {actual}", layout.name));
            }
            result.fields += 1;
        }
        if matched.contains(&false) {
            return None;
        }
    }
    (result.rva != 0 && !seen.contains(&false)).then_some(result)
}

#[derive(Default)]
struct Resolver {
    last: Option<([String; 2], Option<usize>)>,
}

impl Resolver {
    fn resolve(
        &mut self,
        hashes: [String; 2],
        inspect: impl FnOnce() -> io::Result<Option<Inspection>>,
    ) -> io::Result<usize> {
        if let Some(build) = offset::BUILDS
            .iter()
            .find(|b| b.assembly == hashes[0] && b.metadata == hashes[1])
        {
            return Ok(build.game_manager_class);
        }
        let unsupported =
            || io::Error::new(ErrorKind::Unsupported, "지원하지 않는 게임 버전입니다.");
        if let Some((key, result)) = &self.last {
            if key == &hashes {
                return result.ok_or_else(unsupported);
            }
        }
        let rva = inspect()?
            .filter(|report| report.changes.is_empty())
            .map(|report| report.rva);
        self.last = Some((hashes, rva));
        rva.ok_or_else(unsupported)
    }
}

pub(crate) fn resolve(dll: &Path, metadata: &Path) -> io::Result<usize> {
    static CACHE: Mutex<Resolver> = Mutex::new(Resolver { last: None });
    let hashes = [crate::file_hash(dll)?, crate::file_hash(metadata)?];
    CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .resolve(hashes, || {
            Ok(inspect_game(
                &std::fs::read(dll)?,
                &std::fs::read(metadata)?,
            ))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_pairs_skip_inspection_and_unknown_pairs_cache_the_result() {
        let mut resolver = Resolver::default();
        for b in offset::BUILDS {
            assert_eq!(
                resolver
                    .resolve([b.assembly.into(), b.metadata.into()], || panic!())
                    .unwrap(),
                b.game_manager_class
            );
        }
        let key = [offset::BUILDS[0].assembly.into(), "new".into()];
        let report = || Inspection {
            rva: 123,
            fields: 52,
            changes: vec![],
        };
        assert_eq!(
            resolver
                .resolve(key.clone(), || Ok(Some(report())))
                .unwrap(),
            123
        );
        assert_eq!(resolver.resolve(key, || panic!()).unwrap(), 123);
        let bad = ["unknown".into(), "new".into()];
        assert_eq!(
            resolver
                .resolve(bad.clone(), || Ok(None))
                .unwrap_err()
                .kind(),
            ErrorKind::Unsupported
        );
        assert_eq!(
            resolver.resolve(bad, || panic!()).unwrap_err().kind(),
            ErrorKind::Unsupported
        );
        let changed = Inspection {
            changes: vec!["moved".into()],
            ..report()
        };
        assert_eq!(
            resolver
                .resolve(["different".into(), "new".into()], || Ok(Some(changed)))
                .unwrap_err()
                .kind(),
            ErrorKind::Unsupported
        );
    }

    #[test]
    fn malformed_files_are_unsupported() {
        assert!(inspect_game(&[], &[]).is_none());
        let mut header = [0u8; 256];
        header[..4].copy_from_slice(&0xfab11bafu32.to_le_bytes());
        for version in [31u32, 32] {
            header[4..8].copy_from_slice(&version.to_le_bytes());
            assert!(inspect_game(&[], &header).is_none());
        }
    }

    #[test]
    #[ignore = "requires FURUYONI_GAME_DIR"]
    fn local_game_fallback() {
        let root = std::path::PathBuf::from(std::env::var_os("FURUYONI_GAME_DIR").unwrap());
        let mut dll = std::fs::read(root.join("GameAssembly.dll")).unwrap();
        let meta = std::fs::read(
            root.join("furuyoni_digital_Data/il2cpp_data/Metadata/global-metadata.dat"),
        )
        .unwrap();
        let mut resolver = Resolver::default();
        let rva = resolver
            .resolve(["unlisted".into(), "pair".into()], || {
                Ok(inspect_game(&dll, &meta))
            })
            .unwrap();
        let image = Image::parse(Bytes(&dll)).unwrap();
        let s = image
            .sections
            .iter()
            .find(|s| rva >= s.rva && rva + 16 <= s.rva + s.size)
            .unwrap();
        let slot = s.start + rva - s.rva;
        dll.copy_within(slot..slot + 8, slot + 8);
        assert!(inspect_game(&dll, &meta).is_none());
    }
}
