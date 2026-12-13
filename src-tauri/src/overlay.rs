use super::Store;
use furu_insight::GameReader;
use serde_json::{json, Value};
use std::{
    io::ErrorKind,
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{
    AppHandle, Emitter, Listener, Manager, PhysicalPosition, PhysicalSize, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder,
};
use windows_sys::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS},
    Graphics::Gdi::ClientToScreen,
    UI::WindowsAndMessaging::{
        GetClientRect, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic,
    },
};

#[derive(Clone, Copy)]
struct Bounds {
    frame: RECT,
    client: RECT,
}

fn hovered_zone(
    client: RECT,
    cursor: PhysicalPosition<f64>,
    hand: u64,
    deck: u64,
) -> Option<&'static str> {
    // Reference client in image.png is 1280 x 720, with two backs around x=680.
    let w = (client.right - client.left) as f64;
    let h = (client.bottom - client.top) as f64;
    if w <= 0. || h <= 0. {
        return None;
    }
    let x = (cursor.x - client.left as f64) * 1280. / w;
    let y = (cursor.y - client.top as f64) * 720. / h;
    if deck > 0 && (0. ..=96.).contains(&x) && (199. ..=266.).contains(&y) {
        Some("deck")
    } else if hand > 0
        && (0. ..=84.).contains(&y)
        && (x - 680.).abs() <= 47. + 37. * (hand - 1) as f64
    {
        Some("hand")
    } else {
        None
    }
}

fn anchor(pid: u32) -> Option<Bounds> {
    unsafe {
        let hwnd = GetForegroundWindow();
        let mut owner = 0;
        if hwnd.is_null()
            || GetWindowThreadProcessId(hwnd, &mut owner) == 0
            || owner != pid
            || IsIconic(hwnd) != 0
        {
            return None;
        }
        // Exclude the invisible resize border. Keep physical coordinates even off-screen.
        let mut rect = RECT::default();
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            (&mut rect as *mut RECT).cast(),
            size_of::<RECT>() as u32,
        ) < 0
            && GetWindowRect(hwnd, &mut rect) == 0
        {
            return None;
        }
        let mut client = RECT::default();
        let mut origin = POINT::default();
        if GetClientRect(hwnd, &mut client) == 0 || ClientToScreen(hwnd, &mut origin) == 0 {
            return None;
        }
        client.left = origin.x;
        client.top = origin.y;
        client.right += origin.x;
        client.bottom += origin.y;
        Some(Bounds {
            frame: rect,
            client,
        })
    }
}

struct Panel {
    deck: WebviewWindow,
    hand: WebviewWindow,
    deck_pos: Option<PhysicalPosition<i32>>,
    hand_pos: Option<PhysicalPosition<i32>>,
    popup_zone: Option<&'static str>,
    limit: i32,
    window: WebviewWindow,
    preview: WebviewWindow,
    frame: Option<(PhysicalPosition<i32>, PhysicalSize<u32>)>,
    position: Option<PhysicalPosition<i32>>,
    sent: Value,
}

fn overlay_window(app: &AppHandle, label: &str) -> tauri::Result<WebviewWindow> {
    WebviewWindowBuilder::new(app, label, WebviewUrl::App("overlay.html".into()))
        .title("Furuscope Overlay")
        .inner_size(220., 180.)
        .visible(false)
        .focused(false)
        .focusable(false)
        .decorations(false)
        .shadow(false)
        .transparent(true)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .build()
}

fn preview_axis(cursor: i32, origin: i32, extent: u32, length: u32, gap: i32) -> i32 {
    let last = origin + extent.saturating_sub(length) as i32;
    if cursor + gap <= last {
        cursor + gap
    } else {
        (cursor - length as i32 - gap).max(origin)
    }
}

impl Panel {
    fn create(app: &AppHandle) -> tauri::Result<Self> {
        let window = overlay_window(app, "overlay")?;
        let preview = overlay_window(app, "overlay-preview").inspect_err(|_| {
            let _ = window.destroy();
        })?;
        if let Err(e) = preview.set_ignore_cursor_events(true) {
            let _ = preview.destroy();
            let _ = window.destroy();
            return Err(e);
        }
        let deck = overlay_window(app, "overlay-deck").inspect_err(|_| {
            let _ = preview.destroy();
            let _ = window.destroy();
        })?;
        let hand = overlay_window(app, "overlay-hand").inspect_err(|_| {
            let _ = deck.destroy();
            let _ = preview.destroy();
            let _ = window.destroy();
        })?;
        let panel = Self {
            deck,
            hand,
            deck_pos: None,
            hand_pos: None,
            popup_zone: None,
            limit: 0,
            window,
            preview,
            frame: None,
            position: None,
            sent: Value::Null,
        };
        if let Err(e) = panel.hand.set_ignore_cursor_events(true) {
            panel.destroy();
            return Err(e);
        }
        Ok(panel)
    }

