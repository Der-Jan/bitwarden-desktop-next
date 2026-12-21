use super::*;
use crate::{
    core::{model::Request, vault::kind},
    services::{
        vault_navigation::*,
        vault_sort::{SortColumn, SortDirection},
    },
};
use bitwarden_vault::{CipherListViewType, CipherType};
use egui::{Modifiers, Sense};
use egui_extras::{Column, TableBuilder};
const ROW_HEIGHT: f32 = 30.;

pub const TYPES: &[(CipherType, &str)] = &[
    (CipherType::Login, "Logins"),
    (CipherType::SecureNote, "Secure notes"),
    (CipherType::Card, "Cards"),
    (CipherType::Identity, "Identities"),
    (CipherType::SshKey, "SSH keys"),
    (CipherType::BankAccount, "Bank accounts"),
    (CipherType::DriversLicense, "Driver’s licenses"),
    (CipherType::Passport, "Passports"),
];
impl Application {
    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        if self.core.settings.sidebar_collapsed {
            egui::Panel::left("collapsed-navigation")
                .exact_size(44.)
                .show(ui, |ui| {
                    if ui
                        .add(
                            egui::Button::image(symbol(crate::assets::SIDEBAR_EXPAND))
                                .image_tint_follows_text_color(true),
                        )
                        .on_hover_text("Expand sidebar")
                        .clicked()
                    {
                        self.core.settings.sidebar_collapsed = false;
                        self.core.save_settings();
                    }
                });
            return;
        }
        egui::Panel::left("navigation")
            .default_size(225.)
            .min_size(175.)
            .resizable(true)
            .show(ui, |ui| {
                egui::Frame::NONE
                    .inner_margin(egui::Margin {
                        top: 11,
                        bottom: 5,
                        left: 0,
                        right: 0,
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::Image::from_bytes(
                                    "bytes://password-manager.svg",
                                    crate::assets::PASSWORD_MANAGER_LOGO,
                                )
                                .tint(if ui.visuals().dark_mode {
                                    egui::Color32::WHITE
                                } else {
                                    egui::Color32::from_rgb(22, 92, 225)
                                })
                                .fit_to_exact_size(egui::vec2(170., 42.)),
                            );
                            if ui
                                .add(
                                    egui::Button::image(symbol(crate::assets::SIDEBAR_COLLAPSE))
                                        .small()
                                        .image_tint_follows_text_color(true),
                                )
                                .on_hover_text("Collapse sidebar")
                                .clicked()
                            {
                                self.core.settings.sidebar_collapsed = true;
                                self.core.save_settings();
                            }
                        });
                    });
                let accounts = self.core.manager.accounts();
                let selected = accounts
                    .iter()
                    .find(|a| Some(a.user_id) == self.core.active)
                    .map(|a| a.email.clone())
                    .unwrap_or_default();
                egui::ComboBox::from_id_salt("account")
                    .width(ui.available_width())
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        for a in accounts {
                            if ui
                                .selectable_label(
                                    Some(a.user_id) == self.core.active,
                                    format!(
                                        "{}{}",
                                        a.email,
                                        if a.locked { " (locked)" } else { "" }
                                    ),
                                )
                                .clicked()
                            {
                                self.core.switch_user(a.user_id);
                            }
                        }
                        if ui.button(super::labels::text("Add account")).clicked() {
                            self.core.add_account();
                        }
                    });
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt("navigation-scroll")
                    .show(ui, |ui| {
                        let mut filter = self.core.filter;
                        self.group(ui, NavigationGroup::Vaults, "Vaults", |app, ui| {
                            ui.selectable_value(
                                &mut filter.scope,
                                VaultScope::All,
                                super::labels::text("All vaults"),
                            );
                            ui.selectable_value(
                                &mut filter.scope,
                                VaultScope::Personal,
                                "My vault",
                            );
                            if let Some(uid) = app.core.active {
                                for org in app.core.manager.list_organizations(&uid) {
                                    ui.selectable_value(
                                        &mut filter.scope,
                                        VaultScope::Organization(org.id),
                                        org.name,
                                    );
                                }
                            }
                        });
                        self.group(ui, NavigationGroup::View, "View", |_, ui| {
                            use crate::assets;
                            for (value, icon, label) in [
                                (VaultSection::Active, assets::VIEW_ALL, "All items"),
                                (VaultSection::Favorites, assets::FAVORITES, "Favorites"),
                                (VaultSection::Duplicates, assets::DUPLICATES, "Duplicates"),
                                (VaultSection::Archive, assets::ARCHIVE_ITEM, "Archive"),
                                (VaultSection::Trash, assets::MOVE_TO_TRASH, "Trash"),
                            ] {
                                navigation_row(ui, &mut filter.section, value, icon, label);
                            }
                        });
                        self.group(ui, NavigationGroup::Types, "Item types", |_, ui| {
                            navigation_row(
                                ui,
                                &mut filter.category,
                                None,
                                crate::assets::ITEM_ALL,
                                "All types",
                            );
                            for &(kind, label) in TYPES {
                                navigation_row(
                                    ui,
                                    &mut filter.category,
                                    Some(kind),
                                    item_symbol(kind).0,
                                    label,
                                );
                            }
                        });
                        let folders = self
                            .core
                            .current_cache()
                            .map(|c| {
                                c.folders
                                    .iter()
                                    .map(|f| (f.id, f.name.clone()))
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default();
                        self.group(ui, NavigationGroup::Folders, "Folders", |app, ui| {
                            if ui.small_button("+ New folder").clicked() {
                                app.core.open_folder(None, false);
                            }
                            ui.selectable_value(
                                &mut filter.folder,
                                FolderFilter::All,
                                "All folders",
                            );
                            ui.selectable_value(
                                &mut filter.folder,
                                FolderFilter::None,
                                "No folder",
                            );
                            for (id, name) in folders {
                                ui.selectable_value(
                                    &mut filter.folder,
                                    FolderFilter::Folder(id),
                                    &name,
                                )
                                .context_menu(|ui| {
                                    if ui.button("Rename folder…").clicked() {
                                        app.core.open_folder(Some(id), false);
                                        ui.close();
                                    }
                                    if ui.button("New subfolder…").clicked() {
                                        app.core.open_folder(None, false);
                                        if let Some(editor) = app.core.folder_editor.as_mut() {
                                            editor.name = format!("{name}/");
                                        }
                                        ui.close();
                                    }
                                    if ui.button("Delete folder…").clicked() {
                                        app.core.open_folder(Some(id), true);
                                        ui.close();
                                    }
                                });
                            }
                        });
                        let collections = self
                            .core
                            .current_cache()
                            .map(|c| c.collections.clone())
                            .unwrap_or_default();
                        self.group(ui, NavigationGroup::Collections, "Collections", |_, ui| {
                            ui.selectable_value(
                                &mut filter.collection,
                                CollectionFilter::All,
                                "All collections",
                            );
                            ui.selectable_value(
                                &mut filter.collection,
                                CollectionFilter::None,
                                "No collection",
                            );
                            for c in collections {
                                ui.selectable_value(
                                    &mut filter.collection,
                                    CollectionFilter::Collection(c.id),
                                    c.name,
                                );
                            }
                        });
                        if filter != self.core.filter {
                            self.core.screen = Screen::Vault;
                            self.core.set_filter(filter);
                        }
                        ui.add_enabled_ui(false, |ui| {
                            self.group(ui, NavigationGroup::Send, "Send", |_, ui| {
                                ui.selectable_label(false, "Sends")
                                    .on_disabled_hover_text("Not available yet");
                            });
                        });
                    });
            });
    }
    fn group(
        &mut self,
        ui: &mut egui::Ui,
        id: NavigationGroup,
        label: &str,
        body: impl FnOnce(&mut Self, &mut egui::Ui),
    ) {
        let collapsed = self.core.settings.collapsed_navigation_groups.contains(&id);
        if ui
            .add(
                egui::Button::image_and_text(
                    symbol(if collapsed {
                        crate::assets::CHEVRON_RIGHT
                    } else {
                        crate::assets::CHEVRON_DOWN
                    }),
                    super::typography::bold_text(ui.ctx(), label),
                )
                .image_tint_follows_text_color(true)
                .frame(false),
            )
            .clicked()
        {
            if collapsed {
                self.core.settings.collapsed_navigation_groups.remove(&id);
            } else {
                self.core.settings.collapsed_navigation_groups.insert(id);
            }
            self.core.save_settings();
        }
        if !self.core.settings.collapsed_navigation_groups.contains(&id) {
            ui.indent(id, |ui| body(self, ui));
        }
        ui.add_space(5.);
    }
    fn filter_title(&self) -> String {
        let f = self.core.filter;
        let mut parts = vec![match f.scope {
            VaultScope::All => "All vaults".into(),
            VaultScope::Personal => "My vault".into(),
            VaultScope::Organization(id) => self
                .core
                .active
                .and_then(|uid| {
                    self.core
                        .manager
                        .list_organizations(&uid)
                        .into_iter()
                        .find(|o| o.id == id)
                })
                .map(|o| o.name)
                .unwrap_or("Organization".into()),
        }];
        if let Some(category) = f.category {
            parts.push(
                TYPES
                    .iter()
                    .find(|(t, _)| *t == category)
                    .map(|(_, s)| *s)
                    .unwrap_or("Items")
                    .into(),
            );
        }
        if f.section != VaultSection::Active {
            parts.push(format!("{:?}", f.section));
        }
        match f.folder {
            FolderFilter::None => parts.push("No folder".into()),
            FolderFilter::Folder(id) => {
                if let Some(folder) = self
                    .core
                    .current_cache()
                    .and_then(|c| c.folders.iter().find(|f| f.id == id))
                {
                    parts.push(folder.name.clone());
                }
            }
            _ => {}
        }
        if let CollectionFilter::Collection(id) = f.collection
            && let Some(c) = self
                .core
                .current_cache()
                .and_then(|c| c.collections.iter().find(|c| c.id == id))
        {
            parts.push(c.name.clone());
        }
        if f.collection == CollectionFilter::None {
            parts.push("No collection".into());
        }
        parts.join(" / ")
    }
    pub(super) fn vault_status(&self, ui: &mut egui::Ui) {
        let count = self
            .core
            .current_cache()
            .map_or(0, |cache| cache.visible.len());
        ui.horizontal(|ui| {
            ui.label(crate::fl!("vault-visible-count", count = count));
            if let Some(sync) = self.core.active.and_then(|uid| self.core.sync.get(&uid)) {
                if sync.busy {
                    ui.separator();
                    ui.spinner();
                    ui.label(crate::fl!("vault-sync-running"));
                }
                if let Some(error) = &sync.error {
                    ui.separator();
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(error).color(ui.visuals().error_fg_color),
                        )
                        .truncate(),
                    )
                    .on_hover_text(error);
                }
            }
        });
    }

    pub(super) fn vault(&mut self, ui: &mut egui::Ui) {
        // Labels must not steal row clicks or offer an unscoped copy path.
        ui.style_mut().interaction.selectable_labels = false;
        ui.horizontal(|ui| {
            ui.heading(
                egui::RichText::new(self.filter_title()).size(super::typography::TITLE_SIZE),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_enabled_ui(true, |ui| {
                    ui.menu_button("+ New", |ui| {
                        for (kind, label) in TYPES {
                            if ui.button(super::labels::text(label)).clicked() {
                                self.core.new_item(*kind);
                                ui.close();
                            }
                        }
                    });
                });
            });
        });
        ui.horizontal(|ui| {
            let mut query = self.core.query.clone();
            let response = ui.add_sized(
                [ui.available_width() - 75., 30.],
                super::text_edit::edit(
                    egui::TextEdit::singleline(&mut query)
                        .id(Id::unique("vault-search"))
                        .hint_text("Search vault"),
                    false,
                    false,
                )
                .id(Id::unique("vault-search")),
            );
            if self.focus_search {
                response.request_focus();
                self.focus_search = false;
            }
            if ui.button("Clear").clicked() {
                query.clear();
            }
            if query != self.core.query {
                self.core.set_query(query);
            }
        });
        if matches!(
            self.core.filter.section,
            VaultSection::Duplicates | VaultSection::Active
        ) {
            ui.horizontal_wrapped(|ui| {
                let idle = self.core.bulk_action.is_none() && self.core.merge.is_none();
                let selected = !self.core.duplicate_selection.is_empty();
                ui.label(format!("{} selected", self.core.duplicate_selection.len()));
                if self.core.filter.section == VaultSection::Duplicates && ui.add_enabled(idle && self.core.duplicate_selection.len() >= 2, egui::Button::new("Merge selected…")).clicked() {
                    self.core.begin_merge(self.core.duplicate_selection.clone());
                }
                if icon_button(ui, idle && selected, crate::assets::MOVE_TO_TRASH, crate::fl!("items-trash")) {self.core.begin_bulk_action(crate::core::model::BulkActionKind::Trash);}
                if icon_button(ui, idle && selected && self.core.remote(), crate::assets::ARCHIVE_ITEM, crate::fl!("items-archive")) {self.core.begin_bulk_action(crate::core::model::BulkActionKind::Archive);}
                if ui.add_enabled(idle && selected, egui::Button::new("Change matching…")).clicked() {self.core.begin_bulk_action(crate::core::model::BulkActionKind::Matching(Default::default()));}
                if ui.add_enabled(idle, egui::Button::new("Select all")).on_hover_text("Select all entries in the current filtered list, including rows outside the visible scroll area").clicked() {self.core.select_all_visible();}
                if ui.add_enabled(idle && selected, egui::Button::new("Clear selection")).clicked() {self.core.duplicate_selection.clear();}
            });
        }
        if self.core.filter.section == VaultSection::Duplicates {
            ui.weak("Saved URL matching rules are compared within the selected vault and folder filters. Usernames and passwords may differ.");
            if let Some(cache) = self.core.current_cache() {
                if cache.duplicate_report.is_none() && cache.duplicate_error.is_none() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.weak("Comparing website rules…");
                    });
                }
                if let Some(error) = &cache.duplicate_error {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
                if let Some(report) = &cache.duplicate_report {
                    if report.invalid_rules > 0 {
                        ui.weak(format!(
                            "{} invalid or unsupported URL rules were skipped.",
                            report.invalid_rules
                        ));
                    }
                    if report.limited {
                        ui.weak("Some URL rules exceeded the comparison limit.");
                    }
                }
            }
        }
        if let Some(count) = self
            .core
            .active
            .map(|uid| self.core.manager.local_edit_count(&uid))
            .filter(|count| *count > 0)
        {
            ui.weak(format!(
                "{count} pending local changes — File → Synchronize retries the upload"
            ));
        }
        if let Some(uid) = self.core.active {
            let conflicts = self.core.manager.local_conflicts(&uid);
            if !conflicts.is_empty() {
                ui.collapsing(format!("{} sync conflicts / unconfirmed updates",conflicts.len()), |ui| {
                    ui.label("Server versions stay current. Drafts are retained and will not be uploaded automatically. Review and save a draft to reapply and synchronize it.");
                    for id in conflicts {
                        let item = self.core.current_cache().and_then(|c|c.all.iter().find(|v|v.id==Some(id))).cloned();
                        ui.push_id(id, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(item.as_ref().map_or_else(||format!("Unavailable server entry ({id})"),|i|i.name.clone()));
                                if ui.add_enabled(item.is_some() && !self.core.manager.is_local_creation(&uid,id),egui::Button::new("Server version")).clicked() {self.core.request(crate::core::model::Request::Read(id));}
                                if ui.add_enabled(item.as_ref().is_some_and(|i|i.edit&&i.view_password),egui::Button::new("Review local draft…")).clicked() {self.core.request(crate::core::model::Request::ReviewLocal(id));}
                                ui.menu_button("Discard draft…", |ui| {
                                    ui.label("Permanently discard these local changes?");
                                    if ui.button("Confirm discard").clicked() {self.core.request(crate::core::model::Request::DiscardLocal(id));ui.close();}
                                });
                            });
                        });
                    }
                });
            }
        }
        if self
            .core
            .active
            .is_some_and(|uid| self.core.manager.has_placement_intent(&uid))
        {
            ui.group(|ui| {
                ui.label("An organization/collection change is awaiting confirmation. It will not be repeated automatically.");
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Check server").clicked() { self.core.check_folder_outcome(); }
                    ui.menu_button("Dismiss local record…",|ui| {
                        ui.label("This clears only the local record. It does not undo sharing or collection changes on the server.");
                        if ui.button("Confirm dismiss").clicked() { self.core.dismiss_placement_intent(); ui.close(); }
                    });
                });
            });
        }
        if self
            .core
            .active
            .is_some_and(|uid| self.core.manager.has_archive_intent(&uid))
        {
            ui.group(|ui| {
                ui.label("An item change is awaiting confirmation. Check the server before repeating it.");
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Check server").clicked() {self.core.check_folder_outcome();}
                    ui.menu_button("Dismiss local record…",|ui| {
                        ui.label("This only clears the local record. It does not undo a server change.");
                        if ui.button("Confirm dismiss").clicked() {self.core.dismiss_archive_intent();ui.close();}
                    });
                });
            });
        }
        if self
            .core
            .active
            .is_some_and(|uid| self.core.manager.has_folder_intent(&uid))
        {
            ui.group(|ui| {
                ui.label("A folder request is awaiting reconciliation. Synchronize to check its outcome before repeating it.");
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Check server").clicked() {self.core.check_folder_outcome();}
                    ui.menu_button("Dismiss pending record…",|ui| {
                        ui.label("This only clears the local request record. The server may already have applied the change. Check your folders before creating another copy.");
                        if ui.button("Confirm dismiss").clicked() {self.core.dismiss_folder_intent();ui.close();}
                    });
                });
            });
        }
        if self
            .core
            .active
            .is_some_and(|uid| self.core.manager.has_attachment_intent(&uid))
        {
            ui.group(|ui| {
                ui.label("An attachment operation is unconfirmed. Check the server, download to verify, or remove an incomplete attachment before uploading another copy.");
                if ui.button("Check server").clicked(){self.core.check_folder_outcome();}
                ui.menu_button("Dismiss local request record…",|ui| {
                    ui.label("This does not remove a server attachment. Check for an existing or incomplete file before uploading again.");
                    if ui.button("Confirm dismiss").clicked(){self.core.dismiss_attachment_intent();ui.close();}
                });
            });
        }
        let area = ui.available_rect_before_wrap();
        let list_id = Id::unique("vault-list-focus");
        let focus = ui.interact(area, list_id, Sense::focusable_noninteractive());
        ui.ctx().memory_mut(|m| {
            m.set_focus_lock_filter(
                list_id,
                egui::EventFilter {
                    vertical_arrows: true,
                    escape: true,
                    ..Default::default()
                },
            )
        });
        if self.list_focus {
            focus.request_focus();
            self.list_focus = false;
        }
        if focus.has_focus() && !self.any_modal() {
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                self.core.close_details();
            }
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown)) {
                self.core.navigate(true);
            }
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp)) {
                self.core.navigate(false);
            }
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter))
                && let Some(id) = self.core.selected
            {
                self.core.request(Request::Read(id));
            }
            let down = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::PageDown));
            let up = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::PageUp));
            if (down || up)
                && let Some(c) = self.core.current_cache()
            {
                let current = c
                    .visible
                    .iter()
                    .position(|v| v.id == self.core.selected)
                    .unwrap_or(0);
                let page =
                    (area.height() / (ROW_HEIGHT + ui.spacing().item_spacing.y)).max(1.) as usize;
                let next = if down {
                    current.saturating_add(page)
                } else {
                    current.saturating_sub(page)
                }
                .min(c.visible.len().saturating_sub(1));
                if let Some(id) = c.visible.get(next).and_then(|v| v.id) {
                    self.core.request(Request::Read(id));
                    self.core.scroll_to = Some(next);
                }
            }
        }
        let mut clicked = None;
        let mut sort = None;
        let selected = self.core.selected;
        let sorting = self.core.settings.vault_sort;
        // A refresh briefly has no rows (and duplicate analysis may still be
        // pending). Keep the offset until the replacement projection is ready.
        let list_ready = self.core.current_cache().is_some_and(|cache| {
            self.core.filter.section != VaultSection::Duplicates
                || cache.duplicate_report.is_some()
                || cache.duplicate_error.is_some()
        });
        let scroll = if list_ready {
            self.core.scroll_to.take()
        } else {
            None
        };
        let restore_offset = if list_ready {
            self.restore_offset.take()
        } else {
            None
        };
        let mut measured_offset = self.list_offset;
        let show_icons = self.core.settings.show_favicons;
        let uid = self.core.active;
        let favicon = self.core.favicon.clone();
        let textures = &mut self.icon_textures;
        // Borrow the cached projection: no vault-sized clone or sorting during drawing.
        let selectable = matches!(
            self.core.filter.section,
            VaultSection::Duplicates | VaultSection::Active
        );
        let mut merge_selection = std::mem::take(&mut self.core.duplicate_selection);
        if !selectable {
            merge_selection.clear();
        }
        let items = self
            .core
            .current_cache()
            .map(|c| c.visible.as_slice())
            .unwrap_or(&[]);
        egui::ScrollArea::horizontal()
            .id_salt("vault-horizontal")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(area.width().max(760.));
                let mut table = TableBuilder::new(ui)
                    .id_salt("vault-table-username")
                    .resizable(true)
                    .sense(Sense::CLICK)
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                    .column(Column::remainder().at_least(180.).clip(true))
                    .column(Column::initial(180.).clip(true))
                    .column(Column::initial(145.).clip(true))
                    .column(Column::initial(220.).clip(true))
                    .auto_shrink([false, false]);
                if let Some(offset) = restore_offset {
                    table = table.vertical_scroll_offset(offset);
                }
                if let Some(row) = scroll {
                    table = table.scroll_to_row(row, None);
                }
                let output = table
                    .header(28., |mut header| {
                        let url_column = if SortColumn::URL_MODES.contains(&sorting.column) {
                            sorting.column
                        } else {
                            SortColumn::BaseUrl
                        };
                        for column in [
                            SortColumn::Name,
                            SortColumn::Username,
                            SortColumn::LastChanged,
                            url_column,
                        ] {
                            header.col(|ui| {
                                if column == url_column {
                                    let hint = crate::fl!("vault-sort-by");
                                    ui.menu_image_button(
                                        symbol(crate::assets::CHEVRON_DOWN)
                                            .tint(ui.visuals().text_color())
                                            .alt_text(hint.clone()),
                                        |ui| {
                                            for mode in SortColumn::URL_MODES {
                                                if ui
                                                    .selectable_label(
                                                        sorting.column == mode,
                                                        mode.label(),
                                                    )
                                                    .clicked()
                                                {
                                                    sort = Some(mode);
                                                    ui.close();
                                                }
                                            }
                                        },
                                    )
                                    .response
                                    .on_hover_text(hint);
                                }
                                let image = (sorting.column == column).then(|| {
                                    if sorting.direction == SortDirection::Ascending {
                                        symbol(crate::assets::SORT_ASCENDING)
                                            .alt_text(crate::fl!("vault-sort-ascending"))
                                    } else {
                                        symbol(crate::assets::SORT_DESCENDING)
                                            .alt_text(crate::fl!("vault-sort-descending"))
                                    }
                                });
                                if ui
                                    .add(
                                        egui::Button::opt_image_and_text(
                                            image,
                                            Some(column.label().into()),
                                        )
                                        .image_tint_follows_text_color(true)
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    sort = Some(column);
                                }
                            });
                        }
                    })
                    .body(|body| {
                        body.rows(ROW_HEIGHT, items.len(), |mut row| {
                            let item = &items[row.index()];
                            let chosen = item.id == selected;
                            row.set_selected(chosen);
                            row.col(|ui| {
                                ui.horizontal(|ui| {
                                    if selectable && let Some(id) = item.id {
                                        let mut checked = merge_selection.contains(&id);
                                        if ui
                                            .checkbox(&mut checked, "")
                                            .on_hover_text("Select entry for bulk actions")
                                            .changed()
                                        {
                                            if checked {
                                                merge_selection.push(id);
                                            } else {
                                                merge_selection.retain(|v| *v != id);
                                            }
                                        }
                                    }
                                    let mut shown = false;
                                    if show_icons
                                        && let (Some(uid), CipherListViewType::Login(login)) =
                                            (uid, &item.r#type)
                                        && let Some(host) = login.uris.as_ref().and_then(|u| {
                                            u.iter().find_map(|u| {
                                                u.uri
                                                    .as_deref()
                                                    .and_then(services::favicon::hostname_for_fetch)
                                            })
                                        })
                                        && let services::favicon::IconState::Found(image) =
                                            favicon.get(&uid, &host)
                                    {
                                        let texture = textures.entry(host).or_insert_with(|| {
                                            ui.ctx().load_texture(
                                                "website-icon",
                                                (*image).clone(),
                                                egui::TextureOptions::LINEAR,
                                            )
                                        });
                                        ui.image((texture.id(), egui::vec2(22., 22.)));
                                        shown = true;
                                    }
                                    if !shown {
                                        item_icon(ui, kind(&item.r#type), chosen);
                                    }
                                    ui.add(egui::Label::new(&item.name).truncate());
                                });
                            });
                            row.col(|ui| {
                                if let CipherListViewType::Login(login) = &item.r#type
                                    && let Some(username) = &login.username
                                {
                                    ui.add(egui::Label::new(username).truncate());
                                }
                            });
                            row.col(|ui| {
                                ui.small(
                                    item.revision_date
                                        .with_timezone(&chrono::Local)
                                        .format("%Y-%m-%d %H:%M")
                                        .to_string(),
                                );
                            });
                            row.col(|ui| {
                                if let CipherListViewType::Login(_) = &item.r#type {
                                    let url = item
                                        .id
                                        .and_then(|id| {
                                            self.core
                                                .current_cache()?
                                                .sort_keys
                                                .get(&id)?
                                                .display_url()
                                        })
                                        .unwrap_or_default();
                                    ui.add(egui::Label::new(url).truncate());
                                }
                            });
                            if row.response().clicked() {
                                clicked = item.id;
                            }
                        })
                    });
                measured_offset = output.state.clamped_offset().y;
            });
        if list_ready {
            self.list_offset = measured_offset;
        }
        if let Some(column) = sort {
            self.core.sort_by(column);
        }
        self.core.duplicate_selection = merge_selection;
        if let Some(id) = clicked {
            self.core.request(Request::Read(id));
            focus.request_focus();
        }
        if self.core.detail_open
            && !self.any_modal()
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.core.close_details();
            self.list_focus = true;
        }
    }
}

