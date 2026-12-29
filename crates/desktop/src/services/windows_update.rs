//! Stable Windows updates. Never reuse an account client, identity or server CA.
use crate::services::accounts::proxy::Broker;
use reqwest_account::{Client, Url};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::Duration,
};

const API: &str = "https://api.github.com/repos/Der-Jan/bitwarden-desktop-next/releases/latest";
pub const RELEASES: &str = "https://github.com/Der-Jan/bitwarden-desktop-next/releases";
const INVALID: &str = "Invalid GitHub release information. Check the release page.";
const NETWORK: &str = "Could not reach GitHub. Check your connection and Windows proxy settings.";
const INTEGRITY: &str = "Update verification failed. Nothing was installed.";
const WRITE: &str = "Cannot save the update. Check free space and folder permissions.";
const MAX_EXE: usize = 128 * 1024 * 1024;
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Deserialize)]
struct Metadata {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    size: usize,
    digest: Option<String>,
}
pub struct Release {
    pub version: String,
    pub installed: bool,
    package: Asset,
    sums: Asset,
}

fn version(text: &str) -> Result<[u32; 3]> {
    let mut parts = text.split('.');
    let mut values = [0; 3];
    for value in &mut values {
        let part = parts.next().ok_or(INVALID)?;
        *value = part.parse().map_err(|_| INVALID)?;
        if value.to_string() != part {
            return Err(INVALID);
        }
    }
    if parts.next().is_some() {
        return Err(INVALID);
    }
    Ok(values)
}

