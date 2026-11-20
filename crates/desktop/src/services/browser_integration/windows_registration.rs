//! Explicit, reversible per-user Native Messaging registration in both views.
use super::{host::Config, registration::Browser, wire};
use crate::services::accounts::storage::{atomic_write, read_bounded};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
use windows_settings_sys::Win32::{Foundation::*, System::Registry::*};

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
struct Value {
    kind: u32,
    bytes: Vec<u8>,
}
#[derive(Serialize, Deserialize)]
struct Previous {
    key: String,
    view: u32,
    installed: Value,
    previous: Option<Value>,
}
type Records = BTreeMap<String, Previous>;
struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.0);
        }
    }
}
fn read(key: &str, view: u32) -> Result<Option<Value>, String> {
    let mut handle = std::ptr::null_mut();
    let key = wide(key);
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            0,
            KEY_QUERY_VALUE | view,
            &mut handle,
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if status != ERROR_SUCCESS {
        return Err("Cannot read browser registration; check Windows permissions or policy".into());
    }
    let handle = Key(handle);
    let mut kind = 0;
    let mut length = 0;
    let status = unsafe {
        RegQueryValueExW(
            handle.0,
            std::ptr::null(),
            std::ptr::null(),
            &mut kind,
            std::ptr::null_mut(),
            &mut length,
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if status != ERROR_SUCCESS || length > 128 * 1024 {
        return Err("Invalid browser registration value".into());
    }
    let mut bytes = vec![0; length as usize];
    let status = unsafe {
        RegQueryValueExW(
            handle.0,
            std::ptr::null(),
            std::ptr::null(),
            &mut kind,
            bytes.as_mut_ptr(),
            &mut length,
        )
    };
    if status != ERROR_SUCCESS {
        return Err("Browser registration changed while reading it".into());
    }
    bytes.truncate(length as usize);
    Ok(Some(Value { kind, bytes }))
}
fn write(key: &str, view: u32, value: Option<&Value>) -> Result<(), String> {
    let key = wide(key);
    let mut handle = std::ptr::null_mut();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE | view,
            std::ptr::null(),
            &mut handle,
            std::ptr::null_mut(),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(
            "Cannot register the browser for this Windows user; check permissions or policy".into(),
        );
    }
    let handle = Key(handle);
    let status = unsafe {
        match value {
            Some(value) => RegSetValueExW(
                handle.0,
                std::ptr::null(),
                0,
                value.kind,
                value.bytes.as_ptr(),
                value.bytes.len() as u32,
            ),
            None => RegDeleteValueW(handle.0, std::ptr::null()),
        }
    };
    if status != ERROR_SUCCESS && !(value.is_none() && status == ERROR_FILE_NOT_FOUND) {
        return Err("Could not update browser registration".into());
    }
    Ok(())
}
fn load(root: &Path) -> Result<Records, String> {
    let file = root.join("windows-registrations.json");
    if !file.exists() {
        return Ok(BTreeMap::new());
    }
    serde_json::from_slice(&read_bounded(&file, 8 * 1024 * 1024)?)
        .map_err(|_| "Invalid Windows browser registration backup".into())
}
fn save(root: &Path, records: &Records) -> Result<(), String> {
    let bytes =
        serde_json::to_vec(records).map_err(|_| "Cannot encode browser registration backup")?;
    if bytes.len() > 8 * 1024 * 1024 {
        return Err("Browser registration backup is too large".into());
    }
    atomic_write(root, "windows-registrations.json", &bytes)
        .map_err(|_| "Cannot preserve previous browser registration".into())
}

pub(super) fn helper(root: &Path) -> PathBuf {
    root.join("bitwarden-browser-proxy.exe")
}
pub(super) fn install(browser: Browser, pipe: &Path) -> Result<String, String> {
    let app = std::env::current_exe()
        .and_then(|path| path.canonicalize())
        .map_err(|_| "Cannot locate the desktop executable")?;
    let root = crate::paths::data_dir().join("browser-host");
    install_at(browser, pipe, &root, app)
}
pub(super) fn install_at(
    browser: Browser,
    pipe: &Path,
    root: &Path,
    app: PathBuf,
) -> Result<String, String> {
    let key = match browser {
        Browser::Edge => r"Software\Microsoft\Edge\NativeMessagingHosts\com.8bit.bitwarden",
        Browser::Chrome => r"Software\Google\Chrome\NativeMessagingHosts\com.8bit.bitwarden",
        Browser::Chromium => r"Software\Chromium\NativeMessagingHosts\com.8bit.bitwarden",
        Browser::Firefox => r"Software\Mozilla\NativeMessagingHosts\com.8bit.bitwarden",
        Browser::Helium => {
            return Err("Windows registration for Helium is not supported yet".into());
        }
    };
    let binary = std::fs::read(&app).map_err(|_| "Cannot read the desktop executable")?;
    let target = helper(&root);
    if std::fs::read(&target).ok().as_deref() != Some(binary.as_slice()) {
        atomic_write(&root, "bitwarden-browser-proxy.exe", &binary).map_err(
            |_| "Cannot update browser helper. Close the browser and retry registration.",
        )?;
    }
    let config = Config {
        app,
        pipe: pipe.into(),
    };
    atomic_write(
        &root,
        "bitwarden-browser-proxy.json",
        &serde_json::to_vec(&config).map_err(|_| "Invalid browser helper configuration")?,
    )
    .map_err(|_| "Cannot save browser helper configuration")?;
    let directory = root.join(match browser {
        Browser::Edge => "edge",
        Browser::Chrome => "chrome",
        Browser::Chromium => "chromium",
        Browser::Firefox => "firefox",
        Browser::Helium => unreachable!(),
    });
    let manifest_path = directory.join("com.8bit.bitwarden.json");
    let mut manifest = serde_json::json!({"name":"com.8bit.bitwarden","description":"Bitwarden native desktop unlock","path":target,"type":"stdio"});
    if browser == Browser::Firefox {
        manifest["allowed_extensions"] = serde_json::json!([wire::FIREFOX_ID]);
    } else {
        manifest["allowed_origins"] = serde_json::json!(
            wire::CHROMIUM_IDS
                .iter()
                .map(|id| format!("chrome-extension://{id}/"))
                .collect::<Vec<_>>()
        );
    }
    atomic_write(
        &directory,
        "com.8bit.bitwarden.json",
        &serde_json::to_vec_pretty(&manifest).map_err(|_| "Cannot encode native host manifest")?,
    )
    .map_err(|_| "Cannot save native host manifest")?;
    let text = manifest_path
        .to_str()
        .ok_or("Invalid browser manifest path")?;
    let installed = Value {
        kind: REG_SZ,
        bytes: wide(text).into_iter().flat_map(u16::to_le_bytes).collect(),
    };
    install_registry(&root, key, &installed)?;
    Ok(format!(
        "{} connected. Restart the browser, then enable browser unlock in the extension.",
        browser.label()
    ))
}
fn install_registry(root: &Path, key: &str, installed: &Value) -> Result<(), String> {
    let mut records = load(root)?;
    for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
        let id = format!("{view}:{key}");
        let current = read(key, view)?;
        if current.as_ref() != Some(installed) || !records.contains_key(&id) {
            records.insert(
                id,
                Previous {
                    key: key.into(),
                    view,
                    installed: installed.clone(),
                    previous: current,
                },
            );
            // Backup is durable before modifying either registry view.
            save(root, &records)?;
        }
        write(key, view, Some(installed))?;
    }
    Ok(())
}
pub(super) fn restore() -> Result<String, String> {
    let root = crate::paths::data_dir().join("browser-host");
    restore_at(&root)
}
pub(super) fn restore_at(root: &Path) -> Result<String, String> {
    let mut records = load(root)?;
    let mut restored = Vec::new();
    for (id, previous) in &records {
        if read(&previous.key, previous.view)?.as_ref() != Some(&previous.installed) {
            continue;
        }
        write(&previous.key, previous.view, previous.previous.as_ref())?;
        restored.push(id.clone());
    }
    for id in &restored {
        records.remove(id);
    }
    save(root, &records)?;
    Ok(format!(
        "Previous browser connections restored ({} registry views)",
        restored.len()
    ))
}

