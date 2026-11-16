use super::*;
use bitwarden_vault::CipherId;
use services::sdk::{SessionClient, archive};
impl Core {
    pub(super) fn execute_archive(
        &mut self,
        scope: Scope,
        client: SessionClient,
        cipher: CipherId,
        archived: bool,
    ) {
        self.execute_item_change(
            scope,
            client,
            cipher,
            archive::Change::Archive(archived),
            None,
        );
    }
    pub(super) fn execute_trash(
        &mut self,
        scope: Scope,
        client: SessionClient,
        cipher: CipherId,
        trashed: bool,
    ) {
        self.execute_item_change(scope, client, cipher, archive::Change::Trash(trashed), None);
    }
    pub(super) fn execute_merge_trash(
        &mut self,
        scope: Scope,
        client: SessionClient,
        cipher: CipherId,
        revision: chrono::DateTime<chrono::Utc>,
    ) {
        self.execute_item_change(
            scope,
            client,
            cipher,
            archive::Change::Trash(true),
            Some(revision),
        );
    }
    fn execute_item_change(
        &mut self,
        scope: Scope,
        client: SessionClient,
        cipher: CipherId,
        change: archive::Change,
        expected: Option<chrono::DateTime<chrono::Utc>>,
    ) {
        let Some(store) = self.manager.profiles() else {
            self.notify("This action requires a server account", true);
            return;
        };
        let uid = scope.uid;
        let id = uuid::Uuid::new_v4();
        let root = store.root().to_path_buf();
        self.sync.insert(
            uid,
            SyncState {
                request: id,
                error: None,
                busy: true,
            },
        );
        let delete_request = self.bulk_action.as_ref().map(|b| b.request);
        let delete_revision = self
            .bulk_action
            .as_ref()
            .and_then(|b| b.targets.get(b.completed))
            .filter(|(id, _)| *id == cipher)
            .map(|(_, revision)| *revision);
        let merge_request = expected.and_then(|_| self.merge.as_ref().map(|m| m.request));
        let primary = expected.and_then(|_| {
            self.merge
                .as_ref()
                .and_then(|m| m.primary_revision.map(|r| (m.ids[0], r)))
        });
        self.events.spawn(async move { if let Some(expected)=expected { archive::change_state_expected(client,cipher,change,root,store,expected,primary.ok_or("Merge primary is not confirmed")?).await } else if let Some(revision)=delete_revision {archive::change_at_revision(client,cipher,root,store,revision,change).await} else {archive::change_state(client,cipher,change,root,store).await} },move |core,result| {
            let Some(state)=core.sync.get_mut(&uid) else {return;};
            if state.request!=id {return;}
            state.busy=false;
            match result {
                Ok(outcome) if core.manager.accepts_session(&outcome.report.session)=> {
                    if merge_request.is_some() && core.merge.as_ref().map(|m|m.request)==merge_request {core.merge_trash_done(cipher,outcome.applied && outcome.report.problems.is_empty());}
                    core.bulk_action_done(delete_request, cipher, outcome.applied && outcome.report.problems.is_empty());
                    core.caches.remove(&uid);
                    let error=outcome.report.problems.first().cloned();
                    core.sync.get_mut(&uid).unwrap().error=error.clone();
                    if core.active==Some(uid) {
                        core.reload_after_sync();
                        if let Some(error)=error {core.notify(error,true);}
                        else if outcome.applied {core.notify(change.success(),false);}
                        else {core.notify("Item change is awaiting confirmation. Check the server before retrying.",true);}
                    }
                }
                Ok(_)=>{},
                Err(error)=> {
                    core.bulk_action_done(delete_request, cipher, false);
                    if merge_request.is_some() && core.merge.as_ref().map(|m|m.request)==merge_request {core.merge_trash_done(cipher,false);}
                    core.sync.get_mut(&uid).unwrap().error=Some(error.clone());
                    if core.active==Some(uid) {core.notify(error,true);}
                }
            }
            core.refresh_agent();
        });
    }
    pub fn dismiss_archive_intent(&mut self) {
        let Some(scope) = self.scope() else {
            return;
        };
        if self.sync.get(&scope.uid).is_some_and(|s| s.busy) {
            return;
        }
        let Some(client) = self.manager.client_for(&scope.uid) else {
            return;
        };
        self.spawn_scoped(
            scope,
            client.dismiss_archive_intent(),
            |core, result| match result {
                Ok(()) => core.notify(
                    "Local request record dismissed. Check the server before another change.",
                    false,
                ),
                Err(error) => core.notify(error, true),
            },
        );
    }
}
