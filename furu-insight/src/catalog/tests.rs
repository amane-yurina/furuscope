use super::*;

#[test]
fn bundled_keys_keep_slot_and_prediction_semantics() {
    for key in NAMES.keys().chain(IDS.values()) {
        let meta = CardMetadata::parse(key);
        assert_eq!(
            meta.kind == CardKind::Normal,
            key.contains("_n_") && !key.contains("_ex"),
            "{key}"
        );
        assert_eq!(
            meta.special_family,
            key.contains("_s_") && !key.contains("_n_"),
            "{key}"
        );
        assert_eq!(
            meta.kind == CardKind::Poison,
            key.contains("_chikage_o_p_"),
            "{key}"
        );
        assert_ne!(meta.kind, CardKind::Unknown, "{key}");
    }
}

#[test]
fn runtime_and_bundled_codes_share_rules() {
    use CardKind::*;
    assert_eq!(Card::new(236).metadata().kind, Poison);
    assert_eq!(Card::new(781).metadata().kind, Poison);
    assert_eq!(Card::new(472).metadata().kind, Auxiliary);
    let runtime = Card {
        id: 779,
        key: "re_08_hagane_a1_s_1_ex1".into(),
    };
    let meta = runtime.metadata();
    assert_eq!((meta.goddess, meta.variant), (Some("hagane"), Some("a1")));
    assert_eq!(meta.kind, Additional);
    assert!(meta.special_family);
    assert_eq!(
        CardMetadata::parse("na_14_honoka_o_n_1_ex1_s99").kind,
        Additional
    );
    assert_eq!(
        CardMetadata::parse("na_02_saine_tokoyo_a1_n_1").variant,
        Some("a1")
    );
    let unknown = Card::new(u32::MAX);
    assert_eq!(unknown.metadata().kind, Unknown);
    assert_eq!(unknown.korean_name(), "#4294967295");
}