    fn destroy(self) {
        let _ = self.hand.destroy();
        let _ = self.deck.destroy();
        let _ = self.preview.destroy();
        let _ = self.window.destroy();
    }

    fn follow_cursor(&mut self, ratio: f64) -> tauri::Result<()> {
        if self.position.is_none() || !ratio.is_finite() || ratio <= 0. {
            if self.frame.is_some() {
                self.preview.hide()?;
                self.frame = None;
            }
            return Ok(());
        }
        let app = self.window.app_handle();
        let cursor = app.cursor_position()?;
        let Some(monitor) = app.monitor_from_point(cursor.x, cursor.y)? else {
            return self.follow_cursor(0.);
        };
        let area = monitor.work_area();
        let scale = monitor.scale_factor();
        let gap = (12. * scale).round() as i32;
        let width = (280. * scale)
            .min(area.size.width as f64)
            .min(area.size.height as f64 / ratio);
        let size = PhysicalSize::new(width.round() as u32, (width * ratio).round() as u32);
        let point = PhysicalPosition::new(
            preview_axis(
                cursor.x as i32,
                area.position.x,
                area.size.width,
                size.width,
                gap,
            ),
            preview_axis(
                cursor.y as i32,
                area.position.y,
                area.size.height,
                size.height,
                gap,
            ),
        );
        if self.frame != Some((point, size)) {
            self.preview.set_position(point)?;
            if self.frame.map(|(_, s)| s) != Some(size) {
                self.preview.set_size(size)?;
            }
            if self.frame.is_none() {
                self.preview.show()?;
            }
            self.frame = Some((point, size));
        }
        Ok(())
    }

    fn place(
        window: &WebviewWindow,
        previous: &mut Option<PhysicalPosition<i32>>,
        next: Option<PhysicalPosition<i32>>,
    ) -> tauri::Result<()> {
        if next != *previous {
            if let Some(point) = next {
                window.set_position(point)?;
                if previous.is_none() {
                    window.show()?;
                }
            } else {
                window.hide()?;
            }
            *previous = next;
        }
        Ok(())
    }

    fn update(&mut self, bounds: Option<Bounds>, data: &Value) -> tauri::Result<()> {
        if self.sent != *data {
            for label in ["overlay-deck", "overlay-hand", "overlay"] {
                self.window.emit_to(label, "overlay-cards", data)?;
            }
            self.sent = data.clone();
        }
        let mut popup = None;
        let mut zone = None;
        let mut bottom = None;
        let mut top = None;
        if let Some(Bounds { frame, client }) = bounds {
            let limit = (frame.bottom - frame.top - 6) / 2;
            if limit != self.limit {
                for label in ["overlay", "overlay-deck"] {
                    self.window.emit_to(label, "overlay-limit", limit)?;
                }
                self.limit = limit;
            }
            top = Some(PhysicalPosition::new(frame.right, frame.top));
            bottom = Some(PhysicalPosition::new(
                frame.right,
                frame.bottom - self.deck.outer_size()?.height as i32,
            ));
            let hand = data["hand"]["size"].as_u64().unwrap_or_default();
            let deck = data["deck"]["size"].as_u64().unwrap_or_default();
            if hand > 0 || deck > 0 {
                let app = self.window.app_handle();
                let cursor = app.cursor_position()?;
                zone = hovered_zone(client, cursor, hand, deck);
                if zone.is_some() {
                    if let Some(m) = app.monitor_from_point(cursor.x, cursor.y)? {
                        let area = m.work_area();
                        let gap = (12. * m.scale_factor()).round() as i32;
                        let size = self.hand.outer_size()?;
                        popup = Some(PhysicalPosition::new(
                            preview_axis(
                                cursor.x as i32,
                                area.position.x,
                                area.size.width,
                                size.width,
                                gap,
                            ),
                            preview_axis(
                                cursor.y as i32,
                                area.position.y,
                                area.size.height,
                                size.height,
                                gap,
                            ),
                        ));
                    }
                }
            }
        }
        if self.popup_zone != zone {
            self.hand.emit_to("overlay-hand", "overlay-zone", zone)?;
            self.popup_zone = zone;
        }
        Self::place(&self.window, &mut self.position, top)?;
        Self::place(&self.deck, &mut self.deck_pos, bottom)?;
        Self::place(&self.hand, &mut self.hand_pos, popup)
    }
}

