use super::{atomic, err, Result, Store};
use reqwest::blocking::Client;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::LazyLock,
    time::Duration,
};
use tauri::{AppHandle, Manager, State};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_IMAGE_BYTES: u64 = 8 * 1024 * 1024;
const MANIFEST: &[u8] = include_bytes!("../../data/card-artwork-ko.json");
static ART: LazyLock<Value> = LazyLock::new(|| serde_json::from_slice(MANIFEST).unwrap());
static CLIENT: LazyLock<Result<Client>> = LazyLock::new(|| {
    Client::builder()
        .timeout(DOWNLOAD_TIMEOUT)
        .connect_timeout(CONNECT_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(err)
});

fn matches_image(code: &str, bytes: &[u8]) -> bool {
    ART["hashes"][code] == format!("{:x}", Sha256::digest(bytes))
}

fn cached(dir: &Path) -> HashMap<String, PathBuf> {
    let mut files = HashMap::new();
    for code in ART["cards"].as_object().unwrap().keys() {
        let path = dir.join(format!("{code}.webp"));
        if fs::read(&path).is_ok_and(|data| matches_image(code, &data)) {
            files.insert(code.clone(), path);
        }
    }
    files
}

#[tauri::command]
pub async fn korean_files(app: AppHandle, s: State<'_, Store>) -> Result<HashMap<String, PathBuf>> {
    let dir = s.root.join("artwork/ko");
    tauri::async_runtime::spawn_blocking(move || {
        fs::create_dir_all(&dir).map_err(err)?;
        let manifest = dir.join("manifest.json");
        if fs::read(&manifest).ok().as_deref() != Some(MANIFEST) {
            atomic(&manifest, MANIFEST)?;
        }
        let mut files = cached(&dir);
        files.retain(|_, path| app.asset_protocol_scope().allow_file(path).is_ok());
        Ok(files)
    })
    .await
    .map_err(err)?
}

fn download(dir: &Path, code: &str) -> Result<PathBuf> {
    let source = ART["cards"][code].as_str().ok_or("Unknown Korean card")?;
    let path = dir.join(format!("{code}.webp"));
    let response = CLIENT
        .as_ref()
        .map_err(Clone::clone)?
        .get(format!("https://yonicodex.com/cards/{source}.webp"))
        .send()
        .map_err(|_| "offline")?;
    if response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS
        || response.status().is_server_error()
    {
        return Err("offline".into());
    }
    let mut data = Vec::new();
    response
        .error_for_status()
        .map_err(err)?
        .take(MAX_IMAGE_BYTES)
        .read_to_end(&mut data)
        .map_err(err)?;
    // The URL may be reused for a different printing between app releases.
    if !matches_image(code, &data) {
        return Err(format!("Unverified Korean image: {code}"));
    }
    image::load_from_memory_with_format(&data, image::ImageFormat::WebP).map_err(err)?;
    atomic(&path, &data)?;
    Ok(path)
}

#[tauri::command]
pub async fn install_korean_card(
    app: AppHandle,
    s: State<'_, Store>,
    code: String,
) -> Result<PathBuf> {
    let dir = s.root.join("artwork/ko");
    tauri::async_runtime::spawn_blocking(move || {
        let path = download(&dir, &code)?;
        app.asset_protocol_scope().allow_file(&path).map_err(err)?;
        Ok(path)
    })
    .await
    .map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unmapped_and_corrupt_files() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        assert!(download(dir, "../unknown").is_err());
        fs::write(dir.join("na_01_yurina_o_n_1.webp"), b"broken").unwrap();
        assert!(cached(dir).is_empty());
    }

    #[test]
    #[ignore = "downloads one normal and one patched card from YoniCodex"]
    fn live_korean_download() {
        let tmp = tempfile::tempdir().unwrap();
        for code in ["na_01_yurina_o_n_1", "re_01_yurina_a2_n_2_s1_2"] {
            let file = download(tmp.path(), code).unwrap();
            assert_eq!(cached(tmp.path()).get(code), Some(&file));
        }
    }

    #[test]
    #[ignore = "requires the web project's YoniCodex sync cache"]
    fn verify_korean_sources() {
        let tmp = tempfile::tempdir().unwrap();
        let sources = Path::new("../../furuyoni-server/web/target/yonicodex");
        for (code, source) in ART["cards"].as_object().unwrap() {
            let stem = source.as_str().unwrap().replace('/', "_");
            let data = fs::read(sources.join(format!("{stem}.webp"))).unwrap();
            assert!(matches_image(code, &data), "{code}");
            image::load_from_memory_with_format(&data, image::ImageFormat::WebP).unwrap();
            atomic(&tmp.path().join(format!("{code}.webp")), &data).unwrap();
        }
        assert_eq!(cached(tmp.path()).len(), 251);
    }
}
