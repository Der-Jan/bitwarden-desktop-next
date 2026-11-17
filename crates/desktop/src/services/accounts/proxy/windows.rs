//! Current-user Internet Settings, including PAC/WPAD. Called on blocking workers.
use super::{Endpoint, Route, routing};
use std::{ptr, sync::Mutex};
use windows_settings_sys::Win32::{
    Foundation::{GetLastError, GlobalFree},
    Networking::WinHttp::*,
};
use zeroize::Zeroizing;

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}
unsafe fn take_string(value: *mut u16) -> String {
    if value.is_null() {
        return String::new();
    }
    let mut len = 0;
    unsafe {
        while *value.add(len) != 0 {
            len += 1;
        }
        let result = String::from_utf16_lossy(std::slice::from_raw_parts(value, len));
        GlobalFree(value.cast());
        result
    }
}
// The opaque WinHTTP handle is owned here and accessed under Settings::session.
struct Session(usize);
impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0 as _);
        }
    }
}
pub(super) struct Settings {
    manual: Zeroizing<String>,
    bypass: Zeroizing<String>,
    pac: Zeroizing<String>,
    detect: bool,
    session: Mutex<Session>,
}
impl Settings {
    pub(super) fn load() -> Result<Self, ()> {
        let mut config: WINHTTP_CURRENT_USER_IE_PROXY_CONFIG = unsafe { std::mem::zeroed() };
        if unsafe { WinHttpGetIEProxyConfigForCurrentUser(&mut config) } == 0 {
            return Err(());
        }
        let (manual, bypass, pac) = unsafe {
            (
                take_string(config.lpszProxy),
                take_string(config.lpszProxyBypass),
                take_string(config.lpszAutoConfigUrl),
            )
        };
        let agent = wide("Bitwarden Native Desktop");
        let handle = unsafe {
            WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_NO_PROXY,
                ptr::null(),
                ptr::null(),
                0,
            )
        };
        if handle.is_null() {
            return Err(());
        }
        let session = Session(handle as usize);
        if unsafe { WinHttpSetTimeouts(handle, 5000, 10000, 10000, 10000) } == 0 {
            return Err(());
        }
        Ok(Self {
            manual: Zeroizing::new(manual),
            bypass: Zeroizing::new(bypass),
            pac: Zeroizing::new(pac),
            detect: config.fAutoDetect != 0,
            session: Mutex::new(session),
        })
    }
    pub(super) fn rows(&self) -> Vec<(String, String)> {
        let mut rows = vec![("Source".into(), "Windows Internet Settings".into())];
        let endpoint = routing::https_proxy(&self.manual)
            .map(|raw| {
                Endpoint::parse(raw.into())
                    .map(|e| e.display)
                    .unwrap_or_else(|_| "Invalid or unsupported HTTPS proxy".into())
            })
            .unwrap_or_else(|| "Direct connection".into());
        rows.push(("Manual HTTPS proxy".into(), endpoint));
        rows.push((
            "Automatically detect settings".into(),
            if self.detect { "On" } else { "Off" }.into(),
        ));
        if !self.pac.is_empty() {
            rows.push(("Setup script".into(), "Enabled".into()));
        }
        if !self.bypass.is_empty() {
            rows.push((
                "Exceptions".into(),
                self.bypass
                    .split(';')
                    .map(|p| {
                        if p.contains('@') || p.contains("://") || p.chars().any(char::is_control) {
                            "[invalid exception]"
                        } else {
                            p
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(";"),
            ));
        }
        rows
    }
    fn manual_route(&self, url: &url::Url, proxy: &str, bypass: &str) -> Result<Route, String> {
        let endpoint = if routing::bypass(
            bypass,
            url.host_str().ok_or("Invalid proxy target")?,
            url.port_or_known_default().unwrap_or(443),
        ) {
            None
        } else {
            routing::https_proxy(proxy)
                .map(|p| {
                    Endpoint::parse(p.into())
                        .map_err(|_| "The Windows HTTPS proxy is invalid or unsupported".to_owned())
                })
                .transpose()?
        };
        Ok(Route {
            endpoint,
            bypass: Zeroizing::default(),
        })
    }
    pub(super) fn resolve(&self, url: &url::Url) -> Result<Route, String> {
        if self.detect || !self.pac.is_empty() {
            let session = self
                .session
                .lock()
                .map_err(|_| "Windows proxy resolver unavailable")?;
            let pac = wide(&self.pac);
            // HTTPS PAC evaluation uses only the origin, as browsers do. Never
            // expose notification access tokens or other query values to PAC.
            let mut origin = url.clone();
            origin.set_path("/");
            origin.set_query(None);
            origin.set_fragment(None);
            let target = wide(origin.as_str());
            let mut options: WINHTTP_AUTOPROXY_OPTIONS = unsafe { std::mem::zeroed() };
            if !self.pac.is_empty() {
                options.dwFlags = WINHTTP_AUTOPROXY_CONFIG_URL;
                options.lpszAutoConfigUrl = pac.as_ptr();
            } else {
                options.dwFlags = WINHTTP_AUTOPROXY_AUTO_DETECT;
                options.dwAutoDetectFlags =
                    WINHTTP_AUTO_DETECT_TYPE_DHCP | WINHTTP_AUTO_DETECT_TYPE_DNS_A;
            }
            let mut info: WINHTTP_PROXY_INFO = unsafe { std::mem::zeroed() };
            let success = unsafe {
                WinHttpGetProxyForUrl(session.0 as _, target.as_ptr(), &mut options, &mut info)
            };
            if success != 0 {
                let (proxy, bypass) = unsafe {
                    (
                        take_string(info.lpszProxy),
                        take_string(info.lpszProxyBypass),
                    )
                };
                if info.dwAccessType == WINHTTP_ACCESS_TYPE_NO_PROXY {
                    return Ok(Route {
                        endpoint: None,
                        bypass: Zeroizing::default(),
                    });
                }
                if info.dwAccessType != WINHTTP_ACCESS_TYPE_NAMED_PROXY || proxy.is_empty() {
                    return Err("Windows returned an unsupported proxy configuration".into());
                }
                return self.manual_route(url, &proxy, &bypass);
            }
            let error = unsafe { GetLastError() };
            // No WPAD service on an ordinary home network is normal. A broken
            // explicitly configured PAC script must not silently become DIRECT.
            if !self.pac.is_empty() || error != ERROR_WINHTTP_AUTODETECTION_FAILED {
                return Err("Windows could not resolve the automatic proxy. Check Internet Settings and the setup script, then retry.".into());
            }
        }
        self.manual_route(url, &self.manual, &self.bypass)
    }
}
