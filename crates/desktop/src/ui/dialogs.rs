use super::*;
use crate::{
    core::{generator::Generate, model::Request},
    services::{menu::MenuAction, preferences::*},
};
use bitwarden_generators::{
    PassphraseGeneratorRequest, PasswordGeneratorRequest, UsernameGeneratorRequest,
};
impl Application {
    pub(super) fn any_modal(&self) -> bool {
        self.core.bulk_action.is_some()
            || self.core.merge.is_some()
            || self.core.prompt.is_some()
            || self.core.browser_approval.is_some()
            || self.core.settings_open
            || self.profile_open
            || self.core.generator_open
            || self.core.export_open
            || self.core.import_open
            || self.core.about_open
            || self.core.fingerprint_open
            || self.core.folder_editor.is_some()
            || self.core.placement_editor.is_some()
    }
    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        if !self.core.settings_open {
            ctx.data_mut(|data| {
                data.remove::<f32>(Id::unique("settings-content-height"));
                data.remove::<(f32, Option<egui::Vec2>, u8)>(Id::unique("settings-resize-state"));
            });
        }
        self.bulk_action_dialog(ctx);
        self.merge_dialog(ctx);
        self.profile_dialog(ctx);
        if self.core.settings_open {
            self.settings(ctx);
        }
        if self.core.generator_open {
            self.generator(ctx);
        }
        if self.core.about_open {
            let mut open = true;
            egui::Window::new(super::labels::text("About"))
                .open(&mut open)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.heading("Bitwarden Password Manager");
                    ui.label(format!(
                        "Native desktop {} · egui",
                        env!("CARGO_PKG_VERSION")
                    ));
                    ui.label(&self.font_description);
                    ui.hyperlink_to(
                        "Source code",
                        "https://github.com/Der-Jan/bw-native-desktop-test",
                    );
                });
            self.core.about_open = open;
        }
        if self.core.fingerprint_open {
            let mut open = true;
            egui::Window::new(super::labels::text("Fingerprint phrase"))
                .open(&mut open)
                .show(ctx, |ui| {
                    if let Some(phrase) = self
                        .core
                        .active
                        .and_then(|uid| self.core.manager.user_fingerprint(&uid))
                    {
                        ui.label(phrase);
                    }
                });
            self.core.fingerprint_open = open;
        }
        self.proxy_dialog(ctx);
        self.folder_dialog(ctx);
        self.placement_dialog(ctx);
        if self.core.export_open {
            self.export(ctx);
        }
        if self.core.import_open {
            let mut open = true;
            egui::Window::new(super::labels::text("Import vault")).open(&mut open).show(ctx,|ui|{ui.label("Import is not implemented in the current backend. Use your server’s web vault to import, then synchronize.");if ui.button("Open web vault").clicked(){self.core.menu_action(MenuAction::OpenWebVault(Some("#/tools/import")));}});
            self.core.import_open = open;
        }
        if let Some(prompt) = self.core.prompt.as_ref() {
            let id = prompt.id;
            let busy = prompt.busy;
            let error = prompt.error;
            let focus = self.prompt_seen != Some(id);
            self.prompt_seen = Some(id);
            let response =
                egui::Modal::new(Id::unique("master-password-confirmation")).show(ctx, |ui| {
                    ui.set_width(350.);
                    ui.heading("Confirm master password");
                    ui.label("This action requires your master password.");
                    let input = secret(ui, &mut self.password, ("prompt", id), false);
                    if focus {
                        input.request_focus();
                    }
                    if error {
                        ui.colored_label(
                            egui::Color32::RED,
                            "Incorrect master password. Try again.",
                        );
                    }
                    let mut confirm = false;
                    let mut cancel = false;
                    ui.add_enabled_ui(!busy, |ui| {
                        ui.horizontal(|ui| {
                            confirm = ui.button("Confirm").clicked()
                                || (input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
                            cancel = ui.button(super::labels::text("Cancel")).clicked();
                        });
                    });
                    if busy {
                        ui.spinner();
                    }
                    (confirm, cancel)
                });
            if response.inner.0 {
                self.core
                    .confirm_password(std::mem::take(&mut self.password));
            }
            if response.inner.1 || response.should_close() {
                self.core.cancel_prompt();
                self.password = Zeroizing::default();
                self.prompt_seen = None;
            }
        } else {
            self.prompt_seen = None;
        }
        if self.any_modal() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            if self.core.prompt.is_some() {
                self.core.cancel_prompt();
                self.password = Zeroizing::default();
            } else if self.profile_open {
                self.profile_open = false;
            } else if self.core.settings_open {
                self.core.settings_open = false;
            } else if self.core.generator_open {
                self.core.generator_open = false;
                self.core.generator.clear();
            } else {
                self.core.about_open = false;
                self.core.export_open = false;
                self.core.export_request = None;
                self.core.import_open = false;
                self.core.fingerprint_open = false;
                self.core.folder_editor = None;
            }
        }
    }
    fn settings(&mut self, ctx: &egui::Context) {
        let mut changed = false;
        let previous_uri_default = self.core.settings.uri_match_default;
        let mut close_for_os_unlock = false;
        let monitor = ctx
            .input_for(
                egui::ViewportId::from_hash_of(("tool-window", "settings")),
                |i| i.viewport().monitor_size,
            )
            .or_else(|| ctx.input_for(egui::ViewportId::ROOT, |i| i.viewport().monitor_size));
        let previous_height =
            ctx.data(|data| data.get_temp::<f32>(Id::unique("settings-content-height")));
        let initial_height = previous_height
            .map(|height| settings_height(height, monitor))
            .unwrap_or(760.);
        let open = self.native_tool_window(
            ctx,
            "settings",
            "Settings",
            [640., initial_height],
            |this, ui| {
                let app = this;
                let tab_id = Id::unique("settings-selected-tab");
                let mut tab = ui.ctx().data(|data| data.get_temp::<SettingsTab>(tab_id)).unwrap_or_default();
                let tabs_top = ui.cursor().top();
                ui.horizontal_wrapped(|ui| {
                    for item in SettingsTab::ALL {
                        ui.selectable_value(&mut tab, item, item.label());
                    }
                });
                ui.ctx().data_mut(|data| data.insert_temp(tab_id, tab));
                ui.separator();
                let tabs_height = ui.cursor().top() - tabs_top;
                let scroll = egui::ScrollArea::vertical()
                    .id_salt(("settings-scroll", tab))
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                    )
                    .show(ui, |ui| {
                        match tab {
                            SettingsTab::General => {
                                ui.heading(crate::fl!("settings-tab-general"));
                                let previous_language = app.core.settings.language.clone();
                                egui::ComboBox::from_id_salt("language")
                                    .selected_text(if app.core.settings.language.is_empty() {
                                        "System language".into()
                                    } else {
                                        services::i18n::language_label(&app.core.settings.language)
                                    })
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut app.core.settings.language,
                                            String::new(),
                                            "System language",
                                        );
                                        for language in services::i18n::available_languages() {
                                            let tag = language.to_string();
                                            ui.selectable_value(
                                                &mut app.core.settings.language,
                                                tag.clone(),
                                                services::i18n::language_label(&tag),
                                            );
                                        }
                                    });
                                if previous_language != app.core.settings.language {
                                    if app.core.settings.language.is_empty() {
                                        services::i18n::init();
                                    } else if let Ok(tag) = app.core.settings.language.parse() {
                                        services::i18n::set_language(tag);
                                    }
                                    app.core.refilter();
                                    changed = true;
                                }
                                ui.label("Default URL matching");
                                egui::ComboBox::from_id_salt("default-uri-matching")
                                    .selected_text(app.core.settings.uri_match_default.map(|mode| services::uri_matching::LABELS[mode as usize]).unwrap_or("Base domain (standard)"))
                                    .show_ui(ui, |ui| {
                                        changed |= ui.selectable_value(&mut app.core.settings.uri_match_default, None, "Base domain (standard)").changed();
                                        for (index,label) in services::uri_matching::LABELS.iter().enumerate().skip(1) {
                                            changed |= ui.selectable_value(&mut app.core.settings.uri_match_default, services::uri_matching::from_number(Some(index as u64)), *label).changed();
                                        }
                                    });
                                ui.weak("Used in this app for URLs without an explicit rule. Organization defaults take precedence. Other clients keep their own defaults. Use Change matching to save explicit rules across clients.");
                                ui.separator();
                                ui.heading("Desktop");
                                changed |= ui
                                    .checkbox(
                                        &mut app.core.settings.show_tray_icon,
                                        super::labels::text("Show tray icon"),
                                    )
                                    .changed();
                                changed |= ui
                                    .checkbox(
                                        &mut app.core.settings.minimize_to_tray,
                                        super::labels::text("Minimize to tray"),
                                    )
                                    .changed();
                                changed |= ui
                                    .checkbox(
                                        &mut app.core.settings.close_to_tray,
                                        super::labels::text("Close to tray"),
                                    )
                                    .changed();
                                let mut open_at_login = app.core.settings.open_at_login;
                                if ui.add_enabled(services::autostart::SUPPORTED && !app.core.autostart_busy && !crate::paths::is_demo(), egui::Checkbox::new(&mut open_at_login, super::labels::text("Open Bitwarden at device login"))).changed() {
                                    app.core.set_open_at_login(open_at_login);
                                }
                                if app.core.autostart_busy { ui.spinner(); }
                                if let Some(error) = &app.core.autostart_error { ui.colored_label(ui.visuals().error_fg_color, error); }
                                ui.weak("Opens the app after desktop login using your existing unlock settings. No tray support is required. The app uses your platform's proxy settings.");
                            }
                            SettingsTab::Security => {
                                ui.heading(super::labels::text("Security"));
                                #[cfg(any(target_os = "windows", target_os = "macos"))]
                                {
                                    changed |= ui
                                        .checkbox(
                                            &mut app.core.settings.allow_screenshots,
                                            "Allow screenshots",
                                        )
                                        .changed();
                                }
                                #[cfg(not(any(target_os = "windows", target_os = "macos")))]
                                {
                                    ui.weak("Screen capture exclusion is unavailable on Linux.");
                                }

                                if let Some(uid) = app.core.active {
                                    let mut prefs = app.core.settings.preferences_for(&uid);
                                    let previous = prefs;
                                    duration(ui, "Lock after", &mut prefs.lock_after, LOCK_AFTER_PRESETS);
                                    duration(
                                        ui,
                                        "Log out after",
                                        &mut prefs.logout_after,
                                        LOGOUT_AFTER_PRESETS,
                                    );
                                    duration(
                                        ui,
                                        "Clear clipboard after",
                                        &mut prefs.clear_clipboard,
                                        CLEAR_CLIPBOARD_PRESETS,
                                    );
                                    ui.checkbox(
                                        &mut prefs.lock_on_system_lock,
                                        "Lock when system is locked",
                                    );
                                    ui.checkbox(
                                        &mut prefs.minimize_on_copy,
                                        super::labels::text("Hide to tray after copy"),
                                    );
                                    let os_enabled=app.core.manager.os_unlock_ref(&uid).is_some();
                                    ui.label(if os_enabled {"OS credential-store unlock: enabled"} else {"OS credential-store unlock: disabled"});
                                    if ui.add_enabled(!app.core.os_unlock_busy && app.core.manager.is_remote(&uid),egui::Button::new(if os_enabled {"Disable OS credential-store unlock"} else {"Enable OS credential-store unlock…"})).clicked() {
                                        if !os_enabled && app.core.unlocked() {
                                            close_for_os_unlock=true;
                                            if ui.ctx().viewport_id()!=egui::ViewportId::ROOT {ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);}
                                            ui.ctx().send_viewport_cmd_to(egui::ViewportId::ROOT,egui::ViewportCommand::Focus);
                                        }
                                        app.core.request(Request::ConfigureOsUnlock(!os_enabled));
                                    }
                                    if let Some(notice) = &app.core.notice
                                        && notice.text == crate::core::os_unlock::ENABLE_WHILE_LOCKED
                                    {
                                        ui.colored_label(ui.visuals().error_fg_color, &notice.text);
                                    }
                                    if app.core.os_unlock_busy {ui.spinner();}
                                    if cfg!(windows) {
                                        ui.weak("Windows Hello asks for your PIN or biometrics before the app reads the saved vault key. The prompt opens at startup for the selected account. After locking, click Unlock with Windows Hello. Enabling requires your master password.");
                                    } else {
                                        ui.weak("For the account selected at startup, unlock automatically using this OS user's credential store. Later locks require an explicit Unlock click. Anyone with access to that unlocked credential store can unlock this vault. Enabling requires your master password; the password itself is never stored.");
                                    }
                                    let pin_disabled = app.core.manager.policy_rules_for(&uid).pin_disabled;
                                    if pin_disabled {prefs.pin_unlock = false;}
                                    #[cfg(not(windows))]
                                    {
                                        ui.add_enabled(
                                            false,
                                            egui::Checkbox::new(
                                                &mut prefs.pin_unlock,
                                                if pin_disabled {"PIN unlock disabled by organization"} else {"Unlock with PIN (not implemented)"},
                                            ),
                                        );
                                        ui.add_enabled(
                                            false,
                                            egui::Checkbox::new(
                                                &mut prefs.touch_id_unlock,
                                                "Biometric unlock (concept only)",
                                            ),
                                        );
                                    }
                                    egui::ComboBox::from_id_salt("ssh-prompt")
                                        .selected_text(prefs.ssh_prompt_behavior.label())
                                        .show_ui(ui, |ui| {
                                            for mode in SshPromptBehavior::ALL {
                                                ui.selectable_value(
                                                    &mut prefs.ssh_prompt_behavior,
                                                    *mode,
                                                    mode.label(),
                                                );
                                            }
                                        });
                                    if prefs != previous {
                                        app.core.settings.user_preferences.insert(uid, prefs);
                                        changed = true;
                                    }
                                }
                                ui.separator();
                                ui.heading("Organization policies");
                                if let Some(uid) = app.core.active.filter(|_|app.core.unlocked()) {
                                    let rules = app.core.manager.policy_rules_for(&uid);
                                    if app.core.remote() && app.core.manager.last_sync(&uid).is_none() {ui.weak("Synchronize this account to load organization policies.");}
                                    else if rules.summaries.is_empty() {ui.weak("No active organization policies in the latest sync.");}
                                    else {
                                        ui.weak("Applied from the latest synchronized account snapshot.");
                                        for (org,description) in &rules.summaries { ui.label(format!("{org}: {description}")); }
                                    }
                                } else { ui.weak("Unlock an account to view its organization policies."); }
                            }
                            SettingsTab::Integrations => {
                                ui.heading(super::labels::text("Browser integration"));
                                changed |= ui.checkbox(&mut app.core.settings.browser_integration, "Allow browser unlock from this desktop app").changed();
                                ui.weak("An unlocked desktop vault is required. Pair a browser once to allow future unlocks.");
                                if !cfg!(any(target_os="linux", windows)) { ui.weak("Browser unlock is not yet available on this platform."); }
                                ui.label(app.core.browser.status());
                                if app.installed_browsers.is_empty() { ui.weak("No supported browser detected on this computer."); }
                                egui::ComboBox::from_id_salt("browser-registration")
                                    .selected_text(if app.installed_browsers.is_empty() { "No browser installed" } else { app.browser_choice.label() }).show_ui(ui, |ui| {
                                        for &browser in &app.installed_browsers {
                                            ui.selectable_value(&mut app.browser_choice, browser, browser.label());
                                        }
                                    });
                                if ui.small_button("Refresh browser list").clicked() {
                                    app.installed_browsers = services::browser_integration::Browser::installed();
                                    if !app.installed_browsers.contains(&app.browser_choice)
                                        && let Some(browser) = app.installed_browsers.first() { app.browser_choice = *browser; }
                                }
                                ui.add_enabled_ui(!app.core.browser_registration_busy, |ui| {
                                    if ui.add_enabled(cfg!(any(target_os="linux", windows)) && !(cfg!(windows) && app.browser_choice == services::browser_integration::Browser::Helium) && !app.installed_browsers.is_empty() && app.core.settings.browser_integration, egui::Button::new("Register selected browser")).clicked() { app.core.register_browser(app.browser_choice); }
                                    if cfg!(windows) && app.browser_choice == services::browser_integration::Browser::Helium {
                                        ui.weak("Helium is detected, but browser unlock registration is not yet supported for Helium on Windows.");
                                    }
                                    if ui.button("Undo browser connection setup").on_hover_text("Restores the previous browser connection, or removes this app’s registration if there was none.").clicked() { app.core.restore_browser_registration(); }
                                    let count = app.core.browser.permanent_approvals();
                                    if ui.add_enabled(count > 0, egui::Button::new(format!("Forget saved approvals ({count})"))).clicked() { app.core.revoke_browser_approvals(); }
                                });
                                ui.weak("In the official extension, enable ‘Unlock with biometrics’. This build uses desktop approval for key release; OS verification requests are not supported.");
                                ui.separator();
                                ui.heading(super::labels::text("SSH agent"));
                                changed |= ui
                                    .checkbox(
                                        &mut app.core.settings.ssh_agent,
                                        super::labels::text("Enable SSH agent"),
                                    )
                                    .changed();
                                ui.label(app.core.ssh_agent.status());
                                ui.weak("Supports SSH authentication and Git signing. Git signing requests have separate approvals.");
                                let ssh_path = app.core.ssh_agent.path().display().to_string();
                                if ui.add(egui::Label::new(egui::RichText::new(&ssh_path).monospace())
                                    .selectable(false).sense(egui::Sense::click()).wrap())
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text("Click to copy the SSH_AUTH_SOCK path")
                                    .clicked()
                                {
                                    app.core.clipboard.copy(ssh_path, services::clipboard::Sensitivity::Normal);
                                    app.core.notify("SSH_AUTH_SOCK path copied", false);
                                }
                                let setup = app.core.ssh_agent.shell_setup();
                                if ui.button(super::labels::text("Copy SSH_AUTH_SOCK command")).clicked() {
                                    app.core.clipboard.copy(
                                        setup.clone(),
                                        services::clipboard::Sensitivity::Normal,
                                    );
                                    app.core.notify("SSH_AUTH_SOCK command copied", false);
                                }
                                ui.add(egui::Label::new(egui::RichText::new(setup).monospace()).wrap());
                            }
                            SettingsTab::Appearance => {
                                ui.heading(super::labels::text("Appearance"));
                                ui.label(crate::fl!("settings-appearance-theme-heading"));
                                egui::ComboBox::from_id_salt("theme")
                                    .selected_text(super::labels::text(
                                        &app.core.settings.theme.to_string(),
                                    ))
                                    .show_ui(ui, |ui| {
                                        for theme in crate::theme::ThemePreference::ALL {
                                            changed |= ui
                                                .selectable_value(
                                                    &mut app.core.settings.theme,
                                                    theme,
                                                    super::labels::text(&theme.to_string()),
                                                )
                                                .changed();
                                        }
                                    });
                                ui.horizontal(|ui| {
                                    ui.label(format!(
                                        "Zoom: {:.0}%",
                                        app.core.settings.zoom_factor.scale() * 100.
                                    ));
                                    if ui.button("−").clicked() {
                                        changed |= app.core.settings.zoom_factor.step_out();
                                    }
                                    if ui.button("+").clicked() {
                                        changed |= app.core.settings.zoom_factor.step_in();
                                    }
                                    if ui.button("Reset").clicked() {
                                        changed |= app.core.settings.zoom_factor.reset();
                                    }
                                });
                                ui.add_space(8.);
                                changed |= ui
                                    .checkbox(
                                        &mut app.core.settings.show_favicons,
                                        super::labels::text("Show website icons"),
                                    )
                                    .changed();
                                ui.weak("Website icons download from your configured server as entries become visible, then reuse the encrypted local cache.");
                                if app.core.settings.show_favicons && let Some(uid) = app.core.active {
                                    let (loaded, pending, failed) = app.core.favicon.counts(&uid);
                                    ui.weak(format!("Icons loaded: {loaded} · Downloading: {pending} · Unavailable: {failed}"));
                                    if let Some(error) = app.core.favicon.failure_message(&uid) {
                                        ui.weak(error);
                                        ui.weak("Failed downloads retry automatically with backoff.");
                                    }
                                    if ui.button("Retry unavailable website icons").clicked() {
                                        app.core.favicon.retry_missing(&uid);
                                        ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
                                    }
                                }
                            }
                            SettingsTab::Connection => {
                                ui.heading(crate::fl!("settings-tab-connection"));
                                if app.core.remote()
                                    && ui
                                        .button("Test account connection (without sync)")
                                        .clicked()
                                {
                                    app.core.probe_account();
                                }
                                if ui.button("Server / mTLS settings").clicked() {
                                    app.profile_open = true;
                                    app.core.ensure_profiles();
                                    if let Some(id) = app
                                        .core
                                        .active
                                        .and_then(|uid| app.core.manager.profile_for(&uid))
                                    {
                                        app.core.profile =
                                            app.core.profiles.as_ref().and_then(|s| s.get(id));
                                    }
                                }
                                ui.heading("Proxy");
                                if let Some(broker) = app.core.proxy_broker() {
                                    proxy_settings(ui, &broker);
                                }
                            }
                        }
                    });
                let height = tabs_height + scroll.content_size.y;
                let height_id = Id::unique("settings-content-height");
                let resize_id = Id::unique("settings-resize-state");
                // Wayland can supply monitor/configure information after the
                // first pass. Also keep the builder's size consistent with the
                // requested size instead of resetting it to the initial 760px.
                let monitor = ui.input(|i| i.viewport().monitor_size).or(monitor);
                let target = settings_height(height, monitor);
                let actual = ui.ctx().viewport_rect().size();
                let previous = ui
                    .ctx()
                    .data(|data| data.get_temp::<(f32, Option<egui::Vec2>, u8)>(resize_id));
                let mut attempts = previous
                    .filter(|(h, m, _)| (height - *h).abs() <= 1. && *m == monitor)
                    .map_or(0, |(_, _, attempts)| attempts);
                if actual.y + 1. < target && attempts < 3 {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                            actual.x, target,
                        )));
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(32));
                    ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
                    attempts += 1;
                } else if actual.y + 1. >= target {
                    attempts = 0;
                }
                ui.ctx().data_mut(|data| {
                    data.insert_temp(height_id, height);
                    data.insert_temp(resize_id, (height, monitor, attempts));
                });
            },
        );
        self.core.settings_open = open && !self.profile_open && !close_for_os_unlock;
        if self.core.settings.uri_match_default != previous_uri_default {
            self.core.refresh_uri_default();
        }
        if changed {
            self.core.save_settings();
            ctx.request_repaint();
        }
    }
    fn generator(&mut self, ctx: &egui::Context) {
        let open = self.native_tool_window(ctx, "generator", "Generator", [600., 540.], |this, ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let app = this;
                let policy_rules = app.core.active.map(|uid|app.core.manager.policy_rules_for(&uid)).unwrap_or_default();
                let policy = &policy_rules.generator;
                let policies_ready = !app.core.remote() || app.core.active.is_some_and(|uid|app.core.manager.last_sync(&uid).is_some());
                if !policies_ready {ui.weak("Synchronize this account to load generator policies first.");}
                if let Some(mode) = policy.mode && app.generator_mode < 2 { app.generator_mode = mode; }
                if app.generator_mode == 0 {
                    app.generator_length = app.generator_length.max(policy.min_length);
                    app.generator_upper |= policy.upper; app.generator_lower |= policy.lower;
                    app.generator_numbers |= policy.numbers; app.generator_special |= policy.special;
                    app.generator_min_numbers = app.generator_min_numbers.max(policy.min_numbers);
                    app.generator_min_special = app.generator_min_special.max(policy.min_special);
                } else if app.generator_mode == 1 {
                    app.generator_words = app.generator_words.max(policy.min_words);
                    app.generator_upper |= policy.capitalize; app.generator_numbers |= policy.include_number;
                }
                if policy.enabled {ui.weak("Organization generator requirements are applied.");}
                ui.horizontal(|ui| {
                    for (i, label) in ["Password", "Passphrase", "Username", "History"].iter().enumerate() {
                        let selected = app.generator_mode == i;
                        let response = ui.add_enabled_ui(i >= 2 || policy.mode.is_none_or(|mode|mode == i), |ui| ui.add_sized([120., 34.], egui::Button::new(super::labels::text(label)).selected(selected))).inner;
                        if response.clicked() { app.generator_mode = i; }
                        if selected {
                            ui.painter().line_segment([response.rect.left_bottom(), response.rect.right_bottom()], egui::Stroke::new(3., ui.visuals().selection.bg_fill));
                        }
                    }
                });
                ui.separator();
                if app.generator_mode == 3 {
                    app.generator_history(ui);
                    return;
                }
                if app.generator_mode == 0 {
                    ui.add(egui::Slider::new(&mut app.generator_length, policy.min_length.max(5)..=128).text("Length"));
                    ui.horizontal(|ui| {
                        ui.add_enabled(!policy.lower, egui::Checkbox::new(&mut app.generator_lower, super::labels::text("a–z")));
                        ui.add_enabled(!policy.upper, egui::Checkbox::new(&mut app.generator_upper, super::labels::text("A–Z")));
                        ui.add_enabled(!policy.numbers, egui::Checkbox::new(&mut app.generator_numbers, super::labels::text("0–9")));
                        ui.add_enabled(!policy.special, egui::Checkbox::new(&mut app.generator_special, super::labels::text("!@#$")));
                    });
                    ui.checkbox(&mut app.generator_avoid_ambiguous,super::labels::text("Avoid ambiguous characters"));
                    ui.add(egui::Slider::new(&mut app.generator_min_numbers,policy.min_numbers..=9).text("Minimum numbers"));
                    ui.add(egui::Slider::new(&mut app.generator_min_special,policy.min_special..=9).text("Minimum special characters"));
                } else if app.generator_mode == 1 {
                    ui.add(egui::Slider::new(&mut app.generator_words, policy.min_words.max(3)..=20).text("Words"));
                    ui.label("Separator");
                    super::text_edit::singleline(ui,&mut app.generator_separator);
                    ui.add_enabled(app.generator_mode != 1 || !policy.capitalize, egui::Checkbox::new(&mut app.generator_upper, super::labels::text("Capitalize")));
                    ui.add_enabled(app.generator_mode != 1 || !policy.include_number, egui::Checkbox::new(&mut app.generator_numbers, super::labels::text("Include number")));
                } else {
                    egui::ComboBox::from_id_salt("username-kind").selected_text(["Word","Subaddress","Catch-all"][app.username_mode]).show_ui(ui,|ui|{for(i,label)in["Word","Subaddress","Catch-all"].iter().enumerate(){ui.selectable_value(&mut app.username_mode,i,*label);}});
                    if app.username_mode==1 {ui.label("Email");super::text_edit::singleline(ui,&mut app.username_email);}
                    if app.username_mode==2 {ui.label("Domain");super::text_edit::singleline(ui,&mut app.username_domain);}
                    ui.add_enabled(app.generator_mode != 1 || !policy.capitalize, egui::Checkbox::new(&mut app.generator_upper, super::labels::text("Capitalize")));
                    ui.add_enabled(app.generator_mode != 1 || !policy.include_number, egui::Checkbox::new(&mut app.generator_numbers, super::labels::text("Include number")));
                }
                if ui
                    .add_enabled(!app.core.generator.busy && (app.generator_mode == 2 || policies_ready), egui::Button::new(super::labels::text("Generate")))
                    .clicked()
                {
                    let request = match app.generator_mode {
                        1 => Generate::Passphrase(PassphraseGeneratorRequest {
                            num_words: app.generator_words.clamp(3, 20),
                            word_separator: app.generator_separator.clone(),
                            capitalize: app.generator_upper,
                            include_number: app.generator_numbers,
                        }),
                        2 => Generate::Username(match app.username_mode {
                            1=>serde_json::from_value(serde_json::json!({"subaddress":{"type":"random","email":app.username_email}})).expect("SDK subaddress schema"),
                            2=>serde_json::from_value(serde_json::json!({"catchall":{"type":"random","domain":app.username_domain}})).expect("SDK catch-all schema"),
                            _=>UsernameGeneratorRequest::Word{capitalize:app.generator_upper,include_number:app.generator_numbers}
                        }),
                        _ => Generate::Password(PasswordGeneratorRequest {
                            length: app.generator_length.clamp(5, 128),
                            lowercase: app.generator_lower,
                            uppercase: app.generator_upper,
                            numbers: app.generator_numbers,
                            special: app.generator_special,
                            avoid_ambiguous:app.generator_avoid_ambiguous,
                            min_number:app.generator_numbers.then_some(app.generator_min_numbers),
                            min_special:app.generator_special.then_some(app.generator_min_special),
                            ..Default::default()
                        }),
                    };
                    app.core.generate(request);
                }
                if app.core.generator.busy {
                    ui.spinner();
                }
                ui.separator();
                ui.label(
                    egui::RichText::new(app.core.generator.output.as_str())
                        .monospace()
                        .size(19.),
                );
                if ui.button(super::labels::text("Copy")).clicked() {
                    app.core.clipboard.copy(
                        app.core.generator.output.to_string(),
                        services::clipboard::Sensitivity::Sensitive,
                    );
                }
            });
        });
        if !open {
            self.core.generator.clear();
        }
        self.core.generator_open = open;
    }
    fn generator_history(&mut self, ui: &mut egui::Ui) {
        let Some(uid) = self.core.active else {
            return;
        };
        if ui.button(super::labels::text("Clear history")).clicked() {
            self.core.manager.clear_password_history(&uid);
        }
        let entries = self.core.manager.password_history(&uid);
        if entries.is_empty() {
            ui.weak(crate::fl!("generator-history-empty"));
        }
        for entry in entries {
            ui.horizontal(|ui| {
                ui.label(
                    entry
                        .created
                        .with_timezone(&chrono::Local)
                        .format("%Y-%m-%d %H:%M")
                        .to_string(),
                );
                if ui.small_button(super::labels::text("Copy")).clicked() {
                    self.core.clipboard.copy(
                        entry.value.clone(),
                        services::clipboard::Sensitivity::Sensitive,
                    );
                }
                ui.add(egui::Label::new(egui::RichText::new(&entry.value).monospace()).wrap());
            });
            ui.separator();
        }
    }
    fn native_tool_window(
        &mut self,
        ctx: &egui::Context,
        id: &'static str,
        title: &str,
        size: [f32; 2],
        mut content: impl FnMut(&mut Self, &mut egui::Ui),
    ) -> bool {
        let mut open = true;
        let scope = self.core.scope();
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of(("tool-window", id)),
            egui::ViewportBuilder::default()
                .with_title(format!("{} – Bitwarden", super::labels::text(title)))
                .with_app_id(crate::assets::DESKTOP_APP_ID)
                .with_icon(crate::assets::window_icon().unwrap_or_default())
                .with_inner_size(size)
                .with_min_inner_size([560., 350.]),
            |ui, class| {
                let _paste_pass = text_edit::begin(ui.ctx());
                let child = ui.ctx().clone();
                ui.style_mut().interaction.selectable_labels = false;
                ui.style_mut().spacing.scroll = egui::style::ScrollStyle::solid();
                ui.style_mut().spacing.scroll.bar_width = 12.;
                ui.style_mut().spacing.scroll.foreground_color = true;
                if !child.input(|i| i.events.is_empty()) {
                    self.core.record_activity();
                }
                child.send_viewport_cmd(egui::ViewportCommand::ContentProtected(
                    !self.core.settings.allow_screenshots,
                ));
                if child.input(|i| i.viewport().close_requested())
                    || child.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
                {
                    open = false;
                } else if class == egui::ViewportClass::EmbeddedWindow {
                    content(self, ui);
                } else {
                    egui::CentralPanel::default().show(ui, |ui| content(self, ui));
                }
                self.drain_clipboard(&child, scope.clone(), None);
            },
        );
        if !open {
            ctx.send_viewport_cmd_to(
                egui::ViewportId::from_hash_of(("tool-window", id)),
                egui::ViewportCommand::Close,
            );
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
        open
    }
    fn export(&mut self, ctx: &egui::Context) {
        let mut open = true;
        egui::Window::new(super::labels::text("Export vault"))
            .open(&mut open)
            .collapsible(false)
            .show(ctx, |ui| {
                let organizations = self
                    .core
                    .active
                    .map(|uid| self.core.manager.list_organizations(&uid))
                    .unwrap_or_default();
                egui::ComboBox::from_id_salt("export-vault")
                    .selected_text(
                        self.export_organization
                            .and_then(|id| organizations.iter().find(|o| o.id == id))
                            .map(|o| o.name.as_str())
                            .unwrap_or("My vault"),
                    )
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.export_organization,
                            None,
                            super::labels::text("My vault"),
                        );
                        for org in &organizations {
                            ui.selectable_value(
                                &mut self.export_organization,
                                Some(org.id),
                                &org.name,
                            );
                        }
                    });
                egui::ComboBox::from_id_salt("export-format")
                    .selected_text(["JSON", "CSV", "Encrypted JSON"][self.export_format])
                    .show_ui(ui, |ui| {
                        for (i, label) in ["JSON", "CSV", "Encrypted JSON"].iter().enumerate() {
                            ui.selectable_value(&mut self.export_format, i, *label);
                        }
                    });
                if self.export_format == 2 {
                    ui.label("Export password");
                    secret(ui, &mut self.export_password, "export-password", false);
                    ui.label("Confirm export password");
                    secret(ui, &mut self.export_confirm, "export-confirm", false);
                } else {
                    ui.weak("JSON and CSV exports are not encrypted.");
                }
                let valid = self.export_format != 2
                    || (!self.export_password.is_empty()
                        && self.export_password == self.export_confirm);
                if ui
                    .add_enabled(
                        valid,
                        egui::Button::new(super::labels::text("Choose destination…")),
                    )
                    .clicked()
                {
                    use bitwarden_exporters::ExportFormat;
                    let format = match self.export_format {
                        1 => ExportFormat::Csv,
                        2 => ExportFormat::EncryptedJson {
                            password: std::mem::take(&mut self.export_password).to_string(),
                        },
                        _ => ExportFormat::Json,
                    };
                    self.export_confirm = Zeroizing::default();
                    self.core.pick_export_path(self.export_organization, format);
                }
            });
        self.core.export_open = open;
        if !open {
            self.core.export_request = None;
            self.export_password = Zeroizing::default();
            self.export_confirm = Zeroizing::default();
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum SettingsTab {
    #[default]
    General,
    Security,
    Integrations,
    Appearance,
    Connection,
}
impl SettingsTab {
    const ALL: [Self; 5] = [
        Self::General,
        Self::Security,
        Self::Integrations,
        Self::Appearance,
        Self::Connection,
    ];
    fn label(self) -> String {
        match self {
            Self::General => crate::fl!("settings-tab-general"),
            Self::Security => crate::fl!("settings-tab-security"),
            Self::Integrations => crate::fl!("settings-tab-integrations"),
            Self::Appearance => crate::fl!("settings-tab-appearance"),
            Self::Connection => crate::fl!("settings-tab-connection"),
        }
    }
}

fn proxy_settings(ui: &mut egui::Ui, broker: &services::accounts::proxy::Broker) {
    ui.horizontal_wrapped(|ui| {
        ui.strong("Source:");
        ui.label(if cfg!(windows) {
            "Windows Internet Settings"
        } else {
            "Environment"
        });
        #[cfg(windows)]
        if ui.small_button("Open proxy settings…").clicked() {
            let _ = open::that("ms-settings:network-proxy");
        }
    });
    ui.weak("Read only. Change settings outside the app, then restart.");
    ui.collapsing("Connection details", |ui| {
        egui::Frame::group(ui.style()).inner_margin(8).show(ui, |ui| {
            let width = ((ui.available_width() - 20.) / 2.).max(80.);
            egui::Grid::new("proxy-connection-details")
                .num_columns(2).spacing([20., 8.]).max_col_width(width).striped(true)
                .show(ui, |ui| {
                    let rows = broker.rows();
                    if rows.is_empty() {
                        ui.strong("Connection:");
                        ui.label("Direct connection");
                        ui.end_row();
                    }
                    for (name, value) in rows.into_iter().filter(|(name, _)| name != "Source") {
                        ui.add(egui::Label::new(egui::RichText::new(format!("{name}:")).strong()).wrap());
                        ui.add(egui::Label::new(egui::RichText::new(value).monospace()).selectable(true).wrap());
                        ui.end_row();
                    }
                });
        });
        #[cfg(not(windows))]
        ui.weak("Uses HTTPS_PROXY, then ALL_PROXY, with NO_PROXY exceptions; lowercase variants are supported.");
    });
    if broker.address().is_some() {
        ui.horizontal_wrapped(|ui| {
            ui.strong("Credentials:");
            let saved = broker.has_credentials();
            if ui
                .small_button(if saved {
                    "Update…"
                } else {
                    "Authenticate…"
                })
                .on_hover_text("Credentials are kept in memory for this app session.")
                .clicked()
            {
                broker.request_auth();
            }
            if saved && ui.small_button("Forget").clicked() {
                broker.forget();
            }
        });
    }
}

fn duration(ui: &mut egui::Ui, label: &str, value: &mut DurationSecs, presets: &[DurationSecs]) {
    ui.horizontal(|ui| {
        ui.label(super::labels::text(label));
        egui::ComboBox::from_id_salt(label)
            .selected_text(value.label())
            .show_ui(ui, |ui| {
                for preset in presets {
                    ui.selectable_value(value, *preset, preset.label());
                }
            });
    });
}

/// Leave room for desktop panels and native window decorations.
fn settings_height(content_height: f32, monitor: Option<egui::Vec2>) -> f32 {
    let limit = monitor.map_or(content_height + 24., |size| (size.y - 96.).max(350.));
    (content_height + 24.).clamp(350., limit.max(350.))
}

impl Application {
    fn folder_dialog(&mut self, ctx: &egui::Context) {
        let Some(editor) = self.core.folder_editor.as_ref() else {
            if let Some(previous) = self.folder_seen.take() {
                ctx.send_viewport_cmd_to(
                    egui::ViewportId::from_hash_of(("folder-editor", previous)),
                    egui::ViewportCommand::Close,
                );
            }
            return;
        };
        let id = editor.id;
        let fresh = self.folder_seen != Some(id);
        self.folder_seen = Some(id);
        let title = if editor.deleting {
            "Delete folder"
        } else if editor.target.is_some() {
            "Rename folder"
        } else {
            "New folder"
        };
        let mut submit = false;
        let mut cancel = false;
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of(("folder-editor",id)),egui::ViewportBuilder::default()
            .with_title(title).with_app_id(crate::assets::DESKTOP_APP_ID).with_icon(crate::assets::window_icon().unwrap_or_default())
            .with_inner_size([500.,280.]).with_min_inner_size([360.,220.]).with_active(fresh),|ui,_class| {
                let _paste_pass = text_edit::begin(ui.ctx());
            if fresh {ui.ctx().send_viewport_cmd(egui::ViewportCommand::Focus);}
            cancel=ui.ctx().input(|i|i.viewport().close_requested()||i.key_pressed(Key::Escape));
            egui::CentralPanel::default().show(ui,|ui| {
                let Some(editor)=self.core.folder_editor.as_mut() else{return;};
                ui.heading(title);
                ui.add_enabled_ui(!editor.busy,|ui| {
                    if editor.deleting {
                        ui.label(format!("Delete “{}”?",editor.name));
                        ui.label("Entries will be kept in the vault without this folder. Other folders, including nested folders, are kept.");
                    } else {
                        ui.label("Folder name (use / for nested folders)");
                        let response=ui.add(super::text_edit::edit(egui::TextEdit::singleline(&mut editor.name).char_limit(1000).desired_width(f32::INFINITY), false, false));
                        if fresh {response.request_focus();}
                        if response.lost_focus()&&ui.input(|i|i.key_pressed(Key::Enter)) {submit=true;}
                    }
                    if let Some(error)=&editor.error {ui.colored_label(egui::Color32::RED,error);}
                    ui.horizontal(|ui| {
                        let cancel_button=ui.button("Cancel");
                        if fresh&&editor.deleting {cancel_button.request_focus();}
                        cancel|=cancel_button.clicked();
                        submit|=ui.add_enabled(editor.deleting||!editor.name.trim().is_empty(),egui::Button::new(if editor.deleting {"Delete folder"} else {"Save"})).clicked();
                    });
                });
                if editor.busy {ui.horizontal(|ui|{ui.spinner();ui.label("Synchronizing folder…");});}
            });
        });
        if cancel {
            self.core.folder_editor = None;
        } else if submit {
            self.core.submit_folder();
        }
    }
}

