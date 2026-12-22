//! Windows pipe protection and OS-verified process identities.
use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
};
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use windows_settings_sys::Win32::{
    Foundation::*,
    Security::{Authorization::*, WinTrust::*, *},
    Storage::FileSystem::*,
    System::{
        Diagnostics::ToolHelp::*, Pipes::*, SystemInformation::GetSystemDirectoryW, Threading::*,
    },
};

fn wide(value: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    value.encode_wide().chain(Some(0)).collect()
}
fn owned(handle: HANDLE) -> io::Result<OwnedHandle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        Err(io::Error::last_os_error())
    } else {
        Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
    }
}
pub(super) fn sid(process: HANDLE) -> io::Result<String> {
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = owned(token)?;
        let mut bytes = 0;
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            std::ptr::null_mut(),
            0,
            &mut bytes,
        );
        if bytes == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut storage = vec![0usize; (bytes as usize).div_ceil(std::mem::size_of::<usize>())];
        if GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            storage.as_mut_ptr().cast(),
            bytes,
            &mut bytes,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let user = &*storage.as_ptr().cast::<TOKEN_USER>();
        let mut text = std::ptr::null_mut();
        if ConvertSidToStringSidW(user.User.Sid, &mut text) == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut len = 0;
        while *text.add(len) != 0 {
            len += 1;
        }
        let value = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
        LocalFree(text.cast());
        Ok(value)
    }
}
pub(super) fn pipe_path(root: &Path) -> PathBuf {
    use sha2::Digest;
    let hash = sha2::Sha256::digest(root.as_os_str().as_encoded_bytes());
    let suffix: String = hash[..16].iter().map(|b| format!("{b:02x}")).collect();
    let user = sid(unsafe { GetCurrentProcess() }).unwrap_or_else(|_| "unavailable".into());
    PathBuf::from(format!(
        r"\\.\pipe\bitwarden-desktop-browser-{user}-{suffix}"
    ))
}
pub(super) struct Security(usize);
impl Drop for Security {
    fn drop(&mut self) {
        unsafe {
            LocalFree(self.0 as _);
        }
    }
}
impl Security {
    pub(super) fn new() -> io::Result<Self> {
        let user = sid(unsafe { GetCurrentProcess() })?;
        let sddl = wide(std::ffi::OsStr::new(&format!(
            "O:{user}D:P(A;;GA;;;{user})(A;;GA;;;SY)"
        )));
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
            return Err(io::Error::last_os_error());
        }
        Ok(Self(descriptor as usize))
    }
    pub(super) fn server(&self, path: &Path, first: bool) -> io::Result<NamedPipeServer> {
        if !path.to_string_lossy().starts_with(r"\\.\pipe\") {
            return Err(io::Error::other("Expected a local browser pipe"));
        }
        let mut attrs = SECURITY_ATTRIBUTES {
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
                    (&mut attrs as *mut SECURITY_ATTRIBUTES).cast(),
                )
        }
    }
}
pub(super) struct Process {
    pub id: u32,
    _handle: OwnedHandle,
    pub path: PathBuf,
    created: u64,
}
impl Process {
    pub(super) fn open(pid: u32) -> io::Result<Self> {
        unsafe {
            let handle = owned(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid))?;
            if sid(handle.as_raw_handle())? != sid(GetCurrentProcess())? {
                return Err(io::Error::other("Wrong browser process user"));
            }
            let mut exit = 0;
            if GetExitCodeProcess(handle.as_raw_handle(), &mut exit) == 0 || exit != 259 {
                return Err(io::Error::other("Browser process exited"));
            }
            let mut buffer = vec![0u16; 32768];
            let mut size = buffer.len() as u32;
            if QueryFullProcessImageNameW(handle.as_raw_handle(), 0, buffer.as_mut_ptr(), &mut size)
                == 0
            {
                return Err(io::Error::last_os_error());
            }
            let mut created: FILETIME = std::mem::zeroed();
            let mut exited = created;
            let mut kernel = created;
            let mut user = created;
            if GetProcessTimes(
                handle.as_raw_handle(),
                &mut created,
                &mut exited,
                &mut kernel,
                &mut user,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            let path =
                PathBuf::from(String::from_utf16_lossy(&buffer[..size as usize])).canonicalize()?;
            Ok(Self {
                id: pid,
                _handle: handle,
                path,
                created: (u64::from(created.dwHighDateTime) << 32)
                    | u64::from(created.dwLowDateTime),
            })
        }
    }
}
pub(super) fn pipe_peer(handle: HANDLE, client: bool) -> io::Result<(u32, Process)> {
    let mut pid = 0;
    let ok = unsafe {
        if client {
            GetNamedPipeClientProcessId(handle, &mut pid)
        } else {
            GetNamedPipeServerProcessId(handle, &mut pid)
        }
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((pid, Process::open(pid)?))
}
fn parent_pid(pid: u32) -> Option<u32> {
    unsafe {
        let snapshot = owned(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)).ok()?;
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snapshot.as_raw_handle(), &mut entry);
        while ok != 0 {
            if entry.th32ProcessID == pid {
                return Some(entry.th32ParentProcessID);
            }
            ok = Process32NextW(snapshot.as_raw_handle(), &mut entry);
        }
        None
    }
}
pub(super) fn browser_image(path: &Path) -> Option<String> {
    let filename = path.file_name()?.to_str()?.to_ascii_lowercase();
    if !filename.ends_with(".exe") {
        return None;
    }
    unsafe {
        let path = wide(path.as_os_str());
        let mut file: WINTRUST_FILE_INFO = std::mem::zeroed();
        file.cbStruct = std::mem::size_of::<WINTRUST_FILE_INFO>() as u32;
        file.pcwszFilePath = path.as_ptr();
        let mut trust: WINTRUST_DATA = std::mem::zeroed();
        trust.cbStruct = std::mem::size_of::<WINTRUST_DATA>() as u32;
        trust.dwUIChoice = WTD_UI_NONE;
        trust.fdwRevocationChecks = WTD_REVOKE_NONE;
        trust.dwUnionChoice = WTD_CHOICE_FILE;
        trust.Anonymous.pFile = &mut file;
        trust.dwStateAction = WTD_STATEACTION_VERIFY;
        trust.dwProvFlags = WTD_CACHE_ONLY_URL_RETRIEVAL;
        let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        let status = WinVerifyTrust(
            INVALID_HANDLE_VALUE,
            &mut action,
            (&mut trust as *mut WINTRUST_DATA).cast(),
        );
        trust.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(
            INVALID_HANDLE_VALUE,
            &mut action,
            (&mut trust as *mut WINTRUST_DATA).cast(),
        );
        if status != 0 {
            return None;
        }
        let size = GetFileVersionInfoSizeW(path.as_ptr(), std::ptr::null_mut());
        if size == 0 || size > 1024 * 1024 {
            return None;
        }
        let mut bytes = vec![0u8; size as usize];
        if GetFileVersionInfoW(path.as_ptr(), 0, size, bytes.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let mut value = std::ptr::null_mut();
        let mut len = 0;
        let query = wide(std::ffi::OsStr::new(r"\VarFileInfo\Translation"));
        if VerQueryValueW(bytes.as_ptr().cast(), query.as_ptr(), &mut value, &mut len) == 0
            || len < 4
        {
            return None;
        }
        let language = std::ptr::read_unaligned(value.cast::<u16>());
        let page = std::ptr::read_unaligned(value.cast::<u16>().add(1));
        let field = |key: &str| {
            let query = wide(std::ffi::OsStr::new(&format!(
                r"\StringFileInfo\{language:04x}{page:04x}\{key}"
            )));
            let mut value = std::ptr::null_mut();
            let mut len = 0;
            if VerQueryValueW(bytes.as_ptr().cast(), query.as_ptr(), &mut value, &mut len) == 0
                || len == 0
            {
                return None;
            }
            let units = std::slice::from_raw_parts(value.cast::<u16>(), len as usize);
            String::from_utf16(units.strip_suffix(&[0]).unwrap_or(units)).ok()
        };
        // Apply the same rule before identifying any browser family.
        if !field("OriginalFilename")?.eq_ignore_ascii_case(&filename) {
            return None;
        }
        match filename.as_str() {
            "firefox.exe" => Some("Firefox".into()),
            "msedge.exe" => Some("Microsoft Edge".into()),
            // A matching filename alone would also admit signed non-browsers.
            _ if matches!(
                filename.as_str(),
                "chrome.exe" | "chromium.exe" | "helium.exe"
            ) || field("InternalName")?.eq_ignore_ascii_case("chrome_exe") =>
            {
                let product = field("ProductName")
                    .filter(|s| !s.is_empty() && s.len() <= 80 && !s.contains(char::is_control))
                    .unwrap_or(filename);
                Some(format!("{product} (Chromium)"))
            }
            _ => None,
        }
    }
}
pub(super) fn browser_process(pid: u32) -> Option<(Process, super::wire::BrowserProcess)> {
    let child = Process::open(pid).ok()?;
    let mut parent = Process::open(parent_pid(pid)?).ok()?;
    if parent.created > child.created {
        return None;
    }
    // Some browser versions launch EXE hosts through the system command shell.
    // Only the actual Windows system shell is accepted; stdio ownership is still bound
    // to the actual browser process by the native host.
    if parent
        .path
        .file_name()?
        .to_str()?
        .eq_ignore_ascii_case("cmd.exe")
    {
        if !system_shell(&parent.path) {
            return None;
        }
        let browser = Process::open(parent_pid(parent.id)?).ok()?;
        if browser.created > parent.created {
            return None;
        }
        parent = browser;
    }
    let label = browser_image(&parent.path)?;
    let identity = super::wire::BrowserProcess {
        label: label.into(),
        executable: parent.path.clone(),
    };
    Some((parent, identity))
}

// System cmd.exe is catalogue-signed and can report a localized Cmd.Exe.MUI
// original filename. Pin it to the OS-protected system directory returned by
// Windows, never an environment variable, PATH lookup, or a copied shell.
pub(super) fn system_shell(path: &Path) -> bool {
    let mut buffer = vec![0u16; 32768];
    let length = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) };
    if length == 0 || length as usize >= buffer.len() {
        return false;
    }
    let expected = PathBuf::from(String::from_utf16_lossy(&buffer[..length as usize]))
        .join("cmd.exe")
        .canonicalize();
    expected.is_ok_and(|expected| expected == path)
}

