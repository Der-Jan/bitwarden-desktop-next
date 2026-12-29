use super::*;
use crate::{core::update::Update, services::windows_update::RELEASES};

impl Application {
    pub(super) fn update_controls(&mut self, ui: &mut egui::Ui) {
        if crate::paths::is_demo() {
            return;
        }
        ui.separator();
        ui.heading("Updates");
        match &self.core.update {
            Update::Checking | Update::Downloading => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(if matches!(self.core.update, Update::Checking) {
                        "Checking GitHub for updates…"
                    } else {
                        "Downloading and verifying update…"
                    });
                });
            }
            Update::Ready(download) => {
                let setup = download.installed;
                ui.label(format!("Version {} verified", download.version));
                ui.weak(if setup {
                    "Close your browsers first. The app will quit and open the unsigned Windows installer."
                } else {
                    "Your portable EXE has been updated. Restart now or use the new version next time."
                });
                let ready =
                    self.core.can_restart() && self.send_editor.is_none() && !self.profile_open;
                if ui
                    .add_enabled(
                        ready,
                        egui::Button::new(if setup {
                            "Quit and run setup"
                        } else {
                            "Restart now"
                        }),
                    )
                    .clicked()
                {
                    self.core.apply_update();
                }
                if !ready {
                    ui.weak("Finish editing and wait for pending operations before updating.");
                }
            }
            Update::Available(release) => {
                ui.strong(format!("Version {} available", release.version));
                ui.weak(if release.installed {
                    "Download the Windows installer and verify it before running setup."
                } else {
                    "Replace this portable EXE with the unsigned GitHub release after verification. Restart to use the update."
                });
                if ui
                    .button(if release.installed {
                        "Download setup"
                    } else {
                        "Update portable EXE"
                    })
                    .clicked()
                {
                    self.core.download_update();
                }
            }
            _ => {
                match self.core.update {
                    Update::Failed(message) => {
                        ui.colored_label(ui.visuals().error_fg_color, message);
                    }
                    Update::Current => {
                        ui.label("You're up to date.");
                    }
                    _ => {}
                }
                if ui.button("Check for updates").clicked() {
                    self.core.check_update(false);
                }
            }
        }
        if ui.link("GitHub releases").clicked() {
            services::clipboard::launch_url(RELEASES);
        }
    }

    pub(super) fn update_notice(&mut self, ui: &mut egui::Ui) {
        if self.core.hide_update
            || self.core.about_open
            || self.core.settings_open
            || self.core.quit_requested
        {
            return;
        }
        let label = match &self.core.update {
            Update::Available(r) => format!("Update to {}", r.version),
            Update::Ready(d) => format!("Update {} ready", d.version),
            _ => return,
        };
        egui::Panel::top("update-notice").show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button(label).clicked() {
                    self.core.about_open = true;
                }
                if ui.small_button("Later").clicked() {
                    self.core.hide_update = true;
                }
            });
        });
    }
}
