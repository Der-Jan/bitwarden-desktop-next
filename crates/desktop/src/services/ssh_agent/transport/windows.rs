//! Per-user named pipes with an explicit owner/SYSTEM DACL and no remote clients.
use super::{Shared, connection_loop};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::{
    net::windows::named_pipe::{NamedPipeServer, ServerOptions},
    sync::Semaphore,
    task::JoinSet,
};
use windows_settings_sys::Win32::{
    Foundation::*,
    Security::Authorization::*,
    Security::*,
    System::{Pipes::*, Threading::*},
};

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
struct Security(usize);
impl Drop for Security {
    fn drop(&mut self) {
        unsafe {
            LocalFree(self.0 as _);
        }
    }
}
fn user_sid() -> Result<String, &'static str> {
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err("Cannot inspect the current Windows user");
        }
        let token = Handle(token);
        let mut bytes = 0;
        GetTokenInformation(token.0, TokenUser, std::ptr::null_mut(), 0, &mut bytes);
        if bytes == 0 {
            return Err("Windows user SID is unavailable");
        }
        let mut storage = vec![0usize; (bytes as usize).div_ceil(std::mem::size_of::<usize>())];
        if GetTokenInformation(
            token.0,
            TokenUser,
            storage.as_mut_ptr().cast(),
            bytes,
            &mut bytes,
        ) == 0
        {
            return Err("Cannot read the Windows user SID");
        }
        let user = &*(storage.as_ptr().cast::<TOKEN_USER>());
        let mut text = std::ptr::null_mut();
        if ConvertSidToStringSidW(user.User.Sid, &mut text) == 0 {
            return Err("Cannot encode the Windows user SID");
        }
        let mut len = 0;
        while *text.add(len) != 0 {
            len += 1;
        }
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
        LocalFree(text.cast());
        Ok(sid)
    }
}
pub(crate) fn default_path() -> PathBuf {
    if let Some(path) = std::env::var_os("BITWARDEN_SSH_AUTH_SOCK") {
        return path.into();
    }
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    crate::paths::initialized_data_dir().hash(&mut hash);
    PathBuf::from(format!(
        r"\\.\pipe\bitwarden-desktop-next-ssh-{}-{:016x}",
        user_sid().unwrap_or_else(|_| "unavailable".into()),
        hash.finish()
    ))
}
impl Security {
    fn new() -> Result<Self, &'static str> {
        let sid = user_sid()?;
        let sddl: Vec<u16> = format!("O:{sid}D:P(A;;GA;;;{sid})(A;;GA;;;SY)\0")
            .encode_utf16()
            .collect();
        let mut descriptor = std::ptr::null_mut();
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                std::ptr::null_mut(),
            )
        } == 0
        {
            return Err("Cannot protect the SSH named pipe");
        }
        Ok(Self(descriptor as usize))
    }
    fn create(&self, path: &Path, first: bool) -> std::io::Result<NamedPipeServer> {
        let mut attributes = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.0 as _,
            bInheritHandle: 0,
        };
        unsafe {
            ServerOptions::new()
                .first_pipe_instance(first)
                .reject_remote_clients(true)
                .create_with_security_attributes_raw(
                    path,
                    (&mut attributes as *mut SECURITY_ATTRIBUTES).cast(),
                )
        }
    }
}
pub(crate) struct Listener {
    first: NamedPipeServer,
    path: PathBuf,
    security: Security,
}
pub(crate) struct SocketGuard;
pub(crate) fn bind(path: &Path) -> Result<(Listener, SocketGuard), &'static str> {
    if !path.to_string_lossy().starts_with(r"\\.\pipe\") {
        return Err("Windows SSH_AUTH_SOCK must be a local named-pipe path");
    }
    let security = Security::new()?;
    let first = security
        .create(path, true)
        .map_err(|_| "Cannot create the private SSH pipe; the path may already be in use")?;
    Ok((
        Listener {
            first,
            path: path.into(),
            security,
        },
        SocketGuard,
    ))
}
fn peer(server: &NamedPipeServer) -> Option<String> {
    use std::os::windows::io::AsRawHandle;
    unsafe {
        let mut pid = 0;
        if GetNamedPipeClientProcessId(server.as_raw_handle(), &mut pid) == 0 {
            return None;
        }
        let raw = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if raw.is_null() {
            return Some(format!("Local Windows process (PID {pid})"));
        }
        let process = Handle(raw);
        let mut path = vec![0u16; 32768];
        let mut length = path.len() as u32;
        let name = if QueryFullProcessImageNameW(process.0, 0, path.as_mut_ptr(), &mut length) != 0
        {
            PathBuf::from(String::from_utf16_lossy(&path[..length as usize]))
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        } else {
            "Local Windows process".into()
        };
        Some(format!(
            "{} (PID {pid})",
            crate::services::sdk::ssh_agent::clean_label(&name, 128)
        ))
    }
}
pub(crate) async fn serve(listener: Listener, shared: Arc<Shared>) {
    let Listener {
        mut first,
        path,
        security,
    } = listener;
    let slots = Arc::new(Semaphore::new(4));
    let mut tasks = JoinSet::new();
    loop {
        tokio::select! {
            result = first.connect() => {
                if result.is_err() { break; }
                // Keep an instance alive while making its replacement; never
                // leave the pipe name available for a different server to claim.
                let Ok(next) = security.create(&path, false) else { break; };
                let connected = std::mem::replace(&mut first, next);
                let Some(process) = peer(&connected) else { continue; };
                let Ok(permit) = slots.clone().try_acquire_owned() else { continue; };
                let shared = shared.clone();
                tasks.spawn(async move { let _permit = permit; connection_loop(connected, shared, process).await; });
            }
            _ = tasks.join_next(), if !tasks.is_empty() => {}
        }
    }
}
