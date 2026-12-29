use super::Core;
use crate::services::{
    accounts::proxy::Broker,
    windows_update::{self, Download, Release},
};

#[derive(Default)]
pub(crate) enum Update {
    #[default]
    Idle,
    Checking,
    Current,
    Available(Release),
    Downloading,
    Ready(Download),
    Failed(&'static str),
}

impl Core {
    pub(crate) fn check_update(&mut self, automatic: bool) {
        if self.quit_requested
            || crate::paths::is_demo()
            || !matches!(
                self.update,
                Update::Idle | Update::Failed(_) | Update::Current | Update::Available(_)
            )
        {
            return;
        }
        // Keep the throttle independent of settings.json, including after a
        // failed settings load. Explicit checks always bypass it.
        let data = crate::paths::data_dir();
        const LAST: &str = "last-update-check";
        if automatic
            && (!self.settings.check_updates
                || data
                    .join(LAST)
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|age| age.as_secs() < 86400))
        {
            return;
        }
        let _ = crate::services::private_files::atomic_write(&data, LAST, b"");
        self.hide_update = false;
        self.update = Update::Checking;
        let broker = self.proxy_broker().unwrap_or_else(Broker::environment);
        self.events
            .spawn(windows_update::check(broker), |core, result| {
                core.update = match result {
                    Ok(Some(release)) => Update::Available(release),
                    Ok(None) => Update::Current,
                    Err(message) => Update::Failed(message),
                };
            });
    }

    pub(crate) fn download_update(&mut self) {
        if !matches!(self.update, Update::Available(_)) {
            return;
        }
        let Update::Available(release) = std::mem::replace(&mut self.update, Update::Downloading)
        else {
            unreachable!()
        };
        let broker = self.proxy_broker().unwrap_or_else(Broker::environment);
        self.events.spawn(release.download(broker), |core, result| {
            core.update = match result {
                Ok(download) => Update::Ready(download),
                Err(message) => Update::Failed(message),
            };
        });
    }

    pub(crate) fn can_restart(&self) -> bool {
        !self.quit_requested
            && !self.login.busy
            && !self.profile_busy
            && !self.os_unlock_busy
            && self.editor.is_none()
            && self.detail_save.is_none()
            && self.attachment_busy.is_none()
            && self.folder_editor.is_none()
            && self.placement_editor.is_none()
            && self.merge.is_none()
            && self.bulk_action.is_none()
            && !self.sync.values().any(|s| s.busy)
            && self.prompt.is_none()
            && self.ssh_import_save.is_none()
            && !self.export_open
            && !self.import_open
    }

    pub(crate) fn apply_update(&mut self) {
        if !self.can_restart() || !matches!(self.update, Update::Ready(_)) {
            return;
        }
        if let Update::Ready(download) = std::mem::take(&mut self.update) {
            windows_update::launch_after_exit(download);
            self.quit();
        }
    }
}
