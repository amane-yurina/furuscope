//! Windows x64, Unity 2022.3.62f2, IL2CPP metadata v31.
//! All offsets are in bytes from the named object, except the module RVA.
//! Keep these layouts in sync with both hashes checked by GameReader::attach.
//! For a new build, verify each type independently before updating the hashes.
//! Equal offsets in different payload types need not change together.

// Each GameAssembly.dll and global-metadata.dat pair shares the layouts below.
pub(crate) struct Build {
    pub assembly: &'static str,
    pub metadata: &'static str,
    pub game_manager_class: usize,
}

pub(crate) const BUILDS: &[Build] = &[
    Build {
        assembly: "81252AC3E0CB1DD0FFAD66607B7B7023BD7AE8867A96E1D0FDF96DB1CF2B104C",
        metadata: "673EF518B4AC8C3928C6FEFB1A6EC0977B86A2A042DD16A8D9DED61773F29C57",
        game_manager_class: 0x4622ea0, // GameManager type 493, byval 41394
    },
    Build {
        assembly: "6A3AC389F805ED92E81846A3CFA3E70715407D5437358D361155F2F22CE58589",
        metadata: "BC49BEA2CF82F7C21309AC4A3E31EFE6F1B5F04B718DC253ABC04154AC08EB4A",
        game_manager_class: 0x4623f38, // GameManager type 493, byval 41396
    },
];

pub(crate) mod class {
    pub const NAME: usize = 16;
    pub const STATIC_FIELDS: usize = 184;
}

// GameManager static fields, reached via class::STATIC_FIELDS.
pub(crate) mod manager {
    pub const UI: usize = 24;
    pub const GAME_ZONE: usize = 32;
}

// GameZoneManager
pub(crate) mod game {
    pub const LOCAL_PLAYER: usize = 24;
    pub const OPPONENT_PLAYER: usize = 32;
    pub const CARD_ZONES: usize = 40;
    pub const TOKEN_ZONES: usize = 48;
    pub const CARD_DATA: usize = 72;
    pub const CARD_STATES: usize = 80;
    pub const SELECTED_CARDS: usize = 96;
}

pub(crate) mod player {
    pub const IS_LOCAL: usize = 32;
    pub const OWNER: usize = 132;
}

pub(crate) mod unity {
    pub const CACHED_PTR: usize = 16;
}

pub(crate) mod array {
    pub const LENGTH: usize = 24;
    pub const DATA: usize = 32;
}

pub(crate) mod list {
    pub const ITEMS: usize = 16;
    pub const SIZE: usize = 24;
}

// Dictionary<int, object>. The snapshot includes the version for consistency checks.
pub(crate) mod dict {
    pub const ENTRIES: usize = 24;
    pub const COUNT: usize = 32;
    pub const HEADER_SIZE: usize = 24;
    pub const COUNT_INDEX: usize = COUNT - ENTRIES;
}

// Dictionary entry relative to the element start, after array::DATA.
pub(crate) mod entry {
    pub const KEY: usize = 8;
    pub const VALUE: usize = 16;
    pub const SIZE: usize = 24;
}

// System.String stores UTF-16 code units directly after its length.
pub(crate) mod text {
    pub const LENGTH: usize = 16;
    pub const CHARS: usize = 20;
}

pub(crate) mod ui {
    pub const PANELS: usize = 16;
}

// UIBattleLogPanel
pub(crate) mod battle_log {
    pub const RECORDS: usize = 112;
}

// ReplayRecord
pub(crate) mod record {
    pub const ACTION: usize = 32;
}

// ActionMessage
pub(crate) mod action {
    pub const PLAYER: usize = 16;
    pub const KIND: usize = 20;
    pub const PRIVATE_FOR: usize = 36;
    pub const PAYLOAD: usize = 40;
}

// CardMovePayload
pub(crate) mod card_move {
    pub const FROM: usize = 16;
    pub const TO: usize = 20;
    pub const CARD_IDS: usize = 24;
    pub const FACE_UP: usize = 32;
    pub const CHANGE_OWNER: usize = 33;
}

// CardPayload
pub(crate) mod play {
    pub const INSTANCE: usize = 16;
    pub const PROXY: usize = 20;
    pub const DATA_ID: usize = 24;
}

// ShowCardPayload
pub(crate) mod show {
    pub const INSTANCE: usize = 16;
}

// RequestConfirmCardsPayload
pub(crate) mod confirm {
    pub const CARD_IDS: usize = 16;
}

// CardZoneView. Only read the header for hidden opponent zones.
pub(crate) mod zone {
    pub const IS_LOCAL: usize = 32;
    pub const COUNT: usize = 36;
    pub const ID: usize = 40;
    pub const KIND: usize = 44;
    pub const CARDS: usize = 48;
}

// CardStateMessage
pub(crate) mod state {
    pub const INSTANCE: usize = 16;
    pub const OWNER: usize = 20;
    pub const ZONE: usize = 24;
    pub const DATA_ID: usize = 28;
    pub const STATUS: usize = 44;
}

// UICardData
pub(crate) mod card_data {
    pub const ID: usize = 16;
    pub const CODE: usize = 24;
}

pub(crate) mod using_view {
    pub const ITEMS: usize = 72;
}

// UsingCardItem, distinct from the CardBase referenced by FACE.
pub(crate) mod using_item {
    pub const FACE: usize = 64;
    pub const INSTANCE: usize = 168;
    pub const IS_EFFECT: usize = 176;
    pub const OWNER: usize = 180;
    pub const DECLARATION: usize = 192;
}

pub(crate) mod face {
    pub const DATA_ID: usize = 64;
    pub const FACE_UP: usize = 68;
}

// TokenZoneView. The counter reads one contiguous block starting at LOCAL.
pub(crate) mod token {
    pub const LOCAL: usize = 40;
    pub const KIND: usize = 44;
    pub const VALUE: usize = 48;
    pub const KIND_INDEX: usize = KIND - LOCAL;
    pub const VALUE_INDEX: usize = VALUE - LOCAL;
    pub const SIZE: usize = VALUE_INDEX + size_of::<i32>();
}