impl Application {
    fn placement_dialog(&mut self, ctx: &egui::Context) {
        // Use the existing GL context: creating an immediate native viewport can
        // fail with GLXBadWindow and panic before egui invokes its callback.
        if self.core.prompt.is_some() {
            return;
        }
        let Some(editor) = self.core.placement_editor.as_ref() else {
            self.placement_seen = None;
            return;
        };
        let id = editor.id;
        let cipher = editor.cipher;
        let fresh = self.placement_seen != Some(id);
        self.placement_seen = Some(id);
        let Some(uid) = self.core.active else {
            return;
        };
        let organizations = self.core.manager.placement_organizations(&uid, cipher);
        let collections = self
            .core
            .current_cache()
            .map(|c| c.collections.clone())
            .unwrap_or_default();
        let mut submit = false;
        let mut cancel = false;
        let response = egui::Modal::new(Id::unique(("placement", id))).show(ctx, |ui| {
                ui.set_width(520.);
                egui::ScrollArea::vertical().id_salt("placement-content").max_height((ctx.content_rect().height()-120.).clamp(160., 600.)).show(ui,|ui|{
                let Some(editor)=self.core.placement_editor.as_mut() else{return;};
                ui.heading("Vault and collections");
                ui.add_enabled_ui(!editor.busy,|ui|{
                    if let Some(org)=editor.original_organization {
                        ui.label(format!("Organization: {}",organizations.iter().find(|o|o.id==org).map_or("Unavailable organization",|o|o.name.as_str())));
                        ui.weak("Organization-owned items stay in their organization.");
                    } else {
                        let before=editor.organization;
                        egui::ComboBox::from_id_salt("placement-org").selected_text(organizations.iter().find(|o|Some(o.id)==editor.organization).map_or("Choose organization…",|o|o.name.as_str()))
                            .show_ui(ui,|ui|{for org in &organizations {ui.selectable_value(&mut editor.organization,Some(org.id),&org.name);}});
                        if before!=editor.organization {editor.collections.clear();editor.acknowledged=false;}
                        ui.label("Moving this item transfers ownership to the organization. Other members may gain access. You cannot move it back to My vault using this app.");
                    }
                    ui.label("Collections");
                    egui::ScrollArea::vertical().id_salt("placement-collections").max_height(180.).show(ui,|ui|{
                        let mut found=false;
                        for collection in collections.iter().filter(|c|Some(c.organization_id)==editor.organization) {
                            found=true;
                            let mut selected=editor.collections.contains(&collection.id);
                            if ui.add_enabled(!collection.read_only&&!collection.hide_passwords,egui::Checkbox::new(&mut selected,&collection.name))
                                .on_disabled_hover_text("This collection assignment cannot be changed with your permissions").changed() {
                                if selected {editor.collections.push(collection.id);} else {editor.collections.retain(|id|*id!=collection.id);}
                            }
                        }
                        if !found {ui.weak("No available collections. Check organization access in the web vault, then synchronize.");}
                    });
                    if editor.original_organization.is_none() {ui.checkbox(&mut editor.acknowledged,"I understand that ownership will be transferred to the organization");}
                    if let Some(error)=&editor.error {ui.colored_label(ui.visuals().error_fg_color,error);}
                    ui.horizontal(|ui|{
                        let response=ui.button("Cancel"); if fresh {response.request_focus();} cancel|=response.clicked();
                        let ready=editor.organization.is_some()&&!editor.collections.is_empty()&&(editor.original_organization.is_some()||editor.acknowledged);
                        submit|=ui.add_enabled(ready,egui::Button::new(if editor.original_organization.is_none(){"Move to organization"}else{"Save collections"})).clicked();
                    });
                });
                if editor.busy {ui.horizontal(|ui|{ui.spinner();ui.label("Synchronizing vault and collections…");});}
                });
        });
        cancel |= response.should_close();
        if cancel {
            self.core.placement_editor = None;
            self.core.cancel_prompt();
        } else if submit {
            self.core.submit_placement();
        }
    }
}