fn navigation_row<T: PartialEq>(
    ui: &mut egui::Ui,
    current: &mut T,
    value: T,
    (uri, bytes): (&'static str, &'static [u8]),
    label: &str,
) {
    let icon = egui::Image::from_bytes(uri, bytes).fit_to_exact_size(egui::Vec2::splat(18.));
    let button = egui::Button::selectable(*current == value, (icon, super::labels::text(label)))
        .image_tint_follows_text_color(true);
    if ui.add(button).clicked() {
        *current = value;
    }
}

/// Rasterized from embedded SVG bytes, with color supplied by the button state.
fn symbol((uri, bytes): (&'static str, &'static [u8])) -> egui::Image<'static> {
    egui::Image::from_bytes(uri, bytes).fit_to_exact_size(egui::vec2(14., 14.))
}

/// Shared by the type filters, vault rows and quick launcher.
fn item_symbol(kind: CipherType) -> ((&'static str, &'static [u8]), &'static str) {
    match kind {
        CipherType::Login => (crate::assets::ITEM_LOGIN, "Login"),
        CipherType::Card => (crate::assets::ITEM_CARD, "Card"),
        CipherType::Identity => (crate::assets::ITEM_IDENTITY, "Identity"),
        CipherType::SshKey => (crate::assets::ITEM_SSH, "SSH key"),
        CipherType::BankAccount => (crate::assets::ITEM_BANK, "Bank account"),
        CipherType::DriversLicense => (crate::assets::ITEM_LICENSE, "Driver’s license"),
        CipherType::Passport => (crate::assets::ITEM_PASSPORT, "Passport"),
        _ => (crate::assets::ITEM_NOTE, "Secure note"),
    }
}

pub(super) fn item_icon(ui: &mut egui::Ui, kind: CipherType, selected: bool) {
    let (asset, label) = item_symbol(kind);
    let color = if selected {
        ui.visuals().selection.stroke.color
    } else {
        ui.visuals().text_color()
    };
    ui.add(
        egui::Image::from_bytes(asset.0, asset.1)
            .fit_to_exact_size(egui::vec2(22., 22.))
            .tint(color),
    )
    .on_hover_text(super::labels::text(label));
}
