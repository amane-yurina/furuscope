#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod artwork;
mod korean_art;
#[cfg(all(windows, target_arch = "x86_64"))]
mod overlay;
#[cfg(windows)]
mod updater;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
    time::UNIX_EPOCH,
};
use tauri::{Manager, State, WebviewWindow};

// The shared JSON array of integers is also a Rust array expression.
const ZOOM_LEVELS: &[u64] = &include!("../../data/zoom-levels.json");
const DEFAULT_ZOOM_PERCENT: u64 = 100;
const BASE_WINDOW_WIDTH: f64 = 1350.;
const BASE_WINDOW_HEIGHT: f64 = 806.;

#[test]
fn zoom_matches_window_defaults() {
    let config: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    let window = &config["app"]["windows"][0];
    assert_eq!(window["width"].as_f64(), Some(BASE_WINDOW_WIDTH));
    assert_eq!(window["height"].as_f64(), Some(BASE_WINDOW_HEIGHT));
    assert!(ZOOM_LEVELS.contains(&DEFAULT_ZOOM_PERCENT));
    assert!(ZOOM_LEVELS.windows(2).all(|pair| pair[0] < pair[1]));
}

type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
struct Store {
    overlay_unsupported: std::sync::atomic::AtomicBool,
    root: PathBuf,
    folder: Mutex<PathBuf>,
    settings: Mutex<Value>,
}
fn data_override() -> Option<PathBuf> {
    std::env::var_os("FURUSCOPE_DATA").map(PathBuf::from)
}
fn atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap()).map_err(err)?;
    tmp.write_all(bytes).map_err(err)?;
    tmp.persist(path).map_err(err)?;
    Ok(())
}
fn store() -> Result<Store> {
    let home = dirs::home_dir().ok_or("Missing home directory")?;
    let root = if let Some(path) = data_override() {
        path
    } else if cfg!(windows) {
        dirs::data_local_dir()
            .ok_or("Missing local app data directory")?
            .join("furuscope")
    } else {
        home.join("Library/Application Support/furuscope")
    };
    fs::create_dir_all(root.join("imports")).map_err(err)?;
    let steam = if cfg!(windows) {
        PathBuf::from(
            std::env::var_os("ProgramFiles(x86)")
                .unwrap_or_else(|| r"C:\Program Files (x86)".into()),
        )
        .join("Steam")
    } else {
        home.join("Library/Application Support/Steam")
    };
    let folder = fs::read_to_string(root.join("folder.txt"))
        .ok()
        .map(|s| s.trim().trim_start_matches('\u{feff}').into())
        .unwrap_or_else(|| steam.join("steamapps/common/Furuyoni Digital/replay"));
    let mut settings =
        json!({"Language":"system","Zoom":DEFAULT_ZOOM_PERCENT,"Images":"","ShareReplays":null,"OverlayEnabled":false});
    if let Ok(s) = fs::read_to_string(root.join("settings.json")) {
        if let Ok(Value::Object(obj)) = serde_json::from_str(s.trim_start_matches('\u{feff}')) {
            settings.as_object_mut().unwrap().extend(obj);
        }
    }
    if !settings["Zoom"]
        .as_u64()
        .is_some_and(|z| ZOOM_LEVELS.contains(&z))
    {
        settings["Zoom"] = json!(DEFAULT_ZOOM_PERCENT);
    }
    if settings["ShareReplays"] == true && !root.join("tauri-sharing-consent").exists() {
        settings["ShareReplays"] = Value::Null;
    }
    Ok(Store {
        overlay_unsupported: Default::default(),
        root,
        folder: Mutex::new(folder),
        settings: Mutex::new(settings),
    })
}
fn newer_than_prompt(settings: &Value, version: &str) -> bool {
    let last = settings["LastSharingPromptVersion"]
        .as_str()
        .and_then(|v| semver::Version::parse(v).ok());
    last.is_none_or(|old| {
        semver::Version::parse(version)
            .unwrap()
            .cmp_precedence(&old)
            .is_gt()
    })
}
fn show_sharing_prompt(settings: &Value, version: &str) -> bool {
    settings["ShareReplays"] != true && newer_than_prompt(settings, version)
}
#[test]
fn sharing_prompt_per_release() {
    for choice in [Value::Null, json!(false), json!(true)] {
        let mut settings = json!({"ShareReplays":choice});
        assert_eq!(show_sharing_prompt(&settings, "1.0.9"), choice != true);
        settings["LastSharingPromptVersion"] = json!("1.0.9");
        assert!(!show_sharing_prompt(&settings, "1.0.9"));
        assert!(!show_sharing_prompt(&settings, "1.0.8"));
        assert_eq!(show_sharing_prompt(&settings, "1.0.10"), choice != true);
    }
}
#[tauri::command]
fn config(s: State<Store>) -> Value {
    let settings = s.settings.lock().unwrap().clone();
    json!({
        "overlayAvailable": cfg!(all(windows, target_arch = "x86_64")),
        "overlayUnsupported": s.overlay_unsupported.load(std::sync::atomic::Ordering::Relaxed),
        "showSharingPrompt": show_sharing_prompt(&settings, env!("CARGO_PKG_VERSION")),
        "settings":settings,
        "folder":s.folder.lock().unwrap().clone()
    })
}
#[tauri::command]
fn configure(s: State<Store>, value: Value) -> Result<()> {
    let mut current = s.settings.lock().unwrap();
    let mut next = current.clone();
    for k in ["Language", "Zoom", "ShareReplays", "Images", "OverlayEnabled"] {
        if let Some(v) = value.get(k) {
            next[k] = v.clone();
        }
    }
    if value["ShareReplays"].is_boolean() {
        atomic(&s.root.join("tauri-sharing-consent"), b"1")?;
    }
    let version = env!("CARGO_PKG_VERSION");
    if (value["SharingPromptShown"] == true || value["ShareReplays"].is_boolean())
        && newer_than_prompt(&next, version)
    {
        next["LastSharingPromptVersion"] = json!(version);
    }
    atomic(
        &s.root.join("settings.json"),
        &serde_json::to_vec(&next).map_err(err)?,
    )?;
    *current = next;
    Ok(())
}
#[tauri::command]
async fn choose_folder(s: State<'_, Store>) -> Result<Option<PathBuf>> {
    let picked = rfd::AsyncFileDialog::new()
        .pick_folder()
        .await
        .map(|f| f.path().to_owned());
    if let Some(p) = &picked {
        atomic(&s.root.join("folder.txt"), p.to_string_lossy().as_bytes())?;
        *s.folder.lock().unwrap() = p.clone();
    }
    Ok(picked)
}
fn replay(p: &Path) -> bool {
    p.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("reply"))
}
#[tauri::command]
fn inventory(s: State<Store>) -> HashMap<PathBuf, Value> {
    let mut files = HashMap::new();
    for (folder, depth) in [
        (s.folder.lock().unwrap().clone(), 1),
        (s.root.join("imports"), usize::MAX),
    ] {
        for e in walkdir::WalkDir::new(folder)
            .max_depth(depth)
            .into_iter()
            .flatten()
            .filter(|e| e.file_type().is_file() && replay(e.path()))
        {
            if let Ok(m) = e.metadata() {
                let modified = m
                    .modified()
                    .ok()
                    .and_then(|v| v.duration_since(UNIX_EPOCH).ok());
                files.insert(
                    e.into_path(),
                    json!({
                        "stamp": format!("{}:{modified:?}", m.len()),
                        "modified": modified.map(|v| v.as_secs_f64()),
                    }),
                );
            }
        }
    }
    files
}
#[tauri::command]
fn read_replay(s: State<Store>, path: PathBuf) -> Result<tauri::ipc::Response> {
    let p = path.canonicalize().map_err(err)?;
    let watched = s.folder.lock().unwrap().canonicalize().ok();
    if !replay(&p)
        || !(watched.as_deref().is_some_and(|d| p.parent() == Some(d))
            || p.starts_with(s.root.join("imports").canonicalize().map_err(err)?))
    {
        return Err("Unknown replay".into());
    }
    Ok(tauri::ipc::Response::new(fs::read(p).map_err(err)?))
}
#[tauri::command]
async fn import_files(s: State<'_, Store>, paths: Option<Vec<PathBuf>>) -> Result<()> {
    let paths = match paths {
        Some(p) => p,
        None => rfd::AsyncFileDialog::new()
            .add_filter("Replay", &["reply"])
            .pick_files()
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|f| f.path().to_owned())
            .collect(),
    };
    for p in paths.iter().filter(|p| replay(p)) {
        let bytes = fs::read(p).map_err(err)?;
        let hash = format!("{:X}", Sha256::digest(&bytes));
        atomic(
            &s.root.join("imports").join(format!("{hash}.reply")),
            &bytes,
        )?;
    }
    Ok(())
}
#[tauri::command]
async fn export_image(uri: String, copy: bool) -> Result<()> {
    let bytes = STANDARD
        .decode(
            uri.strip_prefix("data:image/jpeg;base64,")
                .ok_or("Expected JPEG")?,
        )
        .map_err(err)?;
    if copy {
        let im = image::load_from_memory(&bytes).map_err(err)?.to_rgba8();
        arboard::Clipboard::new()
            .map_err(err)?
            .set_image(arboard::ImageData {
                width: im.width() as usize,
                height: im.height() as usize,
                bytes: im.into_raw().into(),
            })
            .map_err(err)?;
    } else if let Some(f) = rfd::AsyncFileDialog::new()
        .set_file_name("furuscope.jpg")
        .add_filter("JPEG", &["jpg"])
        .save_file()
        .await
    {
        atomic(f.path(), &bytes)?;
    }
    Ok(())
}
#[tauri::command]
fn link(name: String) -> Result<()> {
    open::that(match name.as_str() {
        "website" => "https://furuscope.com",
        "discord" => "https://discord.gg/sTQfu8MAjR",
        #[cfg(windows)]
        "download" if updater::portable() => {
            return open::that(updater::latest_asset("furuscope.exe")).map_err(err)
        }
        "commons" => "https://furuyoni.sekiseiro.com/re/add-contents/commons/",
        "yonicodex" => "https://yonicodex.com/",
        "privacy" => "https://furuscope.com/policies/privacy",
        _ => return Err("Unknown link".into()),
    })
    .map_err(err)
}
#[tauri::command]
async fn zoom(window: WebviewWindow, value: u32) -> Result<()> {
    if !ZOOM_LEVELS.contains(&u64::from(value)) {
        return Err("Invalid zoom".into());
    }
    let z = value as f64 / 100.;
    window.set_zoom(z).map_err(err)?;
    if !window.is_maximized().map_err(err)? && !window.is_fullscreen().map_err(err)? {
        if let Some(m) = window.current_monitor().map_err(err)? {
            let area = m.work_area();
            let scale = m.scale_factor();
            let size = tauri::PhysicalSize::new(
                (BASE_WINDOW_WIDTH * z * scale)
                    .round()
                    .min(area.size.width as f64) as u32,
                (BASE_WINDOW_HEIGHT * z * scale)
                    .round()
                    .min(area.size.height as f64) as u32,
            );
            window.set_size(size).map_err(err)?;
            let pos = window.outer_position().map_err(err)?;
            let outer = window.outer_size().map_err(err)?;
            window
                .set_position(tauri::PhysicalPosition::new(
                    pos.x.clamp(
                        area.position.x,
                        area.position.x + area.size.width.saturating_sub(outer.width) as i32,
                    ),
                    pos.y.clamp(
                        area.position.y,
                        area.position.y + area.size.height.saturating_sub(outer.height) as i32,
                    ),
                ))
                .map_err(err)?;
        }
    }
    Ok(())
}
#[tauri::command]
fn sharing_key(
    app: tauri::AppHandle,
    s: State<Store>,
    new_key: Option<String>,
) -> Result<Option<String>> {
    if s.settings.lock().unwrap()["ShareReplays"] != true {
        return Err("Sharing disabled".into());
    }
    let entry = keyring::Entry::new(&app.config().identifier, "replay-signing-key").map_err(err)?;
    match entry.get_password() {
        Ok(key) => Ok(Some(key)),
        Err(keyring::Error::NoEntry) => {
            if let Some(key) = &new_key {
                entry.set_password(key).map_err(err)?;
            }
            Ok(new_key)
        }
        Err(e) => Err(err(e)),
    }
}
#[tauri::command]
fn update_info() -> Value {
    #[cfg(windows)]
    {
        if !updater::portable() {
            return json!({"version":env!("CARGO_PKG_VERSION"),"store":true,"enabled":false});
        }
        updater::ready();
        return json!({"version":env!("CARGO_PKG_VERSION"),
          "enabled":cfg!(target_arch="x86_64") && option_env!("FURUSCOPE_UPDATE_PUBLIC_KEY").is_some()
            && !std::env::args_os().any(|s|s=="--native-smoke"),
          "failed":std::env::args_os().nth(1).is_some_and(|s|s=="--update-failed")});
    }
    #[cfg(not(windows))]
    Value::Null
}

