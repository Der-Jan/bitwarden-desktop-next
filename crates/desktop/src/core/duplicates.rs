use super::*;
use services::vault_navigation::{VaultFilter, VaultSection};
impl Core {
    pub(super) fn cancel_duplicate_scan(&mut self) {
        if let Some((_, cancelled)) = self.duplicate_request.take() {
            cancelled.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }
    pub(super) fn ensure_duplicate_scan(&mut self) {
        if self.filter.section != VaultSection::Duplicates {
            self.cancel_duplicate_scan();
            return;
        }
        let Some(scope) = self.scope() else {
            return;
        };
        let filter = self.filter;
        let Some(cache) = self.current_cache() else {
            return;
        };
        if cache.duplicate_filter == Some(filter)
            && (cache.duplicate_report.is_some()
                || cache.duplicate_error.is_some()
                || self.duplicate_request.is_some())
        {
            return;
        }
        let candidates = super::vault::filter(
            cache,
            VaultFilter {
                section: VaultSection::Active,
                ..filter
            },
            "",
        );
        self.cancel_duplicate_scan();
        let id = uuid::Uuid::new_v4();
        let cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.duplicate_request = Some((id, cancelled.clone()));
        let default = self.effective_uri_default();
        let cache = self.caches.get_mut(&scope.uid).unwrap();
        cache.duplicate_filter = Some(filter);
        cache.duplicate_report = None;
        cache.duplicate_error = None;
        self.spawn_scoped(
            scope,
            async move {
                tokio::task::spawn_blocking(move || {
                    services::uri_matching::find(candidates, default, cancelled)
                })
                .await
                .map_err(|_| "Website comparison failed".to_owned())?
            },
            move |core, result| {
                if core
                    .duplicate_request
                    .as_ref()
                    .is_none_or(|(request, _)| *request != id)
                {
                    return;
                }
                core.duplicate_request = None;
                let Some(cache) = core
                    .active
                    .and_then(|uid| core.caches.get_mut(&uid))
                    .filter(|c| c.duplicate_filter == Some(filter))
                else {
                    return;
                };
                match result {
                    Ok(report) => cache.duplicate_report = Some(report),
                    Err(error) => cache.duplicate_error = Some(error),
                }
                core.refilter();
            },
        );
    }
}

impl Core {
    pub fn begin_bulk_action(&mut self, kind: model::BulkActionKind) {
        if !matches!(
            self.filter.section,
            VaultSection::Duplicates | VaultSection::Active
        ) || self.duplicate_selection.is_empty()
            || self.merge.is_some()
            || self.bulk_action.is_some()
            || self.prompt.is_some()
            || self.editor.is_some()
            || self.detail_save.is_some()
            || self.sync.values().any(|s| s.busy)
        {
            return;
        }
        if matches!(kind, model::BulkActionKind::Archive) && !self.remote() {
            self.notify("Archiving requires a server account", true);
            return;
        }
        let Some(uid) = self.active else {
            return;
        };
        let Some(cache) = self.current_cache() else {
            return;
        };
        let mut targets = Vec::new();
        for id in &self.duplicate_selection {
            let Some(item) = cache.all.iter().find(|v| v.id == Some(*id)) else {
                return;
            };
            if !cache.visible.iter().any(|v| v.id == Some(*id))
                || item.deleted_date.is_some()
                || !item.edit
                || !item.view_password
                || (matches!(kind, model::BulkActionKind::Trash)
                    && item.permissions.as_ref().is_some_and(|p| !p.delete))
                || self.manager.has_local_edit(&uid, *id)
            {
                self.notify(
                    "Selected entries must be editable and synchronized before a bulk change",
                    true,
                );
                return;
            }
            if !targets.iter().any(|(target, _)| target == id) {
                targets.push((*id, item.revision_date));
            }
        }
        self.close_details();
        self.bulk_action = Some(model::BulkActionState {
            kind,
            uploading: false,
            prepared: Vec::new(),
            request: uuid::Uuid::new_v4(),
            targets,
            completed: 0,
            confirmed: false,
            waiting: false,
            refreshing: false,
            error: None,
        });
    }
    pub fn confirm_bulk_action(&mut self) {
        let Some(batch) = self.bulk_action.as_ref() else {
            return;
        };
        if let model::BulkActionKind::Matching(options) = &batch.kind {
            if let Err(error) = options.validate() {
                self.notify(error, true);
                return;
            }
            let default = self.effective_uri_default();
            let targets = batch
                .targets
                .iter()
                .copied()
                .filter(|(id, _)| {
                    self.current_cache().is_some_and(|cache| {
                        cache.all.iter().any(|item| {
                            item.id == Some(*id)
                                && match &item.r#type {
                                    bitwarden_vault::CipherListViewType::Login(login) => login
                                        .uris
                                        .iter()
                                        .flatten()
                                        .any(|uri| options.applies(uri, default)),
                                    _ => false,
                                }
                        })
                    })
                })
                .collect::<Vec<_>>();
            if targets.is_empty() {
                self.notify("No selected URL rules match these options", false);
                return;
            }
            self.bulk_action.as_mut().unwrap().targets = targets;
        }
        self.bulk_action.as_mut().unwrap().confirmed = true;
        self.advance_bulk_action();
    }
    pub fn cancel_bulk_action(&mut self) {
        if self.bulk_action.as_ref().is_some_and(|b| b.uploading)
            && let Some(uid) = self.active
            && !self.sync.get(&uid).is_some_and(|s| s.busy)
        {
            self.saved_uploads.remove(&uid);
        }
        self.bulk_action = None;
        self.cancel_prompt();
    }
    pub(super) fn stop_bulk_action(&mut self, error: impl Into<String>) {
        if let Some(batch) = self.bulk_action.as_mut() {
            batch.error = Some(error.into());
            batch.waiting = false;
            batch.uploading = false;
            batch.refreshing = false;
        }
    }
    pub(super) fn advance_bulk_action(&mut self) {
        let Some(batch) = self
            .bulk_action
            .as_ref()
            .filter(|b| b.confirmed && !b.waiting && !b.uploading && b.error.is_none())
        else {
            return;
        };
        let Some(&(id, revision)) = batch.targets.get(batch.completed) else {
            if !batch.prepared.is_empty() {
                let Some(uid) = self.active else {
                    return;
                };
                let batch = self.bulk_action.as_mut().unwrap();
                batch.uploading = true;
                batch.refreshing = true;
                self.saved_uploads.insert(uid);
            } else {
                self.bulk_action.as_mut().unwrap().refreshing = false;
            }
            return;
        };
        let Some(cache) = self.current_cache() else {
            return;
        };
        if !cache
            .all
            .iter()
            .any(|v| v.id == Some(id) && v.revision_date == revision && v.deleted_date.is_none())
        {
            self.stop_bulk_action(
                "A selected entry changed or is unavailable. Remaining entries were kept.",
            );
            return;
        }
        let batch = self.bulk_action.as_mut().unwrap();
        batch.refreshing = false;
        batch.waiting = true;
        let request = match &batch.kind {
            model::BulkActionKind::Trash => Request::Delete(id),
            model::BulkActionKind::Archive => Request::Archive {
                cipher: id,
                archived: true,
            },
            model::BulkActionKind::Matching(_) => Request::BulkMatching(id),
        };
        self.request(request);
    }
    pub(super) fn bulk_action_done(
        &mut self,
        request: Option<uuid::Uuid>,
        id: bitwarden_vault::CipherId,
        success: bool,
    ) {
        let Some(batch) = self.bulk_action.as_mut().filter(|b| {
            Some(b.request) == request
                && b.waiting
                && b.targets
                    .get(b.completed)
                    .is_some_and(|(target, _)| *target == id)
        }) else {
            return;
        };
        batch.waiting = false;
        if success {
            batch.completed += 1;
            batch.refreshing = true;
        } else {
            batch.error = Some("The change was not confirmed. Check the server before retrying; remaining entries were kept.".into());
        }
    }
}

