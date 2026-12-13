use super::*;
use ring::signature::{UnparsedPublicKey, ED25519};
use semver::Version;
use std::{io::Read, process::Command, thread::sleep, time::Duration};

const RELEASES: &str = "https://github.com/amane-yurina/furuscope/releases";
pub fn latest_asset(name: &str) -> String {
    format!("{RELEASES}/latest/download/{name}")
}

fn versioned_exe(version: &str) -> String {
    format!("{RELEASES}/download/v{version}/furuscope.exe")
}
const KEY: Option<&str> = option_env!("FURUSCOPE_UPDATE_PUBLIC_KEY");
const MAX_EXECUTABLE_BYTES: u64 = 150 * 1024 * 1024;
const MAX_MANIFEST_BYTES: u64 = 16 * 1024;
const SHA256_HEX_LENGTH: usize = 64;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
const MANIFEST_TIMEOUT: Duration = Duration::from_secs(15);
const EXECUTABLE_TIMEOUT: Duration = Duration::from_secs(180);
const HELPER_POLL_ATTEMPTS: usize = 300;
const HELPER_POLL_INTERVAL: Duration = Duration::from_millis(50);
const PARENT_EXIT_TIMEOUT_MS: u32 = 30_000;
const REPLACE_ATTEMPTS: usize = 50;
const REPLACE_RETRY_INTERVAL: Duration = Duration::from_millis(100);
const STARTUP_POLL_ATTEMPTS: usize = 600;
const STARTUP_POLL_INTERVAL: Duration = Duration::from_millis(100);

pub fn portable() -> bool {
    use windows_sys::Win32::{
        Foundation::APPMODEL_ERROR_NO_PACKAGE, Storage::Packaging::Appx::GetCurrentPackageFullName,
    };
    // Only allow self-updates when Windows explicitly reports no package identity.
    let mut length = 0;
    unsafe {
        GetCurrentPackageFullName(&mut length, std::ptr::null_mut()) == APPMODEL_ERROR_NO_PACKAGE
    }
}

struct Package {
    version: String,
    manifest: Vec<u8>,
    bytes: Vec<u8>,
}
static PENDING: Mutex<Option<Package>> = Mutex::new(None);

fn verify(raw: &[u8], key: &str, current: &str) -> Result<Option<(String, String, u64)>> {
    let m: Value = serde_json::from_slice(raw).map_err(err)?;
    let field = |k: &str| m[k].as_str().ok_or_else(|| format!("Invalid {k}"));
    let v = field("version")?;
    let hash = field("sha256")?;
    let size = m["size"]
        .as_u64()
        .filter(|n| (1..=MAX_EXECUTABLE_BYTES).contains(n))
        .ok_or("Invalid size")?;
    let version = Version::parse(v).map_err(err)?;
    if !version.pre.is_empty()
        || !version.build.is_empty()
        || hash.len() != SHA256_HEX_LENGTH
        || !hash.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return Err("Invalid release".into());
    }
    let message = format!("furuscope-windows-x64\n{v}\n{size}\n{hash}");
    UnparsedPublicKey::new(&ED25519, STANDARD.decode(key).map_err(err)?)
        .verify(
            message.as_bytes(),
            &STANDARD.decode(field("signature")?).map_err(err)?,
        )
        .map_err(|_| "Invalid signature")?;
    Ok((version > Version::parse(current).map_err(err)?)
        .then(|| (v.to_owned(), hash.to_owned(), size)))
}

fn validate(bytes: &[u8], size: u64, hash: &str) -> Result<()> {
    if bytes.len() as u64 != size || format!("{:x}", Sha256::digest(bytes)) != hash {
        return Err("Invalid download".into());
    }
    Ok(())
}

fn download() -> Result<Option<Package>> {
    let key = KEY.ok_or("Unsigned build")?;
    download_release(key, env!("CARGO_PKG_VERSION"))
}

