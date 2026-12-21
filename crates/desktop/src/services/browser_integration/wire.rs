//! Bounded browser Native Messaging framing. No tracing or stdout diagnostics.
use std::io;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
pub const MAX_FRAME: usize = 1024 * 1024;
pub const FIREFOX_ID: &str = "{446900e4-71c2-419f-a6a7-df9c091e268b}";
pub const CHROMIUM_IDS: &[&str] = &[
    "nngceckbapebfimnlniiiahkandclblb",
    "hccnnhgbibccigepcmlgppchkpfdophk",
    "jbkfoedolllekgbhcbcoahefnbanhhlh",
    "ccnckbpmaceehanjmeomladnmlffdjgn",
];
pub async fn read_frame(reader: &mut (impl AsyncRead + Unpin)) -> io::Result<Option<Vec<u8>>> {
    let mut header = [0; 4];
    if reader.read(&mut header[..1]).await? == 0 {
        return Ok(None);
    }
    reader.read_exact(&mut header[1..]).await?;
    let size = u32::from_ne_bytes(header) as usize;
    if size == 0 || size > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid native message size",
        ));
    }
    let mut data = vec![0; size];
    reader.read_exact(&mut data).await?;
    Ok(Some(data))
}
pub async fn write_frame(writer: &mut (impl AsyncWrite + Unpin), data: &[u8]) -> io::Result<()> {
    if data.is_empty() || data.len() > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid native message size",
        ));
    }
    writer.write_all(&(data.len() as u32).to_ne_bytes()).await?;
    writer.write_all(data).await?;
    writer.flush().await
}
pub fn extension_origin(args: &[String]) -> Option<String> {
    match args {
        [origin]
            if CHROMIUM_IDS.iter().any(|id| {
                origin == &format!("chrome-extension://{id}/")
                    || origin == &format!("chrome-extension://{id}")
            }) =>
        {
            Some(origin.trim_end_matches('/').into())
        }
        [manifest, id]
            if id == FIREFOX_ID
                && std::path::Path::new(manifest)
                    .file_name()
                    .is_some_and(|n| n == "com.8bit.bitwarden.json") =>
        {
            Some(FIREFOX_ID.into())
        }
        _ => None,
    }
}
pub struct BrowserProcess {
    pub label: String,
    pub executable: std::path::PathBuf,
}
#[cfg(target_os = "linux")]
pub fn browser_process(pid: u32) -> Option<BrowserProcess> {
    use std::os::unix::fs::MetadataExt;
    let proc = std::path::PathBuf::from(format!("/proc/{pid}"));
    let stat = std::fs::read_to_string(proc.join("stat")).ok()?;
    let parent: u32 = stat
        .rsplit_once(") ")?
        .1
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()?;
    let exe = std::fs::read_link(format!("/proc/{parent}/exe"))
        .ok()?
        .canonicalize()
        .ok()?;
    let metadata = std::fs::metadata(&exe).ok()?;
    if metadata.uid() != 0 || metadata.mode() & 0o022 != 0 {
        return None;
    }
    let label = match exe.file_name()?.to_str()? {
        "firefox" | "firefox-bin" | "firefox-esr" => "Firefox",
        "chrome" | "chromium" | "chromium-browser" => "Chrome / Chromium",
        "brave" | "brave-browser" => "Brave",
        "vivaldi-bin" => "Vivaldi",
        "msedge" => "Microsoft Edge",
        "helium" => "Helium",
        "opera" => "Opera",
        _ => return None,
    };
    Some(BrowserProcess {
        label: label.into(),
        executable: exe,
    })
}

#[cfg(windows)]
pub fn browser_process(pid: u32) -> Option<BrowserProcess> {
    super::windows::browser_process(pid).map(|(_, browser)| browser)
}

#[cfg(unix)]
pub fn socket_path(data: &std::path::Path) -> std::path::PathBuf {
    use sha2::{Digest, Sha256};
    use std::os::unix::ffi::OsStrExt;
    use std::path::PathBuf;
    let hash = Sha256::digest(data.as_os_str().as_bytes());
    let suffix: String = hash[..8].iter().map(|b| format!("{b:02x}")).collect();
    let directory = std::env::var_os("XDG_RUNTIME_DIR")
        .map(|path| PathBuf::from(path).join("bitwarden-desktop-next"))
        .unwrap_or_else(|| {
            std::env::temp_dir().join(format!("bitwarden-desktop-next-{}", unsafe {
                libc::geteuid()
            }))
        });
    directory.join(format!("browser-{suffix}.sock"))
}
