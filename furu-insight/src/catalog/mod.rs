//! Shared identifiers and metadata for bundled and runtime card keys.
use crate::Card;
use std::{collections::HashMap, sync::LazyLock};
mod classification;
pub(crate) use classification::CardKind;
use classification::CardMetadata;
#[cfg(test)]
mod tests;

pub(crate) const NORMAL_COUNT: usize = 7;
pub(crate) const SPECIAL_COUNT: usize = 3;

static IDS: LazyLock<HashMap<u32, String>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../../data/card-ids.json")).unwrap());
static NAMES: LazyLock<HashMap<String, Vec<String>>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../../data/card-names.json")).unwrap());

// Bound the cache by the bundled catalog. A live key missing from that file
// gets the same classification without retaining arbitrary strings forever.
static METADATA: LazyLock<HashMap<&'static str, CardMetadata<'static>>> = LazyLock::new(|| {
    NAMES
        .keys()
        .map(|key| (key.as_str(), CardMetadata::parse(key)))
        .collect()
});

impl Card {
    pub(crate) fn new(id: u32) -> Self {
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

    pub(crate) fn has_catalog_id(&self) -> bool {
        IDS.contains_key(&self.id)
    }

    pub(crate) fn metadata(&self) -> CardMetadata<'_> {
        METADATA
            .get(self.key.as_str())
            .copied()
            .unwrap_or_else(|| CardMetadata::parse(&self.key))
    }
}