fn download_release(key: &str, current: &str) -> Result<Option<Package>> {
    let client = reqwest::blocking::Client::builder()
        .user_agent(concat!("furuscope/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .connect_timeout(CONNECT_TIMEOUT)
        .build()
        .map_err(err)?;
    let fetch = |url: String, max: u64, timeout: Duration| -> Result<Vec<u8>> {
        let mut data = Vec::new();
        client
            .get(url)
            .timeout(timeout)
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(err)?
            .take(max + 1)
            .read_to_end(&mut data)
            .map_err(err)?;
        if data.len() as u64 > max {
            return Err("Oversized download".into());
        }
        Ok(data)
    };
    let manifest = fetch(
        latest_asset("version.json"),
        MAX_MANIFEST_BYTES,
        MANIFEST_TIMEOUT,
    )?;
    let Some((version, hash, size)) = verify(&manifest, key, current)? else {
        return Ok(None);
    };
    // Pin the executable to the verified tag even if a newer release appears.
    let bytes = fetch(versioned_exe(&version), size, EXECUTABLE_TIMEOUT)?;
    validate(&bytes, size, &hash)?;
    Ok(Some(Package {
        version,
        manifest,
        bytes,
    }))
}

// Recheck on explicit requests so a withdrawn release isn't offered again.
pub fn check() -> Result<Option<String>> {
    if !portable() {
        return Ok(None);
    }
    let mut pending = PENDING.try_lock().map_err(err)?;
    *pending = download()?;
    Ok(pending.as_ref().map(|p| p.version.clone()))
}

pub fn install(app: tauri::AppHandle) -> Result<()> {
    if !portable() {
        return Err("Updates managed by Microsoft Store".into());
    }
    let mut pending = PENDING.try_lock().map_err(err)?;
    let pkg = pending.as_ref().ok_or("No pending update")?;
    let exe = std::env::current_exe().map_err(err)?;
    let dir = tempfile::Builder::new()
        .prefix(".furuscope-update-")
        .tempdir_in(exe.parent().unwrap())
        .map_err(err)?;
    let helper = dir.path().join("helper.exe");
    fs::copy(&exe, &helper).map_err(err)?;
    fs::write(dir.path().join("manifest"), &pkg.manifest).map_err(err)?;
    fs::write(dir.path().join("payload"), &pkg.bytes).map_err(err)?;
    let mut child = Command::new(helper)
        .arg("--apply-update")
        .arg(exe.file_name().unwrap())
        .arg(std::process::id().to_string())
        .spawn()
        .map_err(err)?;
    // Keep the original app open until the helper has checked the staged files.
    for _ in 0..HELPER_POLL_ATTEMPTS {
        if child.try_wait().map_err(err)?.is_some() {
            return Err("Update helper exited".into());
        }
        if dir.path().join("verified").exists() {
            break;
        }
        sleep(HELPER_POLL_INTERVAL);
    }
    if !dir.path().join("verified").exists() {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Update helper timed out".into());
    }
    let _ = dir.keep();
    *pending = None;
    app.exit(0);
    Ok(())
}

fn wait_parent(pid: u32) -> Result<()> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, WAIT_OBJECT_0},
        System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
    };
    // A parent that has already exited no longer has a process handle.
    unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if h.is_null() {
            return Ok(());
        }
        let status = WaitForSingleObject(h, PARENT_EXIT_TIMEOUT_MS);
        CloseHandle(h);
        if status != WAIT_OBJECT_0 {
            return Err("Parent still running".into());
        }
    }
    Ok(())
}

fn stage(path: &Path, bytes: &[u8]) -> Result<tempfile::NamedTempFile> {
    let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap()).map_err(err)?;
    file.write_all(bytes).map_err(err)?;
    file.as_file().sync_all().map_err(err)?;
    Ok(file)
}

fn replace(path: &Path, mut file: tempfile::NamedTempFile) -> Result<()> {
    for _ in 0..REPLACE_ATTEMPTS {
        match file.persist(path) {
            Ok(_) => return Ok(()),
            Err(e) => {
                file = e.file;
                sleep(REPLACE_RETRY_INTERVAL);
            }
        }
    }
    Err("Executable is locked".into())
}

fn apply() -> Result<()> {
    let helper = std::env::current_exe().map_err(err)?;
    let dir = helper.parent().unwrap();
    let name = std::env::args_os().nth(2).ok_or("Missing filename")?;
    if Path::new(&name).file_name() != Some(name.as_os_str())
        || !dir
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with(".furuscope-update-")
    {
        return Err("Invalid update path".into());
    }
    let target = dir.parent().unwrap().join(name);
    let old = fs::read(&helper).map_err(err)?;
    let raw = fs::read(dir.join("manifest")).map_err(err)?;
    let (_, hash, size) = verify(
        &raw,
        KEY.ok_or("Unsigned build")?,
        env!("CARGO_PKG_VERSION"),
    )?
    .ok_or("Stale update")?;
    let bytes = fs::read(dir.join("payload")).map_err(err)?;
    validate(&bytes, size, &hash)?;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join("verified"))
        .map_err(err)?;
    wait_parent(
        std::env::args()
            .nth(3)
            .ok_or("Missing pid")?
            .parse()
            .map_err(err)?,
    )?;
    if fs::read(&target).map_err(err)? != old {
        return Err("Original changed".into());
    }
    let launch = |flag: &str| {
        Command::new(&target)
            .arg(flag)
            .arg(dir)
            .arg(std::process::id().to_string())
            .spawn()
            .map_err(err)
    };
    let _ = fs::remove_file(dir.join("payload"));
    let result = swap(&target, &old, &bytes, || {
        let mut child = launch("--updated")?;
        for _ in 0..STARTUP_POLL_ATTEMPTS {
            if dir.join("ready").exists() {
                return Ok(());
            }
            if child.try_wait().map_err(err)?.is_some() {
                break;
            }
            sleep(STARTUP_POLL_INTERVAL);
        }
        if child.try_wait().map_err(err)?.is_none() {
            child.kill().map_err(err)?;
            child.wait().map_err(err)?;
        }
        Err("Startup failed".into())
    });
    if result.is_err() && fs::read(&target).map_err(err)? == old {
        launch("--update-failed")?;
    }
    result
}

