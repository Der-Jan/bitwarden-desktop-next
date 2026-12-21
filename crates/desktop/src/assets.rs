//! Compile-time embedded assets. All binary resources in one place.

#[cfg(test)]
pub const FONT_MEDIUM: &[u8] = include_bytes!("../../../assets/Inter/static/Inter_18pt-Medium.ttf");
#[cfg(test)]
pub const FONT_BOLD: &[u8] = include_bytes!("../../../assets/Inter/static/Inter_18pt-Bold.ttf");
pub const ICON_PNG: &[u8] = include_bytes!("../../../assets/icon.png");

/// Matches cargo-packager's desktop file basename so Wayland resolves our icon.
pub const DESKTOP_APP_ID: &str = "bitwarden-desktop-next";

/// Decode through our explicit codecs without enabling the image crate's default codecs.
pub fn window_icon() -> Option<std::sync::Arc<eframe::egui::IconData>> {
    static ICON: std::sync::OnceLock<Option<std::sync::Arc<eframe::egui::IconData>>> =
        std::sync::OnceLock::new();
    ICON.get_or_init(|| {
        let rgba = image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png)
            .ok()?
            .into_rgba8();
        let (width, height) = rgba.dimensions();
        Some(std::sync::Arc::new(eframe::egui::IconData {
            rgba: rgba.into_raw(),
            width,
            height,
        }))
    })
    .clone()
}

// Favicon fallback — rendered when a login cipher has no URI, the fetch is
// still pending, or the icon service returned an error.
pub const BWI_GLOBE_PNG: &[u8] = include_bytes!("../../../assets/bwi-globe.png");

// Original outlined Bitwarden wordmark; independent of UI/system fonts.
pub const PASSWORD_MANAGER_LOGO: &[u8] =
    include_bytes!("../../../assets/password-manager-logo.svg");

// Tray icon — per-OS for the best asset (ICO on Windows for multi-res,
// template PNG on macOS; Linux provides a symbolic SVG and monochrome fallback).
#[cfg(target_os = "windows")]
pub const TRAY_ICON: &[u8] = include_bytes!("../../../assets/tray/icon.ico");
#[cfg(target_os = "macos")]
pub const TRAY_ICON: &[u8] = include_bytes!("../../../assets/tray/icon-template.png");
#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
pub const TRAY_ICON: &[u8] = include_bytes!("../../../assets/tray/icon.png");