#[tauri::command]
async fn check_update() -> Result<Option<String>> {
    #[cfg(windows)]
    return tauri::async_runtime::spawn_blocking(updater::check)
        .await
        .map_err(err)?;
    #[cfg(not(windows))]
    Ok(None)
}

#[tauri::command]
async fn install_update(app: tauri::AppHandle) -> Result<()> {
    #[cfg(windows)]
    return tauri::async_runtime::spawn_blocking(move || updater::install(app))
        .await
        .map_err(err)?;
    #[cfg(not(windows))]
    {
        let _ = app;
        Err("Unsupported platform".into())
    }
}

fn main() {
    #[cfg(windows)]
    if updater::portable() && updater::helper_mode() {
        return;
    }
    use tauri::Listener;
    let smoke = std::env::args().any(|arg| arg == "--native-smoke") && data_override().is_some();
    // A smoke test uses a temporary profile and must not activate the user's window.
    let mut builder = tauri::Builder::default();
    if !smoke {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }));
    }
    builder
        .setup(move |app| {
            #[cfg(all(windows, target_arch = "x86_64"))]
            if !smoke {
                overlay::start(app.handle().clone());
            }
            if smoke {
                eprintln!("Native smoke: Tauri setup reached");
                app.listen("native-smoke-stage", |event| {
                    eprintln!("Native smoke: {}", event.payload());
                });
                let handle = app.handle().clone();
                app.once("native-smoke-finished", move |event| {
                    let result = if event.payload() == "null" {
                        arboard::Clipboard::new()
                            .and_then(|mut clipboard| clipboard.get_image().map(|_| ()))
                            .map_err(err)
                            .and_then(|_| {
                                fs::write(
                                    handle.state::<Store>().root.join("smoke-result"),
                                    b"passed",
                                )
                                .map_err(err)
                            })
                    } else {
                        Err(event.payload().to_string())
                    };
                    if let Err(message) = &result {
                        eprintln!("Native smoke test: {message}");
                    }
                    handle.exit(if result.is_ok() { 0 } else { 1 });
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                window.app_handle().exit(0);
            }
        })
        .on_page_load(move |webview, payload| {
            if smoke && matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
                eprintln!("Native smoke: webview finished loading");
                if let Err(error) = webview.eval(include_str!("../../test/native-smoke-page.js")) {
                    eprintln!("Failed to start native smoke test: {error}");
                    webview.app_handle().exit(1);
                }
            }
        })
        .manage(store().expect("Open journal profile"))
        .invoke_handler(tauri::generate_handler![
            update_info,
            check_update,
            install_update,
            config,
            configure,
            choose_folder,
            inventory,
            read_replay,
            import_files,
            export_image,
            link,
            zoom,
            sharing_key,
            artwork::art_files,
            korean_art::korean_files,
            korean_art::install_korean_card,
            artwork::install_art
        ])
        .run(tauri::generate_context!())
        .expect("Run Furuscope");
}
