//! Only packaged inside Windows Setup and its uninstaller.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
#[path = "../services/browser_integration/browsers.rs"]
mod browsers;
#[cfg(windows)]
#[path = "../services/browser_integration/host.rs"]
mod host;
#[cfg(windows)]
#[path = "../services/browser_integration/installed.rs"]
mod installed;
#[cfg(windows)]
#[path = "../services/private_files.rs"]
mod private_files;
#[cfg(windows)]
#[path = "../services/browser_integration/windows.rs"]
mod windows;
#[cfg(windows)]
#[path = "../services/browser_integration/windows_check.rs"]
mod windows_check;
#[cfg(windows)]
#[path = "../services/browser_integration/windows_registration.rs"]
mod windows_registration;
#[cfg(windows)]
#[path = "../services/browser_integration/wire.rs"]
mod wire;

#[cfg(windows)]
fn main() {
    let result = match std::env::args().nth(1).as_deref() {
        Some("--install") => windows_registration::setup(true),
        Some("--restore") => windows_registration::setup(false),
        Some("--check-windows-browser") => windows_check::run().map_err(|e| e.to_string()),
        _ => Err("Invalid setup operation".into()),
    };
    if let Err(message) = result {
        eprintln!("{message}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("This installer component requires Windows.");
    std::process::exit(1);
}
