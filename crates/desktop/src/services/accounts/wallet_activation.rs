//! KWallet's KDE service can be activatable without a Secret Service alias.
//! Run before credential operations, on their existing blocking worker. Never
//! launch arbitrary executables, change provider configuration, or open a wallet.
use std::time::{Duration, Instant};

const SECRET: &str = "org.freedesktop.secrets";
const KWALLET6: &str = "org.kde.kwalletd6";
const KWALLET5: &str = "org.kde.kwalletd5";

#[derive(Debug, PartialEq, Eq)]
enum Activation {
    None,
    Wait,
    Start(&'static str),
}

fn plan(running: &[String], available: &[String], kde: bool, version: &str) -> Activation {
    let contains = |names: &[String], name: &str| names.iter().any(|n| n == name);
    // An existing or configured Secret Service provider always takes precedence.
    // Let the credential backend activate it using its normal well-known name.
    if contains(running, SECRET) || contains(available, SECRET) {
        return Activation::None;
    }
    if contains(running, KWALLET5) || contains(running, KWALLET6) {
        return Activation::Wait;
    }
    if kde {
        let preferred = if version == "5" {
            [KWALLET5, KWALLET6]
        } else {
            [KWALLET6, KWALLET5]
        };
        for name in preferred {
            if contains(available, name) {
                return Activation::Start(name);
            }
        }
    }
    Activation::None
}

fn failure(cause: &'static str, message: &'static str) -> String {
    // D-Bus error payloads are not needed for diagnostics and can contain data
    // supplied by another process. Log only allowlisted operation/cause values.
    tracing::warn!(cause, "OS credential-store provider activation failed");
    format!("{message} [activation/{cause}]")
}

pub(super) fn ensure_provider() -> Result<(), String> {
    let connection = zbus::blocking::connection::Builder::session()
        .and_then(|b| b.method_timeout(Duration::from_secs(5)).build())
        .map_err(|_| failure("session", "Could not connect to the desktop D-Bus session."))?;
    let bus = zbus::blocking::Proxy::new(
        &connection,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
    )
    .map_err(|_| failure("session", "Could not connect to the desktop D-Bus session."))?;
    let running: Vec<String> = bus.call("ListNames", &()).map_err(|_| {
        failure(
            "query",
            "Could not check the desktop credential-store provider.",
        )
    })?;
    if running.iter().any(|name| name == SECRET) {
        return Ok(());
    }
    let available: Vec<String> = bus
        .call("ListActivatableNames", &())
        .map_err(|_| failure("query", "Could not check credential-store activation."))?;
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let kde = desktop
        .split(':')
        .any(|part| part.eq_ignore_ascii_case("KDE"))
        || std::env::var("KDE_FULL_SESSION").is_ok_and(|v| v.eq_ignore_ascii_case("true"));
    let version = std::env::var("KDE_SESSION_VERSION").unwrap_or_default();
    match plan(&running, &available, kde, &version) {
        Activation::None => return Ok(()),
        Activation::Wait => {}
        Activation::Start(name) => {
            // Recheck immediately before activation in case another provider won
            // the name while we were inspecting the session.
            let owned: bool = bus.call("NameHasOwner", &(SECRET,)).map_err(|_| {
                failure(
                    "query",
                    "Could not check the desktop credential-store provider.",
                )
            })?;
            if owned {
                return Ok(());
            }
            let _: u32 = bus.call("StartServiceByName", &(name, 0u32)).map_err(|_| {
                failure("start", "Could not start KWallet through D-Bus. Check its installation and retry Unlock.")
            })?;
            tracing::info!(
                provider = name,
                "Started credential-store provider through D-Bus"
            );
        }
    }
    // Daemon activation and registration of its secondary Secret Service name
    // need not complete together. This never requests unlock or reads secrets.
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let owned: bool = bus.call("NameHasOwner", &(SECRET,)).map_err(|_| {
            failure(
                "query",
                "Could not check the desktop credential-store provider.",
            )
        })?;
        if owned {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(failure(
                "not_ready",
                "KWallet did not expose Secret Service. Check its Secret Service support and retry Unlock.",
            ));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn names(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| (*v).to_owned()).collect()
    }
    #[test]
    fn existing_or_activatable_secret_service_prevents_alternate_provider_start() {
        assert_eq!(
            plan(&names(&[SECRET]), &names(&[KWALLET5]), true, "5"),
            Activation::None
        );
        assert_eq!(
            plan(&[], &names(&[SECRET, KWALLET5, KWALLET6]), true, "6"),
            Activation::None
        );
    }
    #[test]
    fn kde_activates_the_matching_installed_wallet() {
        let both = names(&[KWALLET5, KWALLET6]);
        assert_eq!(plan(&[], &both, true, "5"), Activation::Start(KWALLET5));
        assert_eq!(plan(&[], &both, true, "6"), Activation::Start(KWALLET6));
        assert_eq!(
            plan(&[], &names(&[KWALLET5]), true, "6"),
            Activation::Start(KWALLET5)
        );
    }
    #[test]
    fn running_wallet_waits_without_starting_a_second_version() {
        assert_eq!(
            plan(&names(&[KWALLET5]), &names(&[KWALLET6]), true, "6"),
            Activation::Wait
        );
        assert_eq!(plan(&names(&[KWALLET6]), &[], false, ""), Activation::Wait);
    }
    #[test]
    fn other_desktops_and_missing_wallets_keep_normal_backend_behavior() {
        assert_eq!(
            plan(&[], &names(&[KWALLET5, KWALLET6]), false, ""),
            Activation::None
        );
        assert_eq!(plan(&[], &[], true, "6"), Activation::None);
    }
}
