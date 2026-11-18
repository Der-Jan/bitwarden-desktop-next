//! Imported identities are memory-only unless the user explicitly saves them.
use super::*;
use crate::services::sdk::{ssh_agent::sign_imported, ssh_import::ImportedKey};
use std::time::Instant;
use zeroize::Zeroizing;

pub(super) enum Source {
    Memory(Zeroizing<String>),
    Vault(bitwarden_vault::CipherId),
}
pub(super) struct LoadedKey {
    pub identity: AgentIdentity,
    pub source: Source,
    pub expires: Option<Instant>,
    pub confirm: bool,
    pub pending: bool,
}
impl LoadedKey {
    fn alive(&self) -> bool {
        self.expires.is_none_or(|time| time > Instant::now())
    }
}
pub struct ImportNotice {
    pub id: Uuid,
    pub key_name: String,
    pub fingerprint: String,
    pub process: String,
    epoch: u64,
    shared: Weak<Shared>,
}
impl std::fmt::Debug for ImportNotice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SSHImportNotice")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}
impl ImportNotice {
    pub fn current(&self) -> bool {
        self.shared.upgrade().is_some_and(|shared| {
            shared.current(self.epoch)
                && shared.state.lock().unwrap().loaded.iter().any(|k| {
                    k.identity.id.to_string() == self.id.to_string() && k.pending && k.alive()
                })
        })
    }
    pub fn use_until_lock(&self) {
        if let Some(shared) = self.shared.upgrade() {
            if let Some(key) = shared
                .state
                .lock()
                .unwrap()
                .loaded
                .iter_mut()
                .find(|k| k.identity.id.to_string() == self.id.to_string())
            {
                key.pending = false;
            }
        }
    }
    pub(crate) fn draft(&self) -> Option<ImportedKey> {
        if !self.current() {
            return None;
        }
        let shared = self.shared.upgrade()?;
        let state = shared.state.lock().unwrap();
        let key = state
            .loaded
            .iter()
            .find(|k| k.identity.id.to_string() == self.id.to_string() && k.alive())?;
        let Source::Memory(private) = &key.source else {
            return None;
        };
        Some(ImportedKey {
            private: private.clone(),
            public: ssh_key::PublicKey::from_bytes(&key.identity.public_key)
                .ok()?
                .to_openssh()
                .ok()?,
            fingerprint: key.identity.fingerprint.clone(),
        })
    }
    pub(crate) fn saved(&self, cipher: bitwarden_vault::CipherId) {
        if let Some(shared) = self.shared.upgrade() {
            let mut state = shared.state.lock().unwrap();
            if state.epoch != self.epoch {
                return;
            }
            if let Some(key) = state
                .loaded
                .iter_mut()
                .find(|k| k.identity.id.to_string() == self.id.to_string())
            {
                key.source = Source::Vault(cipher); // zeroize the in-memory private key
                key.pending = false;
            }
        }
    }
}
impl Shared {
    pub(super) async fn identities(
        &self,
        session: &AgentSession,
        epoch: u64,
    ) -> Result<Vec<AgentIdentity>, ()> {
        let vault = session.identities().await.map_err(|_| ())?;
        let mut state = self.state.lock().unwrap();
        if state.epoch != epoch || !session.valid() {
            return Err(());
        }
        state.loaded.retain(LoadedKey::alive);
        let mut keys: Vec<_> = vault
            .iter()
            .filter(|key| !state.hide_vault && !state.managed.contains(&key.public_key))
            .cloned()
            .collect();
        for key in &state.loaded {
            let mut identity = key.identity.clone();
            if let Source::Vault(id) = &key.source {
                let Some(actual) = vault
                    .iter()
                    .find(|v| v.id == *id && v.public_key == identity.public_key)
                else {
                    continue;
                };
                identity.revision = actual.revision;
                identity.name = actual.name.clone();
            }
            keys.push(identity);
        }
        Ok(keys)
    }
    pub(super) async fn add_identity(
        self: &Arc<Self>,
        packet: Zeroizing<Vec<u8>>,
        session: AgentSession,
        epoch: u64,
        process: &str,
    ) -> Vec<u8> {
        let Ok(Ok(added)) =
            tokio::task::spawn_blocking(move || super::import::parse(&packet)).await
        else {
            return vec![5];
        };
        let Ok(vault) = session.identities().await else {
            return vec![5];
        };
        if !self.current(epoch) {
            return vec![5];
        }
        let id = bitwarden_vault::CipherId::new_v4();
        let known = vault.iter().find(|k| k.public_key == added.public_blob);
        let pending = known.is_none();
        let identity = AgentIdentity {
            id,
            revision: chrono::Utc::now(),
            name: added.name,
            public_key: added.public_blob,
            fingerprint: added.key.fingerprint,
        };
        let expires = added.expires;
        let notice = Arc::new(ImportNotice {
            id: Uuid::parse_str(&id.to_string()).unwrap(),
            key_name: identity.name.clone(),
            fingerprint: identity.fingerprint.clone(),
            process: process.to_owned(),
            epoch,
            shared: Arc::downgrade(self),
        });
        {
            let mut state = self.state.lock().unwrap();
            if state.epoch != epoch
                || !session.valid()
                || state.loaded.len() >= 64
                || (state.managed.len() >= 256 && !state.managed.contains(&identity.public_key))
            {
                return vec![5];
            }
            let replaced = state
                .loaded
                .iter()
                .find(|k| k.identity.public_key == identity.public_key)
                .map(|k| k.identity.id);
            state.grants.retain(|grant| Some(grant.id) != replaced);
            state
                .loaded
                .retain(|key| key.identity.public_key != identity.public_key);
            state.managed.insert(identity.public_key.clone());
            let source = if let Some(known) = known {
                Source::Vault(known.id)
            } else {
                Source::Memory(added.key.private)
            };
            state.loaded.push(LoadedKey {
                identity,
                source,
                expires,
                confirm: added.confirm,
                pending,
            });
        }
        if pending {
            let _ = self.events.send(UiEvent::Imported(notice));
        }
        if let Some(expires) = expires {
            let weak = Arc::downgrade(self);
            tokio::spawn(async move {
                tokio::time::sleep_until(tokio::time::Instant::from_std(expires)).await;
                if let Some(shared) = weak.upgrade() {
                    let mut state = shared.state.lock().unwrap();
                    state.loaded.retain(|key| key.identity.id != id);
                    state.grants.retain(|grant| grant.id != id);
                }
            });
        }
        vec![6]
    }
    pub(super) async fn remove_identity(
        &self,
        packet: &[u8],
        session: &AgentSession,
        epoch: u64,
    ) -> Vec<u8> {
        let mut reader = protocol::Reader::new(packet);
        let Ok(kind) = reader.byte() else {
            return vec![5];
        };
        let public = if kind == 18 {
            let Ok(public) = reader.string() else {
                return vec![5];
            };
            Some(public)
        } else {
            None
        };
        if reader.end().is_err() {
            return vec![5];
        }
        let Ok(keys) = self.identities(session, epoch).await else {
            return vec![5];
        };
        let mut state = self.state.lock().unwrap();
        if state.epoch != epoch {
            return vec![5];
        }
        if let Some(public) = public {
            let Some(key) = keys.iter().find(|key| key.public_key == public) else {
                return vec![5];
            };
            if state.managed.len() >= 256 && !state.managed.contains(public) {
                return vec![5];
            }
            state.managed.insert(public.to_vec());
            state.loaded.retain(|key| key.identity.public_key != public);
            state.grants.retain(|grant| grant.id != key.id);
        } else {
            state.loaded.clear();
            state.hide_vault = true;
            state.grants.clear();
        }
        vec![6]
    }
    pub(super) async fn sign(
        &self,
        session: &AgentSession,
        identity: AgentIdentity,
        data: Vec<u8>,
        flags: u32,
        epoch: u64,
    ) -> Result<Vec<u8>, ()> {
        let id = identity.id;
        let public = identity.public_key.clone();
        let source = {
            let state = self.state.lock().unwrap();
            if state.epoch != epoch {
                return Err(());
            }
            if !state.loaded.iter().any(|key| key.identity.id == id)
                && (state.hide_vault || state.managed.contains(&public))
            {
                return Err(());
            }
            state
                .loaded
                .iter()
                .find(|key| key.identity.id == identity.id && key.alive())
                .map(|key| match &key.source {
                    Source::Memory(secret) => Ok(secret.clone()),
                    Source::Vault(id) => Err(*id),
                })
        };
        let result = match source {
            Some(Ok(secret)) => {
                let public = identity.public_key.clone();
                tokio::task::spawn_blocking(move || sign_imported(&secret, &public, &data, flags))
                    .await
                    .map_err(|_| ())?
                    .map_err(|_| ())?
            }
            Some(Err(id)) => {
                let actual = session
                    .identities()
                    .await
                    .map_err(|_| ())?
                    .into_iter()
                    .find(|k| {
                        k.id == id
                            && k.public_key == identity.public_key
                            && k.revision == identity.revision
                    })
                    .ok_or(())?;
                session.sign(actual, data, flags).await.map_err(|_| ())?
            }
            None => session.sign(identity, data, flags).await.map_err(|_| ())?,
        };
        if !self.current(epoch) {
            return Err(());
        }
        let state = self.state.lock().unwrap();
        if state.managed.contains(&public) {
            if !state
                .loaded
                .iter()
                .any(|key| key.identity.id == id && key.alive())
            {
                return Err(());
            }
        } else if state.hide_vault {
            return Err(());
        }
        Ok(result)
    }
}