pub(super) fn check(root: &Path) -> Result<(), String> {
    let key = format!(
        r"Software\BitwardenDesktopNext\BrowserCheck\{}",
        uuid::Uuid::new_v4()
    );
    let original = Value {
        kind: REG_EXPAND_SZ,
        bytes: wide(r"%TEMP%\previous.json")
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect(),
    };
    let ours = Value {
        kind: REG_SZ,
        bytes: wide(r"C:\synthetic\current.json")
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect(),
    };
    let changed = Value {
        kind: REG_SZ,
        bytes: wide(r"C:\synthetic\external.json")
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect(),
    };
    let result = (|| {
        for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            write(&key, view, Some(&original))?;
        }
        install_registry(root, &key, &ours)?;
        install_registry(root, &key, &ours)?;
        restore_at(root)?;
        for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            if read(&key, view)?.as_ref() != Some(&original) {
                return Err("Previous registration was not preserved".into());
            }
        }
        install_registry(root, &key, &ours)?;
        for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            write(&key, view, Some(&changed))?;
        }
        restore_at(root)?;
        for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            if read(&key, view)?.as_ref() != Some(&changed) {
                return Err("External registration was overwritten".into());
            }
        }
        // Only this UUID-namespaced synthetic registry branch is touched.
        for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            write(&key, view, None)?;
        }
        std::fs::remove_file(root.join("windows-registrations.json"))
            .map_err(|_| "Cannot reset check backup")?;
        install_registry(root, &key, &ours)?;
        restore_at(root)?;
        for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            if read(&key, view)?.is_some() {
                return Err("New registration was not removed".into());
            }
        }
        Ok(())
    })();
    for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
        unsafe {
            RegDeleteKeyExW(HKEY_CURRENT_USER, wide(&key).as_ptr(), view, 0);
        }
    }
    result
}
