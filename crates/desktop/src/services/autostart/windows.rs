use std::{
    ffi::{OsStr, OsString},
    fs,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr,
};
use windows::{
    Win32::{
        Foundation::RPC_E_CHANGED_MODE,
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize, IPersistFile, STGM_READ,
        },
        UI::Shell::{
            FOLDERID_Startup, IShellLinkW, KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath, SLGP_RAWPATH,
            ShellLink,
        },
    },
    core::{Interface, PCWSTR},
};

const FILE: &str = "Bitwarden [Next].lnk";
const OWNER: &str = "Bitwarden Native Desktop Autostart";

struct Apartment(bool);
impl Apartment {
    fn enter() -> Result<Self, String> {
        let status = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if status == RPC_E_CHANGED_MODE {
            return Ok(Self(false));
        }
        status.ok().map_err(|error| error.to_string())?;
        Ok(Self(true))
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn wide(path: &OsStr) -> Vec<u16> {
    path.encode_wide().chain(Some(0)).collect()
}

fn startup_folder() -> Result<PathBuf, String> {
    let path = unsafe { SHGetKnownFolderPath(&FOLDERID_Startup, KF_FLAG_DONT_VERIFY, None) }
        .map_err(|error| format!("Cannot locate the Windows Startup folder: {error}"))?;
    let folder = unsafe { OsString::from_wide(path.as_wide()) };
    unsafe { CoTaskMemFree(Some(path.0.cast())) };
    Ok(PathBuf::from(folder))
}

fn new_link() -> windows::core::Result<IShellLinkW> {
    unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }
}

fn read_link(path: &Path) -> Result<Option<IShellLinkW>, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if !metadata.is_file() => {
            return Err("The Windows autostart entry must be a regular shortcut.".into());
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("Cannot read the Windows autostart entry: {error}")),
    }
    let filename = wide(path.as_os_str());
    let link = new_link().map_err(|error| error.to_string())?;
    let file: IPersistFile = link.cast().map_err(|error| error.to_string())?;
    unsafe { file.Load(PCWSTR(filename.as_ptr()), STGM_READ) }
        .map_err(|error| format!("Cannot read the Windows autostart shortcut: {error}"))?;
    Ok(Some(link))
}

fn owned(link: &IShellLinkW) -> bool {
    let mut buffer = [0; 256];
    unsafe { link.GetDescription(&mut buffer) }.is_ok()
        && buffer
            .split(|&v| v == 0)
            .next()
            .is_some_and(|text| text.iter().copied().eq(OWNER.encode_utf16()))
}

fn points_to(link: &IShellLinkW, exe: &Path) -> bool {
    let mut buffer = vec![0; 32_768];
    if unsafe { link.GetPath(&mut buffer, ptr::null_mut(), SLGP_RAWPATH.0 as u32) }.is_err() {
        return false;
    }
    let length = buffer.iter().position(|&v| v == 0).unwrap_or(buffer.len());
    let target = PathBuf::from(OsString::from_wide(&buffer[..length]));
    target == exe
        || fs::canonicalize(target)
            .ok()
            .zip(fs::canonicalize(exe).ok())
            .is_some_and(|(target, exe)| target == exe)
}

fn executable() -> Result<PathBuf, String> {
    std::env::current_exe()
        .map_err(|error| format!("Cannot locate the current Bitwarden executable: {error}"))
}

pub fn enabled() -> Result<bool, String> {
    let _apartment = Apartment::enter()?;
    let path = startup_folder()?.join(FILE);
    let exe = executable()?;
    Ok(read_link(&path)?.is_some_and(|link| owned(&link) && points_to(&link, &exe)))
}

pub fn configure(enabled: bool) -> Result<bool, String> {
    let _apartment = Apartment::enter()?;
    let folder = startup_folder()?;
    let path = folder.join(FILE);
    let existing = read_link(&path)?;
    if existing.as_ref().is_some_and(|link| !owned(link)) {
        return Err(
            "A custom Bitwarden shortcut already exists in the Windows Startup folder.".into(),
        );
    }
    if !enabled {
        if existing.is_some() {
            fs::remove_file(path).map_err(|error| {
                format!("Cannot remove the Windows autostart shortcut: {error}")
            })?;
        }
        return Ok(false);
    }

    let exe = executable()?;
    if existing.as_ref().is_some_and(|link| points_to(link, &exe)) {
        return Ok(true);
    }
    fs::create_dir_all(&folder)
        .map_err(|error| format!("Cannot create the Windows Startup folder: {error}"))?;
    for entry in fs::read_dir(&folder).map_err(|error| error.to_string())? {
        let candidate = entry.map_err(|error| error.to_string())?.path();
        if candidate != path
            && candidate
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
            && read_link(&candidate)
                .is_ok_and(|link| link.is_some_and(|link| points_to(&link, &exe)))
        {
            return Err(
                "A shortcut for this executable is already in the Windows Startup folder.".into(),
            );
        }
    }
    let parent = exe
        .parent()
        .ok_or("The executable has no working directory")?;
    let working = wide(parent.as_os_str());
    let exe = wide(exe.as_os_str());
    let description = wide(OsStr::new(OWNER));
    let temporary = folder.join(format!(".bitwarden-autostart-{}.tmp", uuid::Uuid::new_v4()));
    fs::create_dir(&temporary)
        .map_err(|error| format!("Cannot stage the Windows autostart shortcut: {error}"))?;
    let shortcut = temporary.join(FILE);
    let filename = wide(shortcut.as_os_str());
    let result = (|| {
        let link = new_link()?;
        let file: IPersistFile = link.cast()?;
        unsafe {
            link.SetPath(PCWSTR(exe.as_ptr()))?;
            link.SetWorkingDirectory(PCWSTR(working.as_ptr()))?;
            link.SetIconLocation(PCWSTR(exe.as_ptr()), 0)?;
            link.SetDescription(PCWSTR(description.as_ptr()))?;
            file.Save(PCWSTR(filename.as_ptr()), true)
        }
    })()
    .map_err(|error| format!("Cannot create the Windows autostart shortcut: {error}"))
    .and_then(|()| {
        fs::rename(&shortcut, &path)
            .map_err(|error| format!("Cannot install the Windows autostart shortcut: {error}"))
    });
    if result.is_err() {
        let _ = fs::remove_file(shortcut);
    }
    let _ = fs::remove_dir(temporary);
    result.map(|()| true)
}
