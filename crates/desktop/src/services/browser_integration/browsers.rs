use std::path::PathBuf;
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Browser {
    Edge,
    Helium,
    Chrome,
    Chromium,
    Firefox,
}
impl Browser {
    pub const ALL: [Self; 5] = [
        Self::Edge,
        Self::Chrome,
        Self::Chromium,
        Self::Firefox,
        Self::Helium,
    ];
    pub fn installed() -> Vec<Self> {
        Self::ALL
            .into_iter()
            .filter(|browser| browser.is_installed())
            .collect()
    }
    fn commands(self) -> &'static [&'static str] {
        match self {
            Self::Edge => &["msedge.exe", "microsoft-edge", "microsoft-edge-stable"],
            Self::Chrome => &["chrome.exe", "google-chrome", "google-chrome-stable"],
            Self::Chromium => &["chromium.exe", "chromium", "chromium-browser"],
            Self::Firefox => &["firefox.exe", "firefox"],
            Self::Helium => &["helium.exe", "helium", "helium-browser"],
        }
    }
    fn is_installed(self) -> bool {
        let executable = |path: PathBuf| {
            if !path.is_file() {
                return false;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                return path
                    .metadata()
                    .is_ok_and(|m| m.permissions().mode() & 0o111 != 0);
            }
            #[cfg(not(unix))]
            {
                true
            }
        };
        if std::env::var_os("PATH").is_some_and(|path| {
            std::env::split_paths(&path).any(|dir| {
                self.commands()
                    .iter()
                    .any(|name| executable(dir.join(name)))
            })
        }) {
            return true;
        }
        #[cfg(windows)]
        {
            let relative: &[&str] = match self {
                Self::Edge => &["Microsoft/Edge/Application/msedge.exe"],
                Self::Chrome => &["Google/Chrome/Application/chrome.exe"],
                Self::Chromium => &[
                    "Chromium/Application/chrome.exe",
                    "Chromium/Application/chromium.exe",
                ],
                Self::Firefox => &["Mozilla Firefox/firefox.exe"],
                Self::Helium => &[
                    "imput/Helium/Application/chrome.exe",
                    "Helium/Application/chrome.exe",
                    "Helium/Application/helium.exe",
                    "Helium/helium.exe",
                ],
            };
            for variable in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
                if let Some(root) = std::env::var_os(variable) {
                    if relative
                        .iter()
                        .any(|path| executable(PathBuf::from(&root).join(path)))
                    {
                        return true;
                    }
                }
            }
            for name in self.commands() {
                if super::installed::app_path(name).is_some_and(executable) {
                    return true;
                }
            }
        }
        #[cfg(target_os = "macos")]
        {
            let app = match self {
                Self::Edge => "Microsoft Edge",
                Self::Chrome => "Google Chrome",
                Self::Chromium => "Chromium",
                Self::Firefox => "Firefox",
                Self::Helium => "Helium",
            };
            if PathBuf::from("/Applications")
                .join(format!("{app}.app/Contents/MacOS/{app}"))
                .is_file()
            {
                return true;
            }
        }
        false
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Edge => "Microsoft Edge",
            Self::Helium => "Helium",
            Self::Chrome => "Google Chrome",
            Self::Chromium => "Chromium",
            Self::Firefox => "Firefox",
        }
    }
}
