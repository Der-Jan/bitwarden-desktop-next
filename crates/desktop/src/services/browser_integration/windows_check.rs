//! Synthetic checks in the production EXE; never loads a vault profile.
use super::{host, windows, windows_registration, wire};
use std::{os::windows::io::AsRawHandle, path::Path};

pub(super) fn run() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("bw-browser-check-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&root)?;
    let result = check(&root).and_then(|_| {
        let args: Vec<_> = std::env::args_os().collect();
        if let Some(index) = args.iter().position(|value| value == "--browser-fixture") {
            let fixture = args.get(index + 1).ok_or("Missing fixture directory")?;
            check_browser(&root, Path::new(fixture))?;
        }
        Ok(())
    });
    if result.is_ok() {
        let _ = std::fs::remove_dir_all(&root);
    } else {
        eprintln!("Diagnostic files retained at {}", root.display());
    }
    result
}
fn check(root: &Path) -> Result<(), Box<dyn std::error::Error>> {
    if !host::check_origins() {
        return Err("Extension origin validation failed".into());
    }
    println!("Browser origin checks passed");
    windows_registration::check(root)?;
    println!("Windows registry backup/restore checks passed");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let security = windows::Security::new()?;
        let path = windows::pipe_path(root);
        if path == windows::pipe_path(&root.join("other-profile")) {
            return Err("Pipe profile isolation failed".into());
        }
        let mut server = security.server(&path, true)?;
        if security.server(&path, true).is_ok() {
            return Err("An active pipe was replaced".into());
        }
        let mut client = tokio::net::windows::named_pipe::ClientOptions::new().open(&path)?;
        tokio::time::timeout(std::time::Duration::from_secs(3), server.connect()).await??;
        let (client_pid, client_process) = windows::pipe_peer(server.as_raw_handle(), true)?;
        let (server_pid, server_process) = windows::pipe_peer(client.as_raw_handle(), false)?;
        if client_pid != std::process::id()
            || server_pid != std::process::id()
            || client_process.path != server_process.path
        {
            return Err("Pipe process verification failed".into());
        }
        wire::write_frame(&mut client, b"{}").await?;
        if wire::read_frame(&mut server).await?.as_deref() != Some(b"{}".as_slice()) {
            return Err("Native message framing failed".into());
        }
        Ok::<_, Box<dyn std::error::Error>>(())
    })?;
    println!("Private Windows pipe/process/framing checks passed");
    let app = std::env::current_exe()?.canonicalize()?;
    let edge = ["ProgramFiles(x86)", "ProgramFiles"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(|root| std::path::PathBuf::from(root).join("Microsoft/Edge/Application/msedge.exe"))
        .find(|path| path.is_file())
        .ok_or("Edge executable not found for signature check")?;
    if windows::browser_image(&edge).as_deref() != Some("Microsoft Edge") {
        return Err("Installed Edge signature/original-file check failed".into());
    }
    let shell = std::path::PathBuf::from(
        std::env::var_os("SystemRoot").ok_or("Windows directory unavailable")?,
    )
    .join("System32/cmd.exe")
    .canonicalize()?;
    let copied_shell = root.join("cmd.exe");
    std::fs::copy(&shell, &copied_shell)?;
    if !windows::system_shell(&shell) || windows::system_shell(&copied_shell.canonicalize()?) {
        return Err("System command-shell identity check failed".into());
    }
    println!("Windows system shell accepted and copied shell rejected");
    let spoof = root.join("msedge.exe");
    let system = std::path::PathBuf::from(
        std::env::var_os("SystemRoot").ok_or("Windows directory unavailable")?,
    );
    let shell_exe = system.join("System32/WindowsPowerShell/v1.0/powershell.exe");
    if windows::browser_image(&shell_exe).is_some() {
        return Err("Signed non-browser was accepted".into());
    }
    std::fs::copy(shell_exe, &spoof)?;
    if windows::browser_image(&spoof).is_some() {
        return Err("Renamed non-browser executable was accepted".into());
    }
    let renamed = root.join("chromium.exe");
    std::fs::copy(&edge, &renamed)?;
    if windows::browser_image(&renamed).is_some() {
        return Err("A renamed browser was accepted".into());
    }
    println!(
        "Signature and name checks accepted Edge and rejected renamed or non-browser executables"
    );
    let helper = root.join("bitwarden-browser-proxy.exe");
    let proxy = app.with_file_name("bitwarden-browser-proxy.exe");
    std::fs::copy(&proxy, &helper)?;
    if std::fs::metadata(&helper)?.len()
        >= std::fs::metadata(&app.with_file_name("bitwarden-desktop-next.exe"))?.len()
    {
        return Err("Browser helper is not a standalone relay".into());
    }
    let config = host::Config {
        app_sha256: host::digest(&app)?,
        app,
        pipe: windows::pipe_path(&root.join("rejection")),
    };
    std::fs::write(helper.with_extension("json"), serde_json::to_vec(&config)?)?;
    println!("Native host rejection fixture prepared");
    let _entered = runtime.enter();
    let rejection_security = windows::Security::new()?;
    let _rejection_pipe = rejection_security.server(&config.pipe, true)?;
    println!("Native host rejection pipe ready");
    let mut process = std::process::Command::new(&helper)
        .arg(format!("chrome-extension://{}/", wire::CHROMIUM_IDS[0]))
        .arg("--parent-window=0")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        if let Some(status) = process.try_wait()? {
            if status.code() != Some(1) {
                return Err("Unrecognized browser process was accepted".into());
            }
            break;
        }
        if std::time::Instant::now() >= until {
            let _ = process.kill();
            let _ = process.wait();
            return Err("Native host failed to exit".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    println!("Native host rejected an unrecognized calling process");
    Ok(())
}

// Explicit optional check using an isolated browser profile and a synthetic extension.
// The fixture never loads a vault or has any key-release handler.
fn check_browser(root: &Path, extension: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let (executable, key) = if let Some(path) = std::env::var_os("BW_FIXTURE_CHROMIUM") {
        (
            std::path::PathBuf::from(path),
            windows_registration::CHROMIUM,
        )
    } else {
        let edge = ["ProgramFiles(x86)", "ProgramFiles"]
            .into_iter()
            .filter_map(std::env::var_os)
            .map(|path| {
                std::path::PathBuf::from(path).join("Microsoft/Edge/Application/msedge.exe")
            })
            .find(|path| path.is_file())
            .ok_or("Edge is unavailable")?;
        (edge, windows_registration::EDGE)
    };
    let expected = windows::browser_image(&executable).ok_or("Invalid fixture browser")?;
    let app = std::env::current_exe()?.canonicalize()?;
    let pipe = windows::pipe_path(&root.join("edge-relay"));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let result = runtime.block_on(async {
        let security = windows::Security::new()?;
        let mut listener = security.server(&pipe, true)?;
        windows_registration::install_at(&[key], &pipe, root, &app)?;
        let profile = root.join("browser-profile");
        let errors = std::fs::File::create(root.join("browser.log"))?;
        let child = std::process::Command::new(&executable)
            .args([
                "--headless=new",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-gpu",
                "--enable-logging=stderr",
            ])
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg(format!(
                "--disable-extensions-except={}",
                extension.display()
            ))
            .arg(format!("--load-extension={}", extension.display()))
            .arg("about:blank")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(errors)
            .spawn()?;
        struct Browser(std::process::Child);
        impl Drop for Browser {
            fn drop(&mut self) {
                let _ = std::process::Command::new("taskkill.exe")
                    .args(["/PID", &self.0.id().to_string(), "/T", "/F"])
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
                let _ = self.0.wait();
            }
        }
        let _browser = Browser(child);
        tokio::time::timeout(std::time::Duration::from_secs(45), listener.connect()).await??;
        let (pid, helper) = windows::pipe_peer(listener.as_raw_handle(), true)?;
        let (_helper, _parent, browser) = windows::verify_helper(
            pid,
            helper,
            &root.join("bitwarden-browser-proxy.exe"),
            &windows::helper_hash(
                &std::env::current_exe()?.with_file_name("bitwarden-browser-proxy.exe"),
            )
            .ok_or("Missing relay")?,
        )
        .ok_or("Native host caller verification failed")?;
        if browser.label != expected || browser.executable != executable.canonicalize()? {
            return Err("Unexpected calling browser".into());
        }
        let hello = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            wire::read_frame(&mut listener),
        )
        .await??
        .ok_or("Missing browser hello")?;
        let hello: serde_json::Value = serde_json::from_slice(&hello)?;
        if hello["origin"] != format!("chrome-extension://{}", wire::CHROMIUM_IDS[0]) {
            return Err("Unexpected fixture origin".into());
        }
        wire::write_frame(&mut listener, br#"{"command":"connected"}"#).await?;
        let response = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            wire::read_frame(&mut listener),
        )
        .await??
        .ok_or("Missing native-messaging response")?;
        let response: serde_json::Value = serde_json::from_slice(&response)?;
        if response != serde_json::json!({"command":"browserIntegrationProbe","value":"synthetic"})
        {
            return Err("Unexpected native-messaging response".into());
        }
        println!("Real {expected} native-messaging relay and browser process verification passed");
        Ok::<_, Box<dyn std::error::Error>>(())
    });
    // Always undo the temporary native-host registration, including on timeout.
    // Keep the backup on disk if restoration itself fails.
    let restored = windows_registration::restore_at(root);
    restored?;
    result
}
