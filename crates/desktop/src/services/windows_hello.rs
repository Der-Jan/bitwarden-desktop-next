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

struct Apartment;

impl Apartment {
    fn initialize() -> Result<Self, String> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(platform_error)?;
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

async fn check_availability() -> Result<(), String> {
    let operation = UserConsentVerifier::CheckAvailabilityAsync().map_err(platform_error)?;
    let result = match tokio::time::timeout(Duration::from_secs(10), operation.clone()).await {
        Ok(result) => result.map_err(platform_error)?,
        Err(_) => {
            let _ = operation.Cancel();
            return Err("Windows Hello did not respond. Try again.".into());
        }
    };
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
    tokio::task::spawn_blocking(|| {
        let _apartment = Apartment::initialize()?;
        tokio::runtime::Handle::current().block_on(check_availability())
    })
    .await
    .map_err(|_| "Windows Hello task failed")?
}

pub(crate) async fn verify(window: isize) -> Result<Verified, String> {
    tokio::task::spawn_blocking(move || {
        let _apartment = Apartment::initialize()?;
        tokio::runtime::Handle::current().block_on(async {
            check_availability().await?;
            let window = window as *mut c_void;
            if unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(window) } == 0 {
                return Err("Open the main vault window to use Windows Hello.".into());
            }
            let interop = factory::<UserConsentVerifier, IUserConsentVerifierInterop>()
                .map_err(platform_error)?;
            let operation: IAsyncOperation<ResultCode> = unsafe {
                interop.RequestVerificationForWindowAsync(
                    HWND(window),
                    &HSTRING::from("Unlock your Bitwarden vault"),
                )
            }
            .map_err(platform_error)?;
            let mut completion = operation.clone().into_future();
            let result = match tokio::time::timeout(Duration::from_secs(90), &mut completion).await
            {
                Ok(result) => result.map_err(platform_error)?,
                Err(_) => {
                    let _ = operation.Cancel();
                    // Cancel is asynchronous. Let the native dialog close before
                    // allowing a retry. Ignore any late verification result.
                    let _ = tokio::time::timeout(Duration::from_secs(5), completion).await;
                    return Err("Windows Hello verification timed out.".into());
                }
            };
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
    .map_err(|_| "Windows Hello task failed")?
}
