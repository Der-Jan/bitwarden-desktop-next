use std::path::PathBuf;
use windows_settings_sys::Win32::System::Registry::*;

/// App Paths covers custom installation directories and per-user installs.
pub(super) fn app_path(executable: &str) -> Option<PathBuf> {
    let key: Vec<u16> =
        format!("Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\{executable}\0")
            .encode_utf16()
            .collect();
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for view in [RRF_SUBKEY_WOW6464KEY, RRF_SUBKEY_WOW6432KEY] {
            let mut buffer = [0u16; 32768];
            let mut bytes = (buffer.len() * 2) as u32;
            let result = unsafe {
                RegGetValueW(
                    root,
                    key.as_ptr(),
                    std::ptr::null(),
                    RRF_RT_REG_SZ | view,
                    std::ptr::null_mut(),
                    buffer.as_mut_ptr().cast(),
                    &mut bytes,
                )
            };
            if result == 0 {
                let length = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
                let value = String::from_utf16_lossy(&buffer[..length]);
                let path = PathBuf::from(value.trim().trim_matches('"'));
                if path.is_file() {
                    return Some(path);
                }
            }
        }
    }
    None
}
