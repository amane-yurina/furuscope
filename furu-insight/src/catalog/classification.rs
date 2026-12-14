#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CardKind {
    Normal,
    Special,
    Additional,
    Poison,
    Auxiliary,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CardMetadata<'a> {
    pub kind: CardKind,
    pub goddess: Option<&'a str>,
    pub variant: Option<&'a str>,
    // A special's EX belongs in "other" but is still ignored by normal inference.
    pub special_family: bool,
}

impl<'a> CardMetadata<'a> {
    pub fn parse(key: &'a str) -> Self {
        let mut parts = key.split('_');
        let (goddess, variant) = match (parts.next(), parts.next(), parts.next()) {
            (Some("na" | "re"), Some(_), Some(name)) => {
                let variant = parts.next();
                if name == "saine" && variant == Some("tokoyo") {
                    (Some("saine_tokoyo"), parts.next())
                } else {
                    (Some(name), variant)
                }
            }
            _ => (None, None),
        };
        let normal = key.contains("_n_");
        let special_family = !normal && key.contains("_s_");
        let kind = if key.contains("_ex") {
            CardKind::Additional
        } else if normal {
            CardKind::Normal
        } else if special_family {
            CardKind::Special
        } else {
            match (goddess, variant, parts.next()) {
                (Some("chikage"), Some("o"), Some("p")) => CardKind::Poison,
                (Some(_), Some(_), Some("p" | "tf" | "t" | "cp" | "mp" | "st" | "u" | "f")) => {
                    CardKind::Auxiliary
                }
                _ => CardKind::Unknown,
            }
        };
        Self {
            kind,
            goddess,
            variant,
            special_family,
        }
    }
}