impl Application {
    fn proxy_dialog(&mut self, ctx: &egui::Context) {
        let Some(id) = self.core.proxy_auth.as_ref().map(|f| f.challenge.id) else {
            if let Some(previous) = self.proxy_seen.take() {
                ctx.send_viewport_cmd_to(
                    egui::ViewportId::from_hash_of(("proxy-auth", previous)),
                    egui::ViewportCommand::Close,
                );
            }
            return;
        };
        let fresh = self.proxy_seen != Some(id);
        self.proxy_seen = Some(id);
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of(("proxy-auth", id)),
            egui::ViewportBuilder::default()
                .with_title("Proxy authentication")
                .with_app_id(crate::assets::DESKTOP_APP_ID)
                .with_icon(crate::assets::window_icon().unwrap_or_default())
                .with_inner_size([520., 360.])
                .with_min_inner_size([420., 320.])
                .with_always_on_top()
                .with_active(fresh),
            |ui, _| {
                let _paste_pass = text_edit::begin(ui.ctx());
                egui::CentralPanel::default().show(ui, |ui| self.proxy_content(ui, fresh));
            },
        );
    }
    pub(super) fn proxy_content(&mut self, ui: &mut egui::Ui, fresh: bool) {
        if fresh {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        let mut submit = false;
        let mut cancel = ui.input(|i| i.viewport().close_requested() || i.key_pressed(Key::Escape));
        egui::ScrollArea::vertical().show(ui,|ui|{
            let Some(form)=self.core.proxy_auth.as_mut()else{return;};
            ui.heading("Proxy authentication");ui.label(&form.challenge.address);
            ui.label("HTTP Basic authentication. Credentials stay in memory for this app session.");
            if form.challenge.rejected{ui.colored_label(ui.visuals().error_fg_color,"The proxy rejected the previous credentials.");}
            ui.label("Username");
            let username=ui.add(super::text_edit::edit(egui::TextEdit::singleline(&mut *form.username).char_limit(1024).desired_width(f32::INFINITY), false, false));
            if fresh{username.request_focus();}
            ui.label("Password");
            let password=secret(ui,&mut form.password,("proxy-password",form.challenge.id),false);
            submit|=password.lost_focus()&&ui.input(|i|i.key_pressed(Key::Enter));
            if let Some(error)=&form.error{ui.colored_label(ui.visuals().error_fg_color,error);}
            ui.weak("After saving, retry sign-in or synchronize. WebSocket reconnects use these credentials automatically. Pending writes are not resent.");
            ui.horizontal(|ui|{
                cancel|=ui.button("Cancel").clicked();
                submit|=ui.add_enabled(!form.username.is_empty(),egui::Button::new("Save credentials")).clicked();
            });
        });
        if cancel {
            self.core.cancel_proxy();
        } else if submit {
            self.core.submit_proxy();
        }
    }
}

