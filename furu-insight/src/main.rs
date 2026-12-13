use furu_insight::{Card, CardSnapshot, CardVisibility, CardZone, GameReader, KnownCard, Snapshot};
use std::io::{self, ErrorKind};
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

fn display(state: Option<Snapshot>) {
    match state {
        Some(s) => println!(
            "거리 {} | 내 오라 {} · 라이프 {} | 상대 오라 {} · 라이프 {}",
            s.distance, s.my_aura, s.my_life, s.opponent_aura, s.opponent_life
        ),
        None => println!("경기 대기 중"),
    }
}

fn names(cards: &[Card]) -> String {
    if cards.is_empty() {
        return "—".into();
    }
    cards
        .iter()
        .map(Card::korean_name)
        .collect::<Vec<_>>()
        .join(", ")
}

fn display_cards(cards: &CardSnapshot) {
    let me = &cards.me;
    if let Some(deck) = &me.initial_deck {
        let visibility = |state| match state {
            CardVisibility::Revealed => "공개",
            CardVisibility::Hidden => "미공개",
            CardVisibility::Unknown => "공개 이력 미확인",
        };
        println!("[최초 덱 · 상대에게 공개된 정보]");
        for c in &deck.normal {
            println!(
                "  {} · {:?} · {}",
                c.card.korean_name(),
                c.deck_status,
                visibility(c.visibility)
            );
        }
        for c in &deck.special {
            println!(
                "  {} · {:?} · {}",
                c.card.korean_name(),
                c.status,
                visibility(c.visibility)
            );
        }
    }
    println!(
        "[내 카드] 손패 {} | 덱 {} (미확인 {}장)",
        names(&me.hand),
        names(&me.deck),
        me.unknown_deck_count
    );
    println!(
        "버림패 {} | 덮음패 {} | 부여패 {}",
        names(&me.discard),
        names(&me.covered),
        names(&me.enhancements)
    );
    for sp in &me.specials {
        let status = match sp.used {
            Some(true) => "사용",
            Some(false) => "미사용",
            None => "상태 미확인",
        };
        println!("비장패 {} ({status})", sp.card.korean_name());
    }
    let slots = cards.opponent.slots();
    if let Some(hand) = cards.opponent.hand_possibilities() {
        display_candidates(
            "손패",
            hand.hand_size,
            &hand.possible,
            &hand.guaranteed,
            hand.unknown_max,
        );
    } else {
        println!("[상대 손패 추론] 장수 미확인");
    }
    if let Some(deck) = cards.opponent.deck_possibilities() {
        display_candidates(
            "패산",
            deck.deck_size,
            &deck.possible,
            &deck.guaranteed,
            deck.unknown_max,
        );
    } else {
        println!("[상대 패산 추론] 장수 미확인");
    }
    display_slots("상대 통상패", &slots.normal);
    display_slots("상대 비장패", &slots.special);
    if !slots.other.is_empty() {
        println!("[기타 공개 카드]");
        for known in slots.other {
            display_known(known);
        }
    }
}

fn display_candidates(
    zone: &str,
    size: usize,
    possible: &[Card],
    guaranteed: &[Card],
    unknown_max: usize,
) {
    let mut optional: Vec<String> = possible
        .iter()
        .filter(|card| !guaranteed.contains(card))
        .map(|card| card.korean_name().to_string())
        .collect();
    if unknown_max > 0 {
        optional.push(format!("미공개 ({unknown_max})"));
    }
    if optional.is_empty() {
        optional.push("—".into());
    }
    println!("[상대 {zone} 추론] {size}장");
    println!("확정 {} | 가능 {}", names(guaranteed), optional.join(", "));
}

fn display_slots(title: &str, slots: &[Option<&KnownCard>]) {
    let count = slots.iter().flatten().count();
    println!("[{title}] {count}/{} 공개", slots.len());
    for slot in slots {
        match slot {
            Some(known) => display_known(known),
            None => println!("  미공개"),
        }
    }
}

fn display_known(known: &KnownCard) {
    let label = match known.zone {
        CardZone::Discard => "버림패",
        CardZone::Enhancement => "부여패",
        CardZone::Playing => "사용 중",
        CardZone::Deck => "덱",
        CardZone::Hand => "손패",
        CardZone::Covered => "덮음패",
        CardZone::Special => "비장패",
        CardZone::Outside => "게임 밖",
        CardZone::Unknown => "위치 미확인",
    };
    println!("  {} ({label})", known.card.korean_name());
}

fn run() -> io::Result<()> {
    let mut game = GameReader::attach()?;
    let mut last_cards = None;
    let mut error_reported = false;
    let mut previous = None;
    loop {
        let state = match game.snapshot() {
            Ok(state) => state,
            Err(e) if e.kind() == ErrorKind::BrokenPipe => {
                println!("게임 종료");
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        if previous != Some(state) {
            display(state);
            previous = Some(state);
        }
        match game.cards() {
            Ok(cards) => {
                if cards != last_cards {
                    if let Some(current) = &cards {
                        display_cards(current)
                    } else {
                        println!("카드 대기 중")
                    }
                    last_cards = cards;
                }
                error_reported = false;
            }
            Err(e) => {
                if !error_reported {
                    eprintln!("카드 조회 실패 — {e}")
                }
                last_cards = None;
                error_reported = true;
            }
        }
        thread::sleep(Duration::from_millis(200));
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("게임 상태를 읽을 수 없습니다. {e}");
            ExitCode::FAILURE
        }
    }
}