fn swap(target: &Path, old: &[u8], new: &[u8], start: impl FnOnce() -> Result<()>) -> Result<()> {
    // Reserve space for recovery before touching the running version.
    let backup = stage(target, old)?;
    replace(target, stage(target, new)?)?;
    if let Err(e) = start() {
        replace(target, backup)?;
        return Err(e);
    }
    Ok(())
}

pub fn helper_mode() -> bool {
    if std::env::args_os().nth(1).as_deref() != Some(std::ffi::OsStr::new("--apply-update")) {
        return false;
    }
    if let Err(e) = apply() {
        eprintln!("Update failed: {e}");
    }
    true
}

pub fn ready() {
    let flag = std::env::args_os().nth(1);
    if !matches!(
        flag.as_ref().and_then(|s| s.to_str()),
        Some("--updated" | "--update-failed")
    ) {
        return;
    }
    let Some(dir) = std::env::args_os().nth(2).map(PathBuf::from) else {
        return;
    };
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    if dir.parent() != exe.parent()
        || !dir
            .file_name()
            .is_some_and(|s| s.to_string_lossy().starts_with(".furuscope-update-"))
        || !fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir() && !m.is_symlink())
    {
        return;
    }
    if fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join("ready"))
        .is_err()
    {
        return;
    }
    std::thread::spawn(move || {
        if let Some(pid) = std::env::args_os()
            .nth(3)
            .and_then(|s| s.to_str()?.parse().ok())
        {
            if wait_parent(pid).is_err() {
                return;
            }
            for file in ["helper.exe", "manifest", "payload", "ready", "verified"] {
                let _ = fs::remove_file(dir.join(file));
            }
            let _ = fs::remove_dir(dir);
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn github_release_paths() {
        assert_eq!(
            latest_asset("version.json"),
            "https://github.com/amane-yurina/furuscope/releases/latest/download/version.json"
        );
        assert_eq!(
            versioned_exe("1.2.3"),
            "https://github.com/amane-yurina/furuscope/releases/download/v1.2.3/furuscope.exe"
        );
    }

    #[test]
    #[ignore = "downloads and verifies the current public release without running it"]
    fn live_github_release() {
        let package = download_release(KEY.expect("Set FURUSCOPE_UPDATE_PUBLIC_KEY"), "0.0.0")
            .unwrap()
            .unwrap();
        println!(
            "Verified {} ({} bytes)",
            package.version,
            package.bytes.len()
        );
    }
    use super::*;
    const PUB: &str = "5GGAbk50vscowaCH8ls8c+UHsb/cXaa1Ab8Zv+YVOMk=";
    fn release() -> Value {
        json!({"version":"1.10.0","size":4,"sha256":"9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08","signature":"Tz8/vtCj8JkxjRar0aO/SUHdCzPqFbsCDOAUugndYaL1T4rQtkIXo6BbeXmhf/1JtWGVtarqP7kJJ94+pbElCQ=="})
    }
    #[test]
    fn signed_versions_and_download_integrity() {
        let raw = release().to_string();
        let (_, hash, size) = verify(raw.as_bytes(), PUB, "1.9.9").unwrap().unwrap();
        assert!(validate(b"test", size, &hash).is_ok());
        assert!(validate(b"fake", size, &hash).is_err());
        assert!(validate(b"tes", size, &hash).is_err());
        for current in ["1.10.0", "2.0.0"] {
            assert!(verify(raw.as_bytes(), PUB, current).unwrap().is_none())
        }
    }
    #[test]
    fn reject_manifest_changes() {
        for (key, value) in [
            ("version", json!("3.0.0")),
            ("size", json!(5)),
            ("signature", json!("bad")),
            ("sha256", json!("a".repeat(64))),
        ] {
            let mut m = release();
            m[key] = value;
            assert!(verify(m.to_string().as_bytes(), PUB, "1.0.0").is_err());
        }
    }
    #[test]
    fn rollback_and_success_keep_filename() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("후루 스코프.exe");
        fs::write(&target, b"old").unwrap();
        assert!(swap(&target, b"old", b"new", || {
            assert_eq!(fs::read(&target).unwrap(), b"new");
            Err("failed".into())
        })
        .is_err());
        assert_eq!(fs::read(&target).unwrap(), b"old");
        swap(&target, b"old", b"new", || Ok(())).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