// Embedded UI symbols: independent of installed fonts and Unicode coverage.
pub const CHEVRON_RIGHT: (&str, &[u8]) = (
    "bytes://ui-chevron-right.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="m9 5 7 7-7 7" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub const CHEVRON_DOWN: (&str, &[u8]) = (
    "bytes://ui-chevron-down.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="m5 9 7 7 7-7" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub const SIDEBAR_EXPAND: (&str, &[u8]) = (
    "bytes://ui-sidebar-expand.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="m4 5 7 7-7 7 M13 5l7 7-7 7" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub const SIDEBAR_COLLAPSE: (&str, &[u8]) = (
    "bytes://ui-sidebar-collapse.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="m11 5-7 7 7 7 M20 5l-7 7 7 7" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub const VIEW_ALL: (&str, &[u8]) = (
    "bytes://ui-view_all.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M3 5h1m4 0h13M3 12h1m4 0h13M3 19h1m4 0h13" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub const FAVORITES: (&str, &[u8]) = (
    "bytes://ui-favorites.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M12 2l3.1 6.4 7 1-5.1 5 1.2 7-6.2-3.3-6.2 3.3 1.2-7-5.1-5 7-1Z" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub const DUPLICATES: (&str, &[u8]) = (
    "bytes://ui-duplicates.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M6 17H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1M10 8h10a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H10a1 1 0 0 1-1-1V9a1 1 0 0 1 1-1ZM12.5 13h5m-5 4h5" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub const EDIT_ITEM: (&str, &[u8]) = (
    "bytes://ui-edit_item.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M3 21l1-5L16 4q2-2 4 0t0 4L8 20l-5 1ZM14 6l4 4" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub const MOVE_TO_TRASH: (&str, &[u8]) = (
    "bytes://ui-move_to_trash.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M3 6h18M9 6V3h6v3M5 6l1 13q0 2 2 2h8q2 0 2-2l1-13M10 10v7m4-7v7" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub const RESTORE_ITEM: (&str, &[u8]) = (
    "bytes://ui-restore_item.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M9 4L3 10l6 6M3 10h11a7 7 0 0 1 7 7v3" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub const ARCHIVE_ITEM: (&str, &[u8]) = (
    "bytes://ui-archive_item.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M4 3h16q1 0 1 1v4H3V4q0-1 1-1ZM5 8v11q0 2 2 2h10q2 0 2-2V8M10 12h4" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub const UNARCHIVE_ITEM: (&str, &[u8]) = (
    "bytes://ui-unarchive_item.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M8 7l4-4 4 4M12 3v11M6 9H3v4h5m8 0h5V9h-3M5 13v6q0 2 2 2h10q2 0 2-2v-6" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub const COPY: (&str, &[u8]) = (
    "bytes://ui-copy.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><g fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="12" height="12" rx="2"/><path d="M15 5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2"/></g></svg>"#,
);
pub const SHOW_VALUE: (&str, &[u8]) = (
    "bytes://ui-show_value.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><g fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2 12Q12 -3 22 12Q12 27 2 12Z"/><circle cx="12" cy="12" r="3"/></g></svg>"#,
);
pub const HIDE_VALUE: (&str, &[u8]) = (
    "bytes://ui-hide_value.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><g fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 3l18 18M6 6.8Q3.5 9 2 12Q9 23 17 17.5M10 5Q17 4 22 12L19.5 15.5M10 10a3 3 0 0 0 4 4"/></g></svg>"#,
);
pub const SORT_ASCENDING: (&str, &[u8]) = (
    "bytes://ui-sort-ascending.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M12 20V4 M5 11l7-7 7 7" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub const SORT_DESCENDING: (&str, &[u8]) = (
    "bytes://ui-sort-descending.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M12 4v16 M5 13l7 7 7-7" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);

// Original outlined item-type graphics; no installed icon font required.
pub const ITEM_ALL: (&str, &[u8]) = (
    "bytes://item-all.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><g fill="none" stroke="white" stroke-width="1.7"><rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/></g></svg>"#,
);
pub const ITEM_LOGIN: (&str, &[u8]) = (
    "bytes://item-login.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><g fill="none" stroke="white" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M9.5 10H20.5L22.5 12L20 14.5L18.6 13L17.2 14.5L15.8 13L14.4 14.5L13 13H9.9A4.4 4.4 0 1 1 9.5 10Z"/><circle cx="5" cy="11.9" r="1.1" fill="white" stroke="none"/></g></svg>"#,
);
pub const ITEM_CARD: (&str, &[u8]) = (
    "bytes://item-card.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><g fill="none" stroke="white" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="5" width="20" height="14" rx="2"/><path d="M2 10h20M6 15h4"/></g></svg>"#,
);
pub const ITEM_IDENTITY: (&str, &[u8]) = (
    "bytes://item-identity.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><g fill="none" stroke="white" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="2" width="18" height="20" rx="2"/><circle cx="12" cy="8" r="3"/><path d="M6 18c0-6 12-6 12 0M9 22v-2m6 2v-2"/></g></svg>"#,
);
pub const ITEM_NOTE: (&str, &[u8]) = (
    "bytes://item-note.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><g fill="none" stroke="white" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M5 2h10l4 4v16H5zM15 2v5h4M8 11h8M8 15h8M8 19h5"/></g></svg>"#,
);
pub const ITEM_SSH: (&str, &[u8]) = (
    "bytes://item-ssh.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><g fill="none" stroke="white" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="4" width="20" height="16" rx="2"/><path d="m6 9 4 3-4 3m7 1h5"/></g></svg>"#,
);
pub const ITEM_BANK: (&str, &[u8]) = (
    "bytes://item-bank.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><g fill="none" stroke="white" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="m2 8 10-6 10 6H2m2 3v8m5-8v8m6-8v8m5-8v8M2 22h20M2 19h20"/></g></svg>"#,
);
pub const ITEM_LICENSE: (&str, &[u8]) = (
    "bytes://item-license.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><g fill="none" stroke="white" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="4" width="20" height="16" rx="2"/><circle cx="7" cy="10" r="2"/><path d="M4 16c0-4 6-4 6 0m3-7h6m-6 4h6m-6 4h4"/></g></svg>"#,
);
pub const ITEM_PASSPORT: (&str, &[u8]) = (
    "bytes://item-passport.svg",
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><g fill="none" stroke="white" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="2" width="16" height="20" rx="2"/><circle cx="12" cy="10" r="5"/><ellipse cx="12" cy="10" rx="2" ry="5"/><path d="M7 10h10m-8 9h6"/></g></svg>"#,
);