fn unsupported(app: &AppHandle, value: bool) {
    let store = app.state::<Store>();
    if store.overlay_unsupported.swap(value, Ordering::Relaxed) != value {
        let _ = app.emit_to("main", "overlay-unsupported", value);
    }
}

pub fn start(app: AppHandle) {
    let ratio = Arc::new(AtomicU64::new(0));
    let dimensions = ratio.clone();
    app.listen("overlay-ratio", move |event| {
        let height_per_width = event.payload().parse::<f64>().unwrap_or_default();
        dimensions.store(height_per_width.to_bits(), Ordering::Relaxed);
    });
    let preview_ready = Arc::new(AtomicBool::new(false));
    let loaded = preview_ready.clone();
    app.listen("overlay-preview-ready", move |_| {
        loaded.store(true, Ordering::Release)
    });
    let ready = Arc::new(AtomicU8::new(0));
    let flag = ready.clone();
    app.listen("overlay-ready", move |_| {
        flag.fetch_add(1, Ordering::Release);
    });
    // Keep the reader and its public observation history on one worker thread.
    thread::spawn(move || {
        let mut reader: Option<GameReader> = None;
        let mut panel: Option<Panel> = None;
        let mut data = Value::Null;
        let mut next_read = Instant::now();
        let mut retry = Instant::now();
        loop {
            thread::sleep(Duration::from_millis(
                if ratio.load(Ordering::Relaxed) != 0
                    || panel.as_ref().is_some_and(|p| p.hand_pos.is_some())
                {
                    16
                } else if reader.is_some() {
                    40
                } else {
                    200
                },
            ));
            let now = Instant::now();
            if now >= next_read {
                next_read = now + Duration::from_millis(200);
                let enabled = {
                    let store = app.state::<Store>();
                    let settings = store.settings.lock().unwrap();
                    settings["OverlayEnabled"] == true
                };
                if !enabled {
                    if let Some(p) = panel.take() {
                        p.destroy();
                        ratio.store(0, Ordering::Relaxed);
                    }
                    reader = None;
                    data = Value::Null;
                    retry = now;
                    unsupported(&app, false);
                    continue;
                }
                if reader.is_none() && now >= retry {
                    match GameReader::attach() {
                        Ok(game) => {
                            unsupported(&app, false);
                            reader = Some(game);
                        }
                        Err(e) => {
                            unsupported(&app, e.kind() == ErrorKind::Unsupported);
                            retry = now + Duration::from_secs(2);
                        }
                    }
                }
                if let Some(game) = reader.as_mut() {
                    data = match game.cards() {
                        Ok(Some(snapshot)) => {
                            let hand = snapshot.opponent.hand_possibilities().map(hand_payload);
                            let deck = snapshot.opponent.deck_possibilities().map(deck_payload);
                            let keys: Vec<_> = snapshot
                                .opponent
                                .revealed
                                .into_iter()
                                .map(|c| c.card.key)
                                .collect();
                            json!({ "keys": keys, "initialDeck": snapshot.me.initial_deck, "hand":hand, "deck":deck })
                        }
                        Ok(None) => Value::Null,
                        Err(e) => {
                            if e.kind() == ErrorKind::BrokenPipe {
                                reader = None;
                                retry = now + Duration::from_secs(2);
                            }
                            Value::Null
                        }
                    };
                }
            }
            let position = reader
                .as_ref()
                .filter(|_| !data.is_null())
                .and_then(|r| anchor(r.pid()));
            if panel.is_none() && position.is_some() && now >= retry {
                ready.store(0, Ordering::Release);
                preview_ready.store(false, Ordering::Release);
                ratio.store(0, Ordering::Relaxed);
                match Panel::create(&app) {
                    Ok(p) => panel = Some(p),
                    Err(e) => {
                        eprintln!("Overlay: {e}");
                        retry = now + Duration::from_secs(2);
                    }
                }
            }
            if let Some(p) = panel.as_mut().filter(|_| {
                ready.load(Ordering::Acquire) >= 3 && preview_ready.load(Ordering::Acquire)
            }) {
                let visible = if position.is_some() {
                    &data
                } else {
                    &Value::Null
                };
                if position.is_none() {
                    ratio.store(0, Ordering::Relaxed);
                }
                if let Err(e) = p
                    .update(position, visible)
                    .and_then(|_| p.follow_cursor(f64::from_bits(ratio.load(Ordering::Relaxed))))
                {
                    eprintln!("Overlay: {e}");
                    panel.take().unwrap().destroy();
                    retry = now + Duration::from_secs(2);
                }
            }
        }
    });
}