impl Core {
    pub fn effective_uri_default(&self) -> Option<bitwarden_vault::UriMatchType> {
        self.active
            .and_then(|uid| self.manager.policy_rules_for(&uid).uri_default)
            .or(self.settings.uri_match_default)
    }
    pub fn select_all_visible(&mut self) {
        if self.bulk_action.is_some() || self.merge.is_some() {
            return;
        }
        self.duplicate_selection = self
            .current_cache()
            .map(|c| c.visible.iter().filter_map(|v| v.id).collect())
            .unwrap_or_default();
    }
    pub fn refresh_uri_default(&mut self) {
        let default = self.effective_uri_default();
        self.cancel_duplicate_scan();
        if let Some(uid) = self.active
            && let Some(cache) = self.caches.get_mut(&uid)
        {
            cache.sort_keys = services::vault_sort::prepare_keys_with_default(&cache.all, default);
            cache.duplicate_filter = None;
            cache.duplicate_report = None;
        }
        self.refilter();
    }
    pub(super) fn execute_bulk_matching(
        &mut self,
        scope: Scope,
        client: services::sdk::SessionClient,
        id: bitwarden_vault::CipherId,
    ) {
        let Some(batch) = self.bulk_action.as_ref().filter(|b| {
            b.waiting
                && b.targets
                    .get(b.completed)
                    .is_some_and(|(target, _)| *target == id)
        }) else {
            return;
        };
        let model::BulkActionKind::Matching(options) = &batch.kind else {
            return;
        };
        let options = options.clone();
        let request = batch.request;
        let revision = batch.targets[batch.completed].1;
        let default = self.effective_uri_default();
        self.detail_save = Some(request);
        self.events.spawn(
            client.change_uri_matching(id, revision, options, default),
            move |core, result| {
                if !scope.current(core)
                    || core
                        .bulk_action
                        .as_ref()
                        .is_none_or(|b| b.request != request)
                {
                    if core.detail_save == Some(request) {
                        core.detail_save = None;
                    }
                    return;
                }
                core.detail_save = None;
                match result {
                    Err(error) => core.stop_bulk_action(error),
                    Ok(changed) if changed && core.manager.is_remote(&scope.uid) => {
                        let batch = core.bulk_action.as_mut().unwrap();
                        batch.prepared.push(id);
                        core.bulk_action_done(Some(request), id, true);
                        core.load_vault();
                    }
                    Ok(_) => {
                        core.bulk_action_done(Some(request), id, true);
                        core.load_vault();
                    }
                }
            },
        );
    }
    pub(super) fn poll_bulk_action(&mut self) {
        let Some(uid) = self.active else {
            return;
        };
        let Some(batch) = self
            .bulk_action
            .as_ref()
            .filter(|b| b.uploading && b.error.is_none())
        else {
            return;
        };
        if self.saved_uploads.contains(&uid) || self.sync.get(&uid).is_some_and(|s| s.busy) {
            return;
        }
        if batch
            .prepared
            .iter()
            .any(|id| self.manager.has_local_edit(&uid, *id))
            || self.sync.get(&uid).is_some_and(|s| s.error.is_some())
        {
            let detail = self
                .sync
                .get(&uid)
                .and_then(|s| s.error.clone())
                .unwrap_or_else(|| "The server has not confirmed the matching change".into());
            self.stop_bulk_action(format!("Bulk update paused: {detail}. Pending local edits are retained. Close this dialog and synchronize before continuing."));
            return;
        }
        let batch = self.bulk_action.as_mut().unwrap();
        batch.uploading = false;
        batch.prepared.clear();
        batch.refreshing = false;
    }
}