fn parse(bytes: &[u8], current: &str, installed: bool) -> Result<Option<Release>> {
    let mut release: Metadata = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    let next = release.tag_name.strip_prefix('v').ok_or(INVALID)?;
    if release.draft || release.prerelease || version(next)? <= version(current)? {
        return Ok(None);
    }
    let suffix = if installed { "-setup" } else { "" };
    let name = format!("bitwarden-desktop-next-{next}-windows-x64{suffix}.exe");
    let mut take = |name: &str, limit: usize| {
        let index = release
            .assets
            .iter()
            .position(|a| a.name == name)
            .ok_or(INVALID)?;
        let asset = release.assets.swap_remove(index);
        if release.assets.iter().any(|a| a.name == name)
            || !(1..=limit).contains(&asset.size)
            || !asset
                .digest
                .as_deref()
                .and_then(|d| d.strip_prefix("sha256:"))
                .is_some_and(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
        {
            return Err(INVALID);
        }
        Ok(asset)
    };
    Ok(Some(Release {
        version: next.to_owned(),
        installed,
        package: take(&name, MAX_EXE)?,
        sums: take("SHA256SUMS", 64 * 1024)?,
    }))
}

async fn get(
    broker: &Broker,
    address: &str,
    limit: usize,
    output: &mut (dyn Write + Send),
) -> Result<usize> {
    let mut url = Url::parse(address).map_err(|_| INVALID)?;
    for hop in 0..=3 {
        // Only GitHub's release CDN may receive a redirected request. Re-evaluate
        // Windows proxy rules for each URL, without forwarding origin headers.
        if hop > 0
            && (url.scheme() != "https"
                || url.port().is_some()
                || !url.username().is_empty()
                || url.password().is_some()
                || !matches!(
                    url.host_str(),
                    Some("release-assets.githubusercontent.com" | "objects.githubusercontent.com")
                ))
        {
            return Err(INVALID);
        }
        let target = url.clone();
        let proxy = broker.clone();
        let client = tokio::task::spawn_blocking(move || {
            let builder = Client::builder()
                .https_only(true)
                .user_agent("Bitwarden-Desktop-Next-Update")
                .redirect(reqwest_account::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(if limit > 1024 * 1024 {
                    180
                } else {
                    20
                }));
            proxy
                .update_client(builder, &target)
                .map_err(|_| NETWORK)?
                .build()
                .map_err(|_| NETWORK)
        })
        .await
        .map_err(|_| NETWORK)??;
        let mut response = client.get(url).send().await.map_err(|_| NETWORK)?;
        if response.status().is_redirection() {
            if address == API {
                return Err(INVALID);
            }
            url = response
                .headers()
                .get("location")
                .and_then(|h| h.to_str().ok())
                .and_then(|s| Url::parse(s).ok())
                .ok_or(INVALID)?;
            continue;
        }
        match response.status().as_u16() {
            200 => (),
            403 | 429 => return Err("GitHub refused the request. Try again later."),
            404 => return Err("The GitHub release is unavailable."),
            _ => return Err(NETWORK),
        }
        if response.content_length().is_some_and(|n| n > limit as u64) {
            return Err(INVALID);
        }
        let mut received = 0;
        while let Some(chunk) = response.chunk().await.map_err(|_| NETWORK)? {
            if chunk.len() > limit - received {
                return Err(INVALID);
            }
            output.write_all(&chunk).map_err(|_| WRITE)?;
            received += chunk.len();
        }
        return Ok(received);
    }
    Err(INVALID)
}

pub async fn check(proxy: Broker) -> Result<Option<Release>> {
    let exe = std::env::current_exe()
        .and_then(fs::canonicalize)
        .map_err(|_| WRITE)?;
    let installed = dirs::data_local_dir()
        .ok_or(WRITE)?
        .join("Programs/Bitwarden Desktop Next/bitwarden-desktop-next.exe")
        .canonicalize()
        .is_ok_and(|p| p == exe);
    let mut metadata = Vec::new();
    get(&proxy, API, 1024 * 1024, &mut metadata).await?;
    parse(&metadata, env!("CARGO_PKG_VERSION"), installed)
}

impl Release {
    fn address(&self, asset: &Asset) -> String {
        format!("{RELEASES}/download/v{}/{}", self.version, asset.name)
    }

    pub async fn download(self, proxy: Broker) -> Result<Download> {
        let mut sums = Vec::new();
        get(&proxy, &self.address(&self.sums), self.sums.size, &mut sums).await?;
        if sums.len() != self.sums.size
            || self.sums.digest.as_ref() != Some(&format!("sha256:{:x}", Sha256::digest(&sums)))
        {
            return Err(INTEGRITY);
        }
        let digest = self
            .package
            .digest
            .as_deref()
            .and_then(|s| s.strip_prefix("sha256:"))
            .ok_or(INTEGRITY)?;
        let expected = format!("{digest}  {}", self.package.name);
        if std::str::from_utf8(&sums)
            .map_err(|_| INTEGRITY)?
            .lines()
            .filter(|s| s.ends_with(&self.package.name))
            .ne([expected.as_str()])
        {
            return Err(INTEGRITY);
        }
        let exe = std::env::current_exe().map_err(|_| WRITE)?;
        let dir = if self.installed {
            let dir = crate::paths::data_dir().join("updates");
            crate::services::private_files::private_dir(&dir).map_err(|_| WRITE)?;
            dir
        } else {
            exe.parent().ok_or(WRITE)?.to_owned()
        };
        let temp = dir.join(format!(".bw-{}.part", uuid::Uuid::new_v4()));
        let file = fs::File::create_new(&temp).map_err(|_| WRITE)?;
        let part = Partial(temp);
        let mut file = file;
        let size = get(
            &proxy,
            &self.address(&self.package),
            self.package.size,
            &mut file,
        )
        .await?;
        if size != self.package.size {
            return Err(INTEGRITY);
        }
        tokio::task::spawn_blocking(move || {
            file.sync_all().map_err(|_| WRITE)?;
            drop(file);
            // Preserve Windows Internet zone checks for downloaded executables.
            let mut zone = part.0.as_os_str().to_owned();
            zone.push(":Zone.Identifier");
            fs::write(zone, b"[ZoneTransfer]\r\nZoneId=3\r\n").map_err(|_| WRITE)?;
            let digest = self.package.digest.ok_or(INTEGRITY)?;
            // Read back and hash the staged file. Hold it against writes across the rename.
            let _guard = verified_file(&part.0, &digest, true)?;
            let path = if self.installed {
                // Keep one verified installer at most, even after cancelled upgrades.
                let installer = dir.join("bitwarden-desktop-next-windows-x64-setup.exe");
                fs::rename(&part.0, &installer).map_err(|_| WRITE)?;
                installer
            } else {
                replace_portable(&exe, &part.0)?;
                exe
            };
            Ok(Download {
                version: self.version,
                installed: self.installed,
                path,
                digest,
            })
        })
        .await
        .map_err(|_| WRITE)?
    }
}

struct Partial(PathBuf);
impl Drop for Partial {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn verified_file(path: &Path, digest: &str, moving: bool) -> Result<fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_settings_sys::Win32::Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ};
    let mut file = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | if moving { FILE_SHARE_DELETE } else { 0 })
        .open(path)
        .map_err(|_| WRITE)?;
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash).map_err(|_| INTEGRITY)?;
    if format!("sha256:{:x}", hash.finalize()) != digest {
        return Err(INTEGRITY);
    }
    Ok(file)
}