/// Anonymous stdio pipes are created by the browser before launching the host.
/// Binding to their kernel-reported owner also rejects simple parent-PID spoofing.
pub(super) fn browser_stdio(pid: u32) -> bool {
    let input = std::io::stdin();
    let output = std::io::stdout();
    [input.as_raw_handle(), output.as_raw_handle()]
        .into_iter()
        .all(|handle| {
            if unsafe { GetFileType(handle) } != FILE_TYPE_PIPE {
                return false;
            }
            let mut owner = 0;
            unsafe { GetNamedPipeServerProcessId(handle, &mut owner) != 0 && owner == pid }
        })
}

pub(super) fn installed_app() -> Option<PathBuf> {
    Some(dirs::data_local_dir()?.join("Programs/Bitwarden Desktop Next/bitwarden-desktop-next.exe"))
}

pub(super) fn installed_helper() -> Option<PathBuf> {
    static INSTALLED: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    INSTALLED
        .get_or_init(|| {
            let hash = option_env!("BW_PROXY_SHA256")?;
            if std::env::current_exe().ok()?.canonicalize().ok()?
                != installed_app()?.canonicalize().ok()?
            {
                return None;
            }
            let proxy = installed_app()?.with_file_name("bitwarden-browser-proxy.exe");
            (helper_hash(&proxy)? == hash).then_some(proxy)
        })
        .clone()
}

pub(super) fn helper_hash(path: &Path) -> Option<String> {
    use sha2::Digest;
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let mut hash = sha2::Sha256::new();
    io::copy(&mut std::fs::File::open(path).ok()?, &mut hash).ok()?;
    Some(format!("{:x}", hash.finalize()))
}

pub(super) fn verify_helper(
    pid: u32,
    helper: Process,
    expected: &Path,
    hash: &str,
) -> Option<(Process, Process, super::wire::BrowserProcess)> {
    if helper.path != expected.canonicalize().ok()? || helper_hash(&helper.path)? != hash {
        return None;
    }
    let (parent, browser) = browser_process(pid)?;
    Some((helper, parent, browser))
}
