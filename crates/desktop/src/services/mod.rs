//! Platform + stateful cross-view services.
//!
//! Constructed once in `App::new`, consumed by views via `UpdateCtx`. Services
//! may not import from `views/`, `components/`, or `app/`.

pub mod accounts;
pub mod autostart;
pub mod broadcast_stream;
pub mod browser_integration;
pub mod clipboard;
pub mod cursor_monitor;
pub mod desktop_appearance;
pub mod duplicate_merge;
pub mod favicon;
pub mod global_hotkey;
pub mod i18n;
pub mod instance_lock;
pub mod menu;
pub mod preferences;
pub mod screenshot_protection;
pub mod sdk;
pub mod search;
pub mod session_timeout;
pub mod settings;
pub mod tray;

pub mod vault_sort;

pub mod vault_navigation;

pub mod ssh_agent;

pub mod uri_matching;

#[cfg(windows)]
pub(crate) mod windows_hello;
#[cfg(windows)]
pub(crate) mod windows_update;

#[cfg(windows)]
mod windows_public_suffix;

#[cfg(not(windows))]
use psl::domain_str as registrable_domain;
#[cfg(windows)]
use windows_public_suffix::domain_str as registrable_domain;

pub(crate) mod private_files;