pub struct Download {
    pub version: String,
    pub installed: bool,
    path: PathBuf,
    digest: String,
}

fn backup(exe: &Path, id: uuid::Uuid) -> PathBuf {
    let mut path = exe.as_os_str().to_owned();
    path.push(format!(".{id}.bw-previous"));
    PathBuf::from(path)
}

fn marker(exe: &Path) -> String {
    use std::os::windows::ffi::OsStrExt;
    let bytes: Vec<u8> = exe
        .as_os_str()
        .encode_wide()
        .flat_map(u16::to_le_bytes)
        .collect();
    format!("update-{:x}.id", Sha256::digest(bytes))
}

fn replace_portable(exe: &Path, temp: &Path) -> Result<()> {
    // Limit cleanup to the exact backup generated by this installation.
    let id = uuid::Uuid::new_v4();
    let old = backup(exe, id);
    let data = crate::paths::data_dir();
    crate::services::private_files::atomic_write(&data, &marker(exe), id.as_bytes())
        .map_err(|_| WRITE)?;
    fs::rename(exe, &old).map_err(|_| WRITE)?;
    if fs::rename(temp, exe).is_err() {
        fs::rename(&old, exe).map_err(
            |_| "Update failed. Restore the original EXE from the adjacent .bw-previous file.",
        )?;
        return Err(WRITE);
    }
    Ok(())
}

pub fn clean_previous() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let record = crate::paths::data_dir().join(marker(&exe));
    let Ok(bytes) = crate::services::private_files::read_bounded(&record, 16) else {
        return;
    };
    let Ok(id) = uuid::Uuid::from_slice(&bytes) else {
        return;
    };
    let old = backup(&exe, id);
    if let Err(e) = fs::remove_file(old)
        && e.kind() != io::ErrorKind::NotFound
    {
        return;
    }
    let _ = fs::remove_file(record);
}

impl Download {
    pub fn launch(&self) -> Result<()> {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        // Hold the verified file open without write or delete sharing through ShellExecute.
        let _guard = verified_file(&self.path, &self.digest, false)?;
        let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
        let path = wide(&self.path);
        let dir = wide(self.path.parent().ok_or(WRITE)?);
        let null = std::ptr::null();
        let code = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                null,
                path.as_ptr(),
                null,
                dir.as_ptr(),
                SW_SHOWNORMAL,
            )
        };
        if code as isize <= 32 {
            return Err("Windows did not start the update. Check your Windows security settings.");
        }
        Ok(())
    }
}

static AFTER_EXIT: std::sync::OnceLock<Download> = std::sync::OnceLock::new();
pub fn launch_after_exit(download: Download) {
    let _ = AFTER_EXIT.set(download);
}
pub fn finish() {
    if let Some(download) = AFTER_EXIT.get()
        && let Err(message) = download.launch()
    {
        let message = format!("{message}\n\n{}", download.path.display());
        let wide: Vec<_> = message.encode_utf16().chain([0]).collect();
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
                std::ptr::null_mut(),
                wide.as_ptr(),
                windows_sys::w!("Bitwarden Desktop Next"),
                windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONERROR,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_release_only_and_no_downgrades() {
        assert!(version("1.10.0").unwrap() > version("1.9.9").unwrap());
        for v in ["1.0", "1.0.0-rc.2", "1.1.0/../x", "01.2.3", "1.1.1.1"] {
            assert!(version(v).is_err());
        }
        let asset = |name: &str| serde_json::json!({"name":name,"size":128,"digest":format!("sha256:{}", "a".repeat(64))});
        let mut meta = serde_json::json!({"tag_name":"v1.2.0","draft":false,"prerelease":false,
          "assets":[asset("SHA256SUMS"),asset("bitwarden-desktop-next-1.2.0-windows-x64.exe"),asset("bitwarden-desktop-next-1.2.0-windows-x64-setup.exe")]});
        let bytes = serde_json::to_vec(&meta).unwrap();
        for current in ["1.2.0", "1.3.0"] {
            assert!(parse(&bytes, current, true).unwrap().is_none());
        }
        for installed in [false, true] {
            let release = parse(&bytes, "1.1.0", installed).unwrap().unwrap();
            assert_eq!(release.package.name.ends_with("-setup.exe"), installed);
        }
        meta["assets"][2]["digest"] = serde_json::Value::Null;
        assert!(parse(&serde_json::to_vec(&meta).unwrap(), "1.1.0", true).is_err());
    }
}
