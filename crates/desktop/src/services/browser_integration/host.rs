//! Windows native host and its per-user desktop binding.
use super::{windows, wire};
use std::{io, os::windows::io::AsRawHandle, path::PathBuf};
use tokio::net::windows::named_pipe::ClientOptions;

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Config {
    pub app: PathBuf,
    pub pipe: PathBuf,
    pub app_sha256: [u8; 32],
}

pub(super) fn digest(path: &std::path::Path) -> io::Result<[u8; 32]> {
    use sha2::Digest;
    let mut hash = sha2::Sha256::new();
    io::copy(&mut std::fs::File::open(path)?, &mut hash)?;
    Ok(hash.finalize().into())
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let current = std::env::current_exe()?.canonicalize()?;
    let bytes = super::private_files::read_bounded(&current.with_extension("json"), 65536)?;
    let config: Config = serde_json::from_slice(&bytes)?;
    let expected = config.app.canonicalize()?;
    if !config
        .pipe
        .to_string_lossy()
        .starts_with(r"\\.\pipe\bitwarden-desktop-browser-")
    {
        return Err("Invalid browser pipe".into());
    }
    let origin =
        origin(&std::env::args().skip(1).collect::<Vec<_>>()).ok_or("Invalid extension origin")?;
    let (browser_handle, browser) =
        windows::browser_process(std::process::id()).ok_or("Unrecognized browser process")?;
    if !windows::browser_stdio(browser_handle.id) {
        return Err("Native messaging pipes were not created by the browser".into());
    }
    if (browser.label == "Firefox") != (origin == wire::FIREFOX_ID) {
        return Err("Browser origin mismatch".into());
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let result = runtime.block_on(async {
        // Identification-level QoS prevents a fake server impersonating this host.
        let mut conn = ClientOptions::new()
            .security_qos_flags(0x0001_0000)
            .open(&config.pipe)?;
        let (_, desktop) = windows::pipe_peer(conn.as_raw_handle(), false)?;
        if desktop.path != expected || digest(&desktop.path)? != config.app_sha256 {
            return Err("Unrecognized desktop application".into());
        }
        wire::write_frame(
            &mut conn,
            &serde_json::to_vec(&serde_json::json!({"origin":origin}))?,
        )
        .await?;
        let (mut read, mut write) = tokio::io::split(conn);
        let to_browser = async {
            let mut output = tokio::io::stdout();
            while let Some(data) = wire::read_frame(&mut read).await? {
                wire::write_frame(&mut output, &data).await?;
            }
            Ok::<_, io::Error>(())
        };
        let to_app = async {
            let mut input = tokio::io::stdin();
            while let Some(data) = wire::read_frame(&mut input).await? {
                wire::write_frame(&mut write, &data).await?;
            }
            Ok::<_, io::Error>(())
        };
        tokio::select! { result=to_browser=>result?, result=to_app=>result? }
        drop(desktop);
        Ok::<_, Box<dyn std::error::Error>>(())
    });
    runtime.shutdown_background();
    result
}
fn origin(args: &[String]) -> Option<String> {
    let mut clean = Vec::new();
    let mut window = false;
    for arg in args {
        if let Some(value) = arg.strip_prefix("--parent-window=") {
            if window
                || value.is_empty()
                || !value.bytes().all(|b| b.is_ascii_digit())
                || value.parse::<u64>().is_err()
            {
                return None;
            }
            window = true;
        } else {
            clean.push(arg.clone());
        }
    }
    wire::extension_origin(&clean)
}

pub(super) fn check_origins() -> bool {
    let valid = format!("chrome-extension://{}/", wire::CHROMIUM_IDS[0]);
    origin(&[valid.clone(), "--parent-window=0".into()]).is_some()
        && origin(&[
            valid.clone(),
            "--parent-window=0".into(),
            "--parent-window=1".into(),
        ])
        .is_none()
        && origin(&[valid.clone(), "--parent-window=oops".into()]).is_none()
        && origin(&[valid, "unexpected".into()]).is_none()
        && origin(&["chrome-extension://unknown/".into()]).is_none()
        && origin(&[
            r"C:\synthetic\com.8bit.bitwarden.json".into(),
            wire::FIREFOX_ID.into(),
        ])
        .is_some()
}