fn hand_payload(hand: &furu_insight::HandPossibilities) -> Value {
    zone_payload(
        hand.hand_size,
        &hand.guaranteed,
        &hand.possible,
        hand.unknown_min,
        hand.unknown_max,
    )
}

fn deck_payload(deck: &furu_insight::DeckPossibilities) -> Value {
    zone_payload(
        deck.deck_size,
        &deck.guaranteed,
        &deck.possible,
        deck.unknown_min,
        deck.unknown_max,
    )
}

fn zone_payload(
    size: usize,
    guaranteed: &[furu_insight::Card],
    possible: &[furu_insight::Card],
    min: usize,
    max: usize,
) -> Value {
    let guaranteed: Vec<_> = guaranteed.iter().map(|c| &c.key).collect();
    let possible: Vec<_> = possible
        .iter()
        .map(|c| &c.key)
        .filter(|k| !guaranteed.contains(k))
        .collect();
    json!({"size":size,"guaranteed":guaranteed,"possible":possible,"unknownMin":min,"unknownMax":max})
}

#[test]
fn hand_region_scales_with_client_and_count() {
    let rect = RECT {
        left: -2560,
        top: 60,
        right: 0,
        bottom: 1500,
    };
    let point = PhysicalPosition::new(-2560. + 740. * 2., 180.);
    assert_eq!(hovered_zone(rect, point, 2, 3), Some("hand"));
    assert_eq!(hovered_zone(rect, point, 1, 3), None);
    assert_eq!(hovered_zone(rect, point, 0, 3), None);
    assert_eq!(
        hovered_zone(rect, PhysicalPosition::new(point.x, 240.), 2, 3),
        None
    );
}

#[test]
fn opponent_deck_hover_is_independent_of_hand_and_excludes_adjacent_zones() {
    let rect = RECT {
        left: -1920,
        top: 30,
        right: 0,
        bottom: 1110,
    };
    let at = |x: f64, y: f64| PhysicalPosition::new(-1920. + x * 1.5, 30. + y * 1.5);
    for point in [at(0., 199.), at(48., 230.), at(96., 266.)] {
        assert_eq!(hovered_zone(rect, point, 0, 1), Some("deck"));
        assert_eq!(hovered_zone(rect, point, 2, 0), None);
    }
    for point in [at(-1., 230.), at(97., 230.), at(48., 198.), at(48., 267.)] {
        assert_eq!(hovered_zone(rect, point, 2, 1), None);
    }
    assert_eq!(hovered_zone(RECT::default(), at(48., 230.), 2, 1), None);
}

#[test]
fn certain_cards_are_excluded_from_possible() {
    let a = furu_insight::Card {
        id: 1,
        key: "a".into(),
    };
    let b = furu_insight::Card {
        id: 2,
        key: "b".into(),
    };
    let hand = furu_insight::HandPossibilities {
        hand_size: 2,
        possible: vec![a.clone(), b],
        guaranteed: vec![a],
        unknown_min: 0,
        unknown_max: 1,
    };
    assert_eq!(
        hand_payload(&hand),
        json!({"size":2,"guaranteed":["a"],"possible":["b"],"unknownMin":0,"unknownMax":1})
    );
    let deck = furu_insight::DeckPossibilities {
        deck_size: 3,
        guaranteed: hand.guaranteed,
        possible: hand.possible,
        unknown_min: 1,
        unknown_max: 2,
    };
    assert_eq!(
        deck_payload(&deck),
        json!({"size":3,"guaranteed":["a"],"possible":["b"],"unknownMin":1,"unknownMax":2})
    );
}

#[test]
fn preview_tracks_cursor_and_flips_inside_monitor() {
    assert_eq!(preview_axis(100, 0, 1920, 280, 12), 112);
    assert_eq!(preview_axis(1900, 0, 1920, 280, 12), 1608);
    assert_eq!(preview_axis(-10, -1920, 1920, 420, 18), -448);
    assert_eq!(preview_axis(25, 0, 400, 400, 12), 0);
}
