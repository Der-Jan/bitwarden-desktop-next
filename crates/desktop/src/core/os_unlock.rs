use super::*;
use services::sdk::SessionClient;

pub(crate) const ENABLE_WHILE_LOCKED: &str =
    "Unlock your vault before enabling OS credential-store unlock.";

// An active native dialog outlives the login form when the account changes.
// Only its completion callback can release the slot, even for stale results.
#[cfg(windows)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum HelloState {
    Idle,
    StartupPending,
    Verifying,
}

impl Core {
    pub(crate) fn restore_startup_account(&mut self, uid: UserId) {
        if self.startup_account_restored {
            return;
        }
        self.startup_account_restored = true;
        self.switch_user(uid);
        if self.manager.os_unlock_ref(&uid).is_some() {
            #[cfg(windows)]
            {
                self.hello = HelloState::StartupPending;
            }
            #[cfg(not(windows))]
            self.unlock_os_store();
        }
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
        if self.hello == HelloState::Verifying {
            return;
        }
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
            self.hello = HelloState::Verifying;
            let generation = self.generation;
            self.events.spawn(
                services::windows_hello::verify(window),
                move |core, result| {
                    core.hello = HelloState::Idle;
                    if core.active != Some(uid) || core.generation != generation {
                        return;
                    }
                    if core.hello_window != Some(window) {
                        core.login.busy = false;
                        return;
                    }
                    match result {
                        Ok(verified) => core.read_os_unlock_key(uid, store, reference, verified),
                        Err(error) => {
                            core.login.busy = false;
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
    ) {
        let Some(data) = self.manager.unlock_data_for(&uid) else {
            self.login.busy = false;
            self.login.error = Some("The account could not be unlocked. Try again.".into());
            return;
        };
        let generation = self.generation;
        let unlock = data.unlock_from_os_store(
            store,
            reference,
            #[cfg(windows)]
            verified,
        );
        self.events.spawn(unlock, move |core, result| {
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