impl Application {
    fn bulk_action_dialog(&mut self, ctx: &egui::Context) {
        if self.core.prompt.is_some() {
            return;
        }
        let Some(batch) = self.core.bulk_action.as_mut() else {
            return;
        };
        let total = batch.targets.len();
        let complete = batch.completed == total && !batch.uploading && batch.prepared.is_empty();
        let mut confirm = false;
        let mut cancel = false;
        let response = egui::Modal::new(Id::unique(("bulk-action", batch.request))).show(ctx, |ui| {
            ui.set_width(480.);
            ui.heading(batch.kind.title());
            if !batch.confirmed {
                match &mut batch.kind {
                    crate::core::model::BulkActionKind::Trash => {
                        ui.label(format!("Move all {total} selected entries to Trash, including any selected primary?"));
                        ui.label("Entries can be restored until the server purges them.");
                    }
                    crate::core::model::BulkActionKind::Archive => {ui.label(format!("Archive all {total} selected entries? They will remain available in Archive."));}
                    crate::core::model::BulkActionKind::Matching(options) => {
                        ui.label(format!("Update matching rules in up to {total} selected entries. URL text and other fields stay unchanged."));
                        ui.label("Only URLs under this domain (optional)");
                        super::text_edit::singleline(ui,&mut options.domain);
                        ui.weak("Includes this exact host and its subdomains. Leave empty to include all selected URLs.");
                        ui.checkbox(&mut options.only_base_domain, "Only change rules currently using Base domain");
                        ui.label("New matching mode");
                        egui::ComboBox::from_id_salt("bulk-uri-match").selected_text(options.mode.map(|mode| services::uri_matching::LABELS[mode as usize]).unwrap_or("Default")).show_ui(ui, |ui| {
                            ui.selectable_value(&mut options.mode, None, "Default");
                            for (index,label) in services::uri_matching::LABELS.iter().enumerate() {ui.selectable_value(&mut options.mode, services::uri_matching::from_number(Some(index as u64)), *label);}
                        });
                        if options.mode == Some(bitwarden_vault::UriMatchType::RegularExpression) {ui.weak("Existing URL text will be interpreted as a regular expression. Edit individual rules if you need different patterns.");}
                        if let Err(error) = options.validate() {ui.colored_label(ui.visuals().error_fg_color, error);}
                        ui.weak("Entries with no matching URL rules are skipped. Changed entries are prepared locally, then uploaded together in one synchronization pass.");
                    }
                }
                confirm = ui.button("Apply to selected entries").clicked();
            } else {
                ui.label(format!("{} of {total} entries {}", batch.completed, if matches!(batch.kind, crate::core::model::BulkActionKind::Matching(_)) && !complete {"prepared locally"} else {"completed"}));
                if !batch.prepared.is_empty() && batch.error.is_some() { ui.weak("Prepared edits remain as encrypted local drafts. Close this dialog and synchronize to reconcile them before retrying."); }
                if let Some(error) = &batch.error {ui.colored_label(ui.visuals().error_fg_color, error);}
                else if !complete {ui.spinner(); if batch.uploading {ui.label("Waiting for server confirmation…");}}
            }
            if batch.waiting || batch.refreshing || batch.uploading {ui.weak("Stopping cancels remaining steps. Prepared local drafts are retained; an upload already in progress may still complete.");}
            cancel = ui.button(if complete || batch.error.is_some() {"Close"} else if batch.confirmed {"Stop remaining steps"} else {"Cancel"}).clicked();
        });
        if cancel || response.should_close() {
            self.core.cancel_bulk_action();
        } else if confirm {
            self.core.confirm_bulk_action();
        }
    }
}
