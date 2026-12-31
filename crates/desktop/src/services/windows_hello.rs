//! The Windows desktop consent prompt, owned by the main vault window.
use std::{ffi::c_void, future::IntoFuture, time::Duration};
use windows::{
    Security::Credentials::UI::{
        UserConsentVerificationResult as ResultCode, UserConsentVerifier,
        UserConsentVerifierAvailability as Availability,
    },
    Win32::{
        Foundation::HWND,
        System::WinRT::{
            IUserConsentVerifierInterop, RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize,
        },
    },
    core::{HSTRING, factory},
};
use windows_future::IAsyncOperation;

pub(crate) struct Verified(());

use windows_sys::Win32::{
    System::Diagnostics::Debug::OutputDebugStringW,
    UI::{
        Input::KeyboardAndMouse::{GetActiveWindow, GetFocus, IsWindowEnabled},
        WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible,
        },
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Trigger {
    Startup,
    Manual,
    Configuration,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Attempt {
    id: u32,
    trigger: Trigger,
    pub(crate) window: isize,
}

impl Attempt {
    pub(crate) fn new(trigger: Trigger, window: isize) -> Self {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(1);
        Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            trigger,
            window,
        }
    }

    // Only fixed stage names, status codes and window state. Never include
    // account identifiers, credentials or arbitrary platform/SDK messages.
    pub(crate) fn log(self, event: impl std::fmt::Display) {
        let line = format!(
            "[BW-Hello] {} v{} pid={} attempt={} trigger={:?} owner={:#x} {}",
            chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            env!("CARGO_PKG_VERSION"),
            std::process::id(),
            self.id,
            self.trigger,
            self.window,
            event
        );
        tracing::debug!("{line}");
        let wide: Vec<u16> = line.encode_utf16().chain([10, 0]).collect();
        unsafe { OutputDebugStringW(wide.as_ptr()) };
    }

    fn failure(self, stage: &'static str) -> impl FnOnce(windows::core::Error) -> String {
        move |error| {
            self.log(format_args!(
                "stage={stage} HRESULT=0x{:08X}",
                error.code().0 as u32
            ));
            platform_error(error)
        }
    }

    fn owner_ready(self, report: bool) -> bool {
        let hwnd = self.window as *mut c_void;
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
            let valid = IsWindow(hwnd) != 0 && pid == std::process::id();
            let visible = IsWindowVisible(hwnd) != 0;
            let enabled = IsWindowEnabled(hwnd) != 0;
            let minimized = IsIconic(hwnd) != 0;
            let foreground = GetForegroundWindow() == hwnd;
            if report {
                self.log(format_args!("valid={valid} visible={visible} enabled={enabled} minimized={minimized} foreground={foreground}"));
            }
            valid && visible && enabled && !minimized && foreground
        }
    }

    // GetFocus and GetActiveWindow describe the calling thread's input queue.
    pub(crate) fn ui_ready(self, report: bool) -> bool {
        let active = unsafe { GetActiveWindow() } as isize == self.window;
        let focus = unsafe { GetFocus() } as isize == self.window;
        if report {
            self.log(format_args!("ui_active={active} keyboard_focus={focus}"));
        }
        self.owner_ready(report) && active && focus
    }
}

struct Apartment;

impl Apartment {
    fn initialize(attempt: Attempt) -> Result<Self, String> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(attempt.failure("initialize"))?;
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

fn platform_error(error: windows::core::Error) -> String {
    tracing::warn!(code = ?error.code(), "Windows Hello request failed");
    "Windows Hello could not be opened. Check Windows sign-in settings and try again.".into()
}

async fn check_availability(attempt: Attempt) -> Result<(), String> {
    let operation = UserConsentVerifier::CheckAvailabilityAsync()
        .map_err(attempt.failure("availability.begin"))?;
    let result = match tokio::time::timeout(Duration::from_secs(10), operation.clone()).await {
        Ok(result) => result.map_err(attempt.failure("availability.result"))?,
        Err(_) => {
            attempt.log("availability timeout");
            let _ = operation
                .Cancel()
                .map_err(attempt.failure("availability.cancel"));
            return Err("Windows Hello did not respond. Try again.".into());
        }
    };
    attempt.log(format_args!("availability={}", result.0));
    match result {
        Availability::Available => Ok(()),
        Availability::NotConfiguredForUser | Availability::DeviceNotPresent => Err(
            "Set up a Windows Hello PIN or biometrics in Windows sign-in settings first.".into(),
        ),
        Availability::DisabledByPolicy => {
            Err("Windows Hello is disabled by Windows policy.".into())
        }
        Availability::DeviceBusy => Err("Windows Hello is busy. Try again.".into()),
        _ => Err("Windows Hello is unavailable.".into()),
    }
}

pub(crate) async fn available() -> Result<(), String> {
    let attempt = Attempt::new(Trigger::Configuration, 0);
    tokio::task::spawn_blocking(move || {
        let _apartment = Apartment::initialize(attempt)?;
        tokio::runtime::Handle::current().block_on(check_availability(attempt))
    })
    .await
    .map_err(|_| {
        attempt.log("worker failed");
        "Windows Hello task failed"
    })?
}

pub(crate) async fn verify(attempt: Attempt) -> Result<Verified, String> {
    tokio::task::spawn_blocking(move || {
        let _apartment = Apartment::initialize(attempt)?;
        tokio::runtime::Handle::current().block_on(async {
            check_availability(attempt).await?;
            let interop = factory::<UserConsentVerifier, IUserConsentVerifierInterop>()
                .map_err(attempt.failure("factory"))?;
            if !attempt.owner_ready(true) {
                attempt.log("verification skipped, owner inactive");
                return Err("Activate the main vault window and try Windows Hello again.".into());
            }
            attempt.log("verification requesting");
            let operation: IAsyncOperation<ResultCode> = unsafe {
                interop.RequestVerificationForWindowAsync(
                    HWND(attempt.window as *mut c_void),
                    &HSTRING::from("Unlock your Bitwarden vault"),
                )
            }
            .map_err(attempt.failure("verification.begin"))?;
            attempt.log("verification pending");
            let mut completion = operation.clone().into_future();
            let result = match tokio::time::timeout(Duration::from_secs(90), &mut completion).await
            {
                Ok(result) => result.map_err(attempt.failure("verification.result"))?,
                Err(_) => {
                    attempt.log("verification timeout");
                    let _ = operation
                        .Cancel()
                        .map_err(attempt.failure("verification.cancel"));
                    // Cancel is asynchronous. Let the native dialog close before
                    // allowing a retry. Ignore any late verification result.
                    let _ = tokio::time::timeout(Duration::from_secs(5), completion).await;
                    return Err("Windows Hello verification timed out.".into());
                }
            };
            attempt.log(format_args!(
                "verification={} verified={}",
                result.0,
                result == ResultCode::Verified
            ));
            match result {
                ResultCode::Verified => Ok(Verified(())),
                ResultCode::Canceled => Err("Windows Hello verification was canceled.".into()),
                ResultCode::RetriesExhausted => {
                    Err("Windows Hello verification failed too many times.".into())
                }
                ResultCode::DisabledByPolicy => {
                    Err("Windows Hello is disabled by Windows policy.".into())
                }
                ResultCode::DeviceBusy => Err("Windows Hello is busy. Try again.".into()),
                _ => Err("Windows Hello could not verify your identity.".into()),
            }
        })
    })
    .await
    .map_err(|_| {
        attempt.log("worker failed");
        "Windows Hello task failed"
    })?
}
