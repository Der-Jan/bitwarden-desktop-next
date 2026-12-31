//! Single-threaded application model. Workers return bounded, scoped completions.
//! No renderer or window toolkit participates in account authority decisions.
mod account;
mod archive;
mod attachments;
mod desktop;
mod duplicates;
mod folders;
pub mod generator;
mod incoming;
pub mod merge;
pub mod model;
pub(crate) mod os_unlock;
mod placement;
mod profile;
pub use profile::ProfileFiles;
mod proxy;
#[cfg(test)]
mod tests;
mod transfer;
#[cfg(windows)]
pub(crate) mod update;
pub mod vault;

use crate::{
    domain::{Screen, UserId},
    services::{
        self,
        accounts::{
            login::{Attempt, Factor, PendingLogin},
            profile::ProfileStore,
        },
        sdk::{ClientManager, SessionToken},
        settings::Settings,
    },
};
use model::{Editor, Generator, Prompt, Request, VaultCache};
use std::{
    collections::{HashMap, HashSet},
    future::Future,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
use zeroize::{Zeroize, Zeroizing};

pub type Completion = Box<dyn FnOnce(&mut Core) + Send>;
#[derive(Clone)]
pub struct Dispatcher {
    sender: mpsc::SyncSender<Completion>,
    wake: Arc<dyn Fn() + Send + Sync>,
    runtime: tokio::runtime::Handle,
}
impl Dispatcher {
    pub fn post(&self, callback: impl FnOnce(&mut Core) + Send + 'static) {
        // All callbacks are bounded. An event-loop wake precedes backpressure,
        // including while the main native surface is hidden in the tray.
        (self.wake)();
        if self.sender.send(Box::new(callback)).is_ok() {
            (self.wake)();
        }
    }
    pub fn spawn<T: Send + 'static>(
        &self,
        future: impl Future<Output = T> + Send + 'static,
        apply: impl FnOnce(&mut Core, T) + Send + 'static,
    ) {
        let events = self.clone();
        self.runtime.spawn(async move {
            let result = future.await;
            events.post(move |core| apply(core, result));
        });
    }
}
#[derive(Clone)]
pub struct Scope {
    pub uid: UserId,
    pub generation: u64,
    pub session: SessionToken,
}
impl Scope {
    pub fn current(&self, core: &Core) -> bool {
        core.active == Some(self.uid)
            && core.generation == self.generation
            && core.manager.accepts_session(&self.session)
            && core.manager.is_unlocked(&self.uid)
    }
}
pub struct Notice {
    pub text: String,
    pub error: bool,
    pub expires: Instant,
}
pub struct SyncState {
    pub request: uuid::Uuid,
    pub error: Option<String>,
    pub busy: bool,
}
pub struct Login {
    pub email: String,
    pub busy: bool,
    pub attempt: Option<Attempt>,
    pub pending: Option<Box<PendingLogin>>,
    pub factors: Vec<Factor>,
    pub factor: Factor,
    pub error: Option<String>,
}
impl Default for Login {
    fn default() -> Self {
        Self {
            email: String::new(),
            busy: false,
            attempt: None,
            pending: None,
            factors: Vec::new(),
            factor: Factor::Authenticator,
            error: None,
        }
    }
}
impl Login {
    pub fn cancel(&mut self) {
        if let Some(a) = self.attempt.take() {
            a.cancel();
        }
        self.pending = None;
        self.busy = false;
        self.factors.clear();
        self.error = None;
    }
}
pub struct Core {
    pub manager: ClientManager,
    pub active: Option<UserId>,
    pub settings: Settings,
    pub appearance: services::desktop_appearance::Appearance,
    pub screen: Screen,
    pub generation: u64,
    /// UI must discard input/undo/layout state whenever this epoch changes.
    pub clear_epoch: u64,
    pub list_epoch: u64,
    pub caches: HashMap<UserId, VaultCache>,
    pub selected: Option<bitwarden_vault::CipherId>,
    pub detail: Option<bitwarden_vault::CipherView>,
    pub detail_open: bool,
    pub detail_request: Option<uuid::Uuid>,
    pub merge: Option<merge::Merge>,
    pub bulk_action: Option<model::BulkActionState>,
    pub duplicate_selection: Vec<bitwarden_vault::CipherId>,
    pub detail_save: Option<uuid::Uuid>,
    pub placement_editor: Option<model::PlacementEditor>,
    pub proxy_auth: Option<model::ProxyAuth>,
    pub(super) duplicate_request: Option<(uuid::Uuid, Arc<std::sync::atomic::AtomicBool>)>,
    pub editor: Option<Editor>,
    pub query: String,
    pub filter: services::vault_navigation::VaultFilter,
    pub scroll_to: Option<usize>,
    pub login: Login,
    pub profiles: Option<ProfileStore>,
    pub profile: Option<services::accounts::profile::ServerProfile>,
    pub profile_request: Option<uuid::Uuid>,
    pub profile_files: ProfileFiles,
    pub certificate_pick: Option<uuid::Uuid>,
    pub server_saved: Option<uuid::Uuid>,
    pub profile_busy: bool,
    pub profile_error: Option<String>,
    server_feedback: Option<((uuid::Uuid, u64), &'static str)>,
    pub prompt: Option<Prompt>,
    pub generator: Generator,
    pub sync: HashMap<UserId, SyncState>,
    saved_uploads: HashSet<UserId>,
    incoming: HashMap<UserId, incoming::PollState>,
    incoming_enabled: bool,
    notifications_enabled: bool,
    pub notice: Option<Notice>,
    pub loading: bool,
    pub os_unlock_busy: bool,
    #[cfg(windows)]
    pub(crate) hello_window: Option<isize>,
    #[cfg(windows)]
    // Only the completion callback may release the native dialog slot.
    pub(crate) hello_verifying: bool,
    #[cfg(any(windows, target_os = "linux"))]
    pub(crate) startup_unlock: Option<os_unlock::StartupUnlock>,
    startup_account_restored: bool,
    pub locking: HashSet<UserId>,
    pub removing: HashSet<UserId>,
    pub quit_requested: bool,
    pub focused: bool,
    pub hidden: bool,
    pub restore_requested: bool,
    pub magnify_requested: bool,
    pub settings_open: bool,
    pub autostart_busy: bool,
    pub autostart_error: Option<String>,
    pub generator_open: bool,
    pub export_open: bool,
    pub export_request: Option<uuid::Uuid>,
    pub import_open: bool,
    pub about_open: bool,
    #[cfg(windows)]
    pub(crate) update: update::Update,
    #[cfg(windows)]
    pub(crate) hide_update: bool,
    pub fingerprint_open: bool,
    pub folder_editor: Option<model::FolderEditor>,
    pub attachment_busy: Option<uuid::Uuid>,
    pub browser: services::browser_integration::BrowserRuntime,
    pub browser_approval: Option<Arc<services::browser_integration::Approval>>,
    pub browser_registration_busy: bool,
    pub ssh_agent: services::ssh_agent::AgentRuntime,
    pub ssh_approval: Option<Arc<services::ssh_agent::Approval>>,
    pub ssh_imports: Vec<Arc<services::ssh_agent::ImportNotice>>,
    pub ssh_import_save: Option<(Arc<services::ssh_agent::ImportNotice>, uuid::Uuid)>,
    pub clipboard: services::clipboard::ClipboardManager,
    pub favicon: services::favicon::FaviconService,
    pub timeout: services::session_timeout::SessionTimeout,
    events: Dispatcher,
    receiver: mpsc::Receiver<Completion>,
    pub window_action: Option<services::menu::MenuAction>,
    pub native_menu: Option<services::menu::NativeMenuHandle>,
    pub tray: Option<services::tray::TrayHandle>,
    pub tray_starting: bool,
}
impl Core {
    pub fn new(wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        Self::build(wake, Settings::load(), true)
    }
    #[cfg(test)]
    pub(crate) fn test(manager: ClientManager) -> Self {
        let mut core = Self::build(Arc::new(|| {}), Settings::default(), false);
        core.manager = manager;
        core.loading = false;
        core.screen = Screen::Vault;
        core.active = core.manager.user_ids().first().copied();
        core
    }
    fn build(wake: Arc<dyn Fn() + Send + Sync>, mut settings: Settings, boot: bool) -> Self {
        let (sender, receiver) = mpsc::sync_channel(128);
        let events = Dispatcher {
            sender,
            wake,
            runtime: tokio::runtime::Handle::current(),
        };
        if !settings.language.is_empty()
            && let Ok(tag) = settings.language.parse()
        {
            services::i18n::set_language(tag);
        }
        let mut autostart_error = None;
        if boot && services::autostart::SUPPORTED && !crate::paths::is_demo() {
            match services::autostart::enabled() {
                Ok(enabled) => settings.open_at_login = enabled,
                Err(error) => autostart_error = Some(error),
            }
        }
        let mut core = Self {
            manager: ClientManager::empty(),
            active: None,
            settings,
            appearance: services::desktop_appearance::Appearance::default(),
            screen: Screen::Loading,
            generation: 0,
            clear_epoch: 0,
            list_epoch: 0,
            caches: HashMap::new(),
            selected: None,
            detail: None,
            detail_open: false,
            detail_request: None,
            merge: None,
            bulk_action: None,
            duplicate_selection: Vec::new(),
            detail_save: None,
            placement_editor: None,
            proxy_auth: None,
            duplicate_request: None,
            editor: None,
            query: String::new(),
            filter: Default::default(),
            scroll_to: None,
            login: Login::default(),
            profiles: None,
            profile: None,
            profile_request: None,
            profile_files: ProfileFiles::default(),
            certificate_pick: None,
            server_saved: None,
            profile_busy: false,
            profile_error: None,
            server_feedback: None,
            prompt: None,
            generator: Generator::default(),
            sync: HashMap::new(),
            saved_uploads: HashSet::new(),
            incoming: HashMap::new(),
            incoming_enabled: boot,
            notifications_enabled: boot,
            notice: None,
            loading: true,
            os_unlock_busy: false,
            #[cfg(windows)]
            hello_window: None,
            #[cfg(windows)]
            hello_verifying: false,
            #[cfg(any(windows, target_os = "linux"))]
            startup_unlock: None,
            startup_account_restored: false,
            locking: HashSet::new(),
            removing: HashSet::new(),
            quit_requested: false,
            focused: true,
            hidden: false,
            restore_requested: false,
            magnify_requested: false,
            settings_open: false,
            autostart_busy: false,
            autostart_error,
            generator_open: false,
            export_open: false,
            export_request: None,
            import_open: false,
            about_open: false,
            #[cfg(windows)]
            update: update::Update::Idle,
            #[cfg(windows)]
            hide_update: false,
            fingerprint_open: false,
            folder_editor: None,
            attachment_busy: None,
            browser: services::browser_integration::BrowserRuntime::new(),
            browser_approval: None,
            browser_registration_busy: false,
            ssh_agent: services::ssh_agent::AgentRuntime::new(),
            ssh_approval: None,
            ssh_imports: Vec::new(),
            ssh_import_save: None,
            clipboard: services::clipboard::ClipboardManager::new(),
            favicon: services::favicon::FaviconService::new(),
            timeout: services::session_timeout::SessionTimeout::new(),
            events,
            receiver,
            window_action: None,
            native_menu: None,
            tray: None,
            tray_starting: false,
        };
        if boot {
            core.start_incoming_timer();
            core.install_desktop_events();
            core.events
                .spawn(ClientManager::load(), |core, mut manager| {
                    if let Some(warning) = manager.take_startup_warning() {
                        core.notify(format!("{warning:?}"), true);
                    }
                    core.profiles = manager.profiles();
                    if let Some(store) = core.profiles.clone() {
                        core.restore_profile(&store);
                    }
                    core.manager = manager;
                    #[cfg(windows)]
                    core.check_update(true);
                    core.loading = false;
                    core.screen = Screen::Login;
                    if let Some(uid) = core.manager.user_ids().first().copied() {
                        core.restore_startup_account(uid);
                    }
                    core.refresh_agent();
                });
        }
        core
    }
    pub fn poll(&mut self) {
        // Bounded per-pass work prevents a burst of results from starving input.
        for _ in 0..128 {
            match self.receiver.try_recv() {
                Ok(apply) => apply(self),
                Err(_) => break,
            }
        }
        if self
            .notice
            .as_ref()
            .is_some_and(|n| n.expires <= Instant::now())
        {
            self.notice = None;
        }
        self.poll_proxy();
        self.flush_saved_uploads();
        self.poll_merge();
        self.poll_bulk_action();
        self.poll_incoming();
        self.refresh_agent();
    }
    pub fn scope(&self) -> Option<Scope> {
        let uid = self.active?;
        if !self.manager.is_unlocked(&uid) {
            return None;
        }
        Some(Scope {
            uid,
            generation: self.generation,
            session: self.manager.session_for(&uid)?,
        })
    }
    pub fn spawn_scoped<T: Send + 'static>(
        &self,
        scope: Scope,
        future: impl Future<Output = T> + Send + 'static,
        apply: impl FnOnce(&mut Core, T) + Send + 'static,
    ) {
        self.events.spawn(future, move |core, result| {
            if scope.current(core) {
                apply(core, result);
            }
        });
    }
    pub fn notify(&mut self, text: impl Into<String>, error: bool) {
        self.notice = Some(Notice {
            text: text.into(),
            error,
            expires: Instant::now() + Duration::from_secs(6),
        });
    }
    pub fn remote(&self) -> bool {
        self.active.is_some_and(|uid| self.manager.is_remote(&uid))
    }
    pub fn unlocked(&self) -> bool {
        self.active
            .is_some_and(|uid| self.manager.is_unlocked(&uid))
    }
    pub fn current_cache(&self) -> Option<&VaultCache> {
        self.active.and_then(|uid| self.caches.get(&uid))
    }
    pub fn clear_presentation(&mut self) {
        self.clear_presentation_inner(false);
    }
    pub(crate) fn clear_presentation_for_refresh(&mut self) {
        self.clear_presentation_inner(true);
    }
    fn clear_presentation_inner(&mut self, preserve_list: bool) {
        if !preserve_list {
            if let Some(broker) = self.proxy_broker() {
                broker.cancel_pending();
            }
            self.proxy_auth = None;
        }
        if preserve_list {
            self.scroll_to = None;
        } else {
            self.reset_list_scroll();
        }
        if !preserve_list
            || self.merge.as_ref().is_some_and(|m| {
                !matches!(
                    m.phase,
                    merge::Phase::Uploading
                        | merge::Phase::Trash
                        | merge::Phase::Trashing
                        | merge::Phase::Stopped
                )
            })
        {
            self.merge = None;
        }
        if !preserve_list
            || self
                .bulk_action
                .as_ref()
                .is_some_and(|b| !b.refreshing && b.error.is_none())
        {
            self.bulk_action = None;
        }
        self.duplicate_selection.clear();
        self.cancel_duplicate_scan();
        if let Some(approval) = self.browser_approval.take() {
            approval.respond(services::browser_integration::Decision::Deny);
        }
        self.browser.set_session(None);
        self.generation = self
            .generation
            .checked_add(1)
            .expect("presentation generation");
        self.clear_epoch = self.clear_epoch.checked_add(1).expect("UI cleanup epoch");
        self.cancel_prompt();
        self.query.zeroize();
        self.notice = None;
        self.selected = None;
        self.detail = None;
        self.detail_open = false;
        self.detail_request = None;
        self.detail_save = None;
        #[cfg(any(windows, target_os = "linux"))]
        {
            self.startup_unlock = None;
        }
        self.os_unlock_busy = false;
        self.placement_editor = None;
        self.editor = None;
        self.generator.clear();
        if let Some(uid) = self.active {
            self.favicon.evict_user(&uid);
        }
        self.generator_open = false;
        self.export_open = false;
        self.export_request = None;
        self.import_open = false;
        self.folder_editor = None;
        self.attachment_busy = None;
        self.fingerprint_open = false;
        self.clipboard.clear_owned();
        self.magnify_requested = false;
    }
    pub fn cancel_prompt(&mut self) {
        if self
            .prompt
            .as_ref()
            .and_then(|p| p.request.as_ref())
            .is_some_and(|r| {
                matches!(
                    r,
                    Request::Delete(_) | Request::Archive { .. } | Request::BulkMatching(_)
                )
            })
        {
            self.bulk_action = None;
        }
        if self
            .prompt
            .as_ref()
            .and_then(|p| p.request.as_ref())
            .is_some_and(|r| {
                matches!(
                    r,
                    Request::MergeRead(_) | Request::MergeSave(_) | Request::MergeTrash(..)
                )
            })
        {
            self.merge = None;
        }
        self.prompt = None;
        self.manager.clear_grants();
    }
    pub fn request(&mut self, request: Request) {
        self.request_action(request);
    }
}
