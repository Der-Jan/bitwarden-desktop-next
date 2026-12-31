use super::*;
use services::sdk::SessionClient;
#[cfg(windows)]
use services::windows_hello::{Attempt, Trigger};

pub(crate) const ENABLE_WHILE_LOCKED: &str =
    "Unlock your vault before enabling OS credential-store unlock.";

#[cfg(any(windows, target_os = "linux"))]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum StartupPhase {
    AwaitFocus,
    Checking(u64),
    WaitingForDesktop,
    Ready(u64),
}

#[cfg(any(windows, target_os = "linux"))]
#[derive(Clone, Copy)]
pub(crate) struct StartupUnlock {
    pub phase: StartupPhase,
    #[cfg(windows)]
    pub attempt: Attempt,
}

impl Core {
    pub(crate) fn restore_startup_account(&mut self, uid: UserId) {
        if self.startup_account_restored {
            return;
        }
        self.startup_account_restored = true;
        self.switch_user(uid);
        if self.manager.os_unlock_ref(&uid).is_some() {
            #[cfg(any(windows, target_os = "linux"))]
            {
                self.startup_unlock = Some(StartupUnlock {
                    phase: StartupPhase::AwaitFocus,
                    #[cfg(windows)]
                    attempt: {
                        let attempt =
                            Attempt::new(Trigger::Startup, self.hello_window.unwrap_or_default());
                        attempt.log("startup scheduled");
                        attempt.ui_ready(true);
                        attempt
                    },
                });
            }
            #[cfg(not(any(windows, target_os = "linux")))]
            self.unlock_os_store();
        }
    }

    #[cfg(any(windows, target_os = "linux"))]
    pub(crate) fn check_startup_desktop(&mut self, frame: u64) {
        let Some(pending) = &mut self.startup_unlock else {
            return;
        };
        pending.phase = StartupPhase::Checking(frame);
        self.events
            .spawn(session_events::desktop_state(), move |core, state| {
                let Some(pending) = &mut core.startup_unlock else {
                    return;
                };
                // Discard results from before a focus change, session event or manual attempt.
                if pending.phase != StartupPhase::Checking(frame) {
                    return;
                }
                #[cfg(windows)]
                pending.attempt.log(format_args!("desktop={state:?}"));
                tracing::debug!(?state, "startup desktop check");
                match state {
                    session_events::DesktopState::Ready => {
                        pending.phase = StartupPhase::Ready(frame)
                    }
                    session_events::DesktopState::LockedOrInactive => {
                        pending.phase = StartupPhase::WaitingForDesktop
                    }
                    session_events::DesktopState::Unknown => core.startup_unlock = None,
                }
            });
    }

    pub(super) fn configure_os_unlock(
        &mut self,
        scope: Scope,
        client: SessionClient,
        enabled: bool,
    ) {
        if self.os_unlock_busy {
            return;
        }
        let Some(store) = self.manager.profiles() else {
            self.notify(
                "OS-store unlock is available for saved server accounts",
                true,
            );
            return;
        };
        self.os_unlock_busy = true;
        let session = scope.session.clone();
        self.events.spawn(
            async move {
                #[cfg(windows)]
                if enabled {
                    services::windows_hello::available().await?;
                }
                client.configure_os_unlock(store, enabled).await
            },
            move |core, result| {
                if let Ok(reference) = result.as_ref() {
                    core.manager.set_os_unlock_ref(&session, *reference);
                }
                if !scope.current(core) {
                    return;
                }
                core.os_unlock_busy = false;
                match result {
                    Ok(_) => core.notify(
                        if enabled {
                            "OS credential-store unlock enabled for this account"
                        } else {
                            "OS credential-store unlock disabled"
                        },
                        false,
                    ),
                    Err(error) => core.notify(error, true),
                }
            },
        );
    }

    pub fn unlock_os_store(&mut self) {
        #[cfg(any(windows, target_os = "linux"))]
        {
            self.startup_unlock = None;
        }
        self.begin_os_unlock(
            #[cfg(windows)]
            Attempt::new(Trigger::Manual, self.hello_window.unwrap_or_default()),
        );
    }

    pub(crate) fn begin_os_unlock(&mut self, #[cfg(windows)] attempt: Attempt) {
        #[cfg(windows)]
        {
            attempt.log(format_args!(
                "begin busy={} in_flight={}",
                self.login.busy, self.hello_verifying
            ));
            attempt.ui_ready(true);
            if self.hello_verifying {
                return;
            }
        }
        let Some(uid) = self.active else {
            return;
        };
        if self.login.busy || self.manager.is_unlocked(&uid) {
            return;
        }
        let (Some(reference), Some(store)) =
            (self.manager.os_unlock_ref(&uid), self.manager.profiles())
        else {
            return;
        };
        #[cfg(windows)]
        let Some(window) = self.hello_window else {
            self.login.error = Some("Open the main vault window to use Windows Hello.".into());
            return;
        };

        self.clear_presentation();
        self.login.busy = true;
        self.login.error = None;
        #[cfg(windows)]
        {
            self.hello_verifying = true;
            let generation = self.generation;
            self.events.spawn(
                services::windows_hello::verify(attempt),
                move |core, result| {
                    core.hello_verifying = false;
                    if core.active != Some(uid) || core.generation != generation {
                        attempt.log("discarded stale session");
                        return;
                    }
                    if core.hello_window != Some(window) {
                        attempt.log("discarded changed owner");
                        core.login.busy = false;
                        return;
                    }
                    match result {
                        Ok(verified) => {
                            core.read_os_unlock_key(uid, store, reference, verified, attempt)
                        }
                        Err(error) => {
                            core.login.busy = false;
                            attempt.log("verification failed, vault unlock skipped");
                            core.login.error = Some(error);
                        }
                    }
                },
            );
        }
        #[cfg(not(windows))]
        self.read_os_unlock_key(uid, store, reference);
    }

    fn read_os_unlock_key(
        &mut self,
        uid: UserId,
        store: services::accounts::profile::ProfileStore,
        reference: uuid::Uuid,
        #[cfg(windows)] verified: services::windows_hello::Verified,
        #[cfg(windows)] attempt: Attempt,
    ) {
        let Some(data) = self.manager.unlock_data_for(&uid) else {
            self.login.busy = false;
            #[cfg(windows)]
            attempt.log("vault unlock unavailable");
            self.login.error = Some("The account could not be unlocked. Try again.".into());
            return;
        };
        let generation = self.generation;
        #[cfg(windows)]
        attempt.log("vault unlock started");
        let unlock = data.unlock_from_os_store(
            store,
            reference,
            #[cfg(windows)]
            verified,
        );
        self.events.spawn(unlock, move |core, result| {
            #[cfg(windows)]
            attempt.log(format_args!("vault unlock success={} stale={}", result.is_ok(), core.active != Some(uid) || core.generation != generation));
            if core.active != Some(uid) || core.generation != generation {
                return;
            }
            core.login.busy = false;
            match result {
                Ok(()) => {
                    core.screen = Screen::Vault;
                    core.timeout.record_activity(uid);
                    core.refresh_agent();
                    core.load_vault();
                    if core.manager.is_remote(&uid) {
                        core.download();
                    }
                }
                Err(error) => core.login.error = Some(format!(
                    "OS credential-store unlock failed: {error} Use your master password or try again."
                )),
            }
            core.update_deadlines();
        });
    }
}
