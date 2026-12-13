use super::{atomic, err, Result, Store};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Emitter, Manager, State};

const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
const DOWNLOAD_BUFFER_BYTES: usize = 64 * 1024;
const BYTES_PER_MIB: usize = 1024 * 1024;
const PROGRESS_INTERVAL_BYTES: usize = 4 * BYTES_PER_MIB;
const EXTRACTING: i32 = -1;

// faces.json centers and the square crop use the same reference coordinate system.
const FACE_REFERENCE_WIDTH: u32 = 78;
const FACE_REFERENCE_HEIGHT: u32 = 96;
const FACE_CROP_WIDTH: u32 = 28;
const PORTRAIT_SIZE_PX: u32 = 138;

#[tauri::command]
pub fn art_files(app: AppHandle, s: State<Store>) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut roots = vec![s.root.join("commons-cards")];
    if let Some(custom) = s.settings.lock().unwrap()["Images"]
        .as_str()
        .filter(|v| !v.is_empty())
    {
        roots.push(custom.into());
    }
    let mut paths = (Vec::new(), Vec::new());
    for (dir, files) in roots.into_iter().zip([&mut paths.0, &mut paths.1]) {
        for entry in walkdir::WalkDir::new(dir)
            .into_iter()
            .flatten()
            .filter(|e| e.file_type().is_file())
        {
            if image_path(entry.path())
                && app.asset_protocol_scope().allow_file(entry.path()).is_ok()
            {
                files.push(entry.into_path());
            }
        }
    }
    paths
}
fn image_path(p: &Path) -> bool {
    matches!(
        p.extension()
            .and_then(|v| v.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "jpg" | "png" | "jpeg"
    )
}
#[tauri::command]
pub async fn install_art(app: AppHandle, s: State<'_, Store>) -> Result<()> {
    let root = s.root.clone();
    tauri::async_runtime::spawn_blocking(move || install(app, root))
        .await
        .map_err(err)?
}
fn install(app: AppHandle, root: PathBuf) -> Result<()> {
    let dir = root.join("commons-cards");
    if dir.join(".index-v3").exists() {
        return Ok(());
    }
    fs::create_dir_all(&dir).map_err(err)?;
    let stage = tempfile::tempdir_in(&root).map_err(err)?;
    let local = dirs::download_dir()
        .unwrap_or_default()
        .join("furuyoni_commons_re.zip");
    let file = if local.is_file() {
        File::open(local).map_err(err)?
    } else {
        let p = stage.path().join("download.zip");
        let mut out = File::create(&p).map_err(err)?;
        let mut res = reqwest::blocking::Client::builder()
            .timeout(None)
            .connect_timeout(CONNECT_TIMEOUT)
            .build()
            .map_err(err)?
            .get("https://df32weruywl84.cloudfront.net/furuyoni_commons_re.zip")
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(err)?;
        let mut buf = [0; DOWNLOAD_BUFFER_BYTES];
        let mut total = 0;
        let mut last = 0;
        let _ = app.emit("art-progress", 0);
        loop {
            let n = res.read(&mut buf).map_err(err)?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(err)?;
            total += n;
            if total - last >= PROGRESS_INTERVAL_BYTES {
                last = total;
                let _ = app.emit("art-progress", total / BYTES_PER_MIB);
            }
        }
        drop(out);
        File::open(p).map_err(err)?
    };
    let _ = app.emit("art-progress", EXTRACTING);
    let mut zip = zip::ZipArchive::new(file).map_err(err)?;
    let catalog: HashMap<String, Vec<String>> =
        serde_json::from_str(include_str!("../../data/card-names.json")).map_err(err)?;
    let mut aliases = HashMap::<String, Option<String>>::new();
    for (key, names) in &catalog {
        for name in names
            .iter()
            .filter(|s| !s.is_empty())
            .collect::<HashSet<_>>()
        {
            aliases
                .entry(name.to_lowercase())
                .and_modify(|k| *k = None)
                .or_insert_with(|| Some(key.clone()));
        }
    }
    let mut sizes = HashMap::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(err)?;
        let path = Path::new(f.name());
        if !image_path(path) || path.starts_with("__MACOSX") {
            continue;
        }
        let stem = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        let mut key = aliases
            .get(&stem)
            .cloned()
            .flatten()
            .unwrap_or_else(|| stem.replace(['.', '-'], "_"));
        if key == "na_01_yurina_o_n_5_s9_5" {
            key = "na_01_yurina_o_n_5_s9_2".into();
        }
        if !catalog.contains_key(&key) || sizes.get(&key).copied().unwrap_or(0) >= f.size() {
            continue;
        }
        let dest = dir.join(format!(
            "{}.{}",
            key,
            path.extension().unwrap().to_string_lossy()
        ));
        sizes.insert(key, f.size());
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).map_err(err)?;
        atomic(&dest, &bytes)?;
    }
    if sizes.is_empty() {
        return Err("No recognized cards in Commons archive".into());
    }
    let faces: HashMap<String, [f64; 2]> =
        serde_json::from_str(include_str!("../../data/faces.json")).map_err(err)?;
    for (key, [x, y]) in faces {
        let file = match key.as_str() {
            "15_a1" => "furuyoni_re/tarots/tarot_15_korunu_a1.png".into(),
            "19_a1" => "furuyoni_re/tarots/tarot_19_megumi_a1.png".into(),
            _ => format!("old_series/furuyoni_na/tarots/tarot_{key}.png"),
        };
        let Ok(mut f) = zip.by_name(&format!("furuyoni_commons_re/{file}")) else {
            continue;
        };
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).map_err(err)?;
        let im = image::load_from_memory(&bytes).map_err(err)?;
        let w = (im.width() * FACE_CROP_WIDTH / FACE_REFERENCE_WIDTH)
            .max(1)
            .min(im.height());
        let left = (im.width() as f64 * x / f64::from(FACE_REFERENCE_WIDTH) - w as f64 / 2.)
            .round()
            .clamp(0., (im.width() - w) as f64) as u32;
        let top = (im.height() as f64 * y / f64::from(FACE_REFERENCE_HEIGHT) - w as f64 / 2.)
            .round()
            .clamp(0., (im.height() - w) as f64) as u32;
        im.crop_imm(left, top, w, w)
            .thumbnail(PORTRAIT_SIZE_PX, PORTRAIT_SIZE_PX)
            .save(dir.join(format!("portrait_{key}.png")))
            .map_err(err)?;
    }
    atomic(&dir.join(".index-v3"), b"3")
}
