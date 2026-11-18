use super::super::Shared;
use super::connection_loop;
use std::{
    os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::{net::UnixListener, sync::Semaphore, task::JoinSet};

pub(crate) struct SocketGuard {
    path: PathBuf,
    device: u64,
    inode: u64,
}
impl Drop for SocketGuard {
    fn drop(&mut self) {
        if let Ok(meta) = self.path.symlink_metadata()
            && meta.file_type().is_socket()
            && meta.dev() == self.device
            && meta.ino() == self.inode
        {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}
pub(crate) fn bind(path: &Path) -> Result<(UnixListener, SocketGuard), &'static str> {
    if !path.is_absolute() {
        return Err("SSH-Socketpfad muss absolut sein (BITWARDEN_SSH_AUTH_SOCK)");
    }
    if path.as_os_str().as_encoded_bytes().len() > 100 {
        return Err("SSH-Socketpfad ist zu lang");
    }
    let base = path.parent().ok_or("Ungültiger SSH-Socketpfad")?;
    let uid = unsafe { libc::geteuid() };
    match base.symlink_metadata() {
        Ok(meta)
            if meta.is_dir()
                && !meta.file_type().is_symlink()
                && meta.uid() == uid
                && meta.mode() & 0o077 == 0 => {}
        Ok(_) => {
            return Err(
                "SSH-Socket benötigt ein privates Laufzeitverzeichnis (0700, eigener Benutzer)",
            );
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(base)
                .map_err(|_| "SSH-Laufzeitverzeichnis konnte nicht erstellt werden")?;
        }
        Err(_) => return Err("SSH-Laufzeitverzeichnis ist nicht verfügbar"),
    }
    // Never replace an existing socket, file or symlink, including stale paths.
    if path.symlink_metadata().is_ok() {
        return Err("SSH-Socketpfad ist bereits belegt; vorhandener Eintrag bleibt unverändert");
    }
    let listener =
        UnixListener::bind(path).map_err(|_| "SSH-Socket konnte nicht gebunden werden")?;
    let meta = path
        .symlink_metadata()
        .map_err(|_| "SSH-Socket konnte nicht geprüft werden")?;
    let guard = SocketGuard {
        path: path.into(),
        device: meta.dev(),
        inode: meta.ino(),
    };
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
        .map_err(|_| "SSH-Socketrechte konnten nicht gesetzt werden")?;
    Ok((listener, guard))
}
pub(crate) async fn serve(listener: UnixListener, shared: Arc<Shared>) {
    let slots = Arc::new(Semaphore::new(4));
    let mut tasks = JoinSet::new();
    loop {
        tokio::select! {
            connection=listener.accept()=>{
                let Ok((stream,_))=connection else {break};
                let Ok(permit)=slots.clone().try_acquire_owned() else {continue};
                let Ok(credentials)=stream.peer_cred() else {continue};
                if credentials.uid()!=unsafe{libc::geteuid()} {continue;}
                let pid=credentials.pid();
                let process=pid.map(|pid| {
                    let name=std::fs::read_to_string(format!("/proc/{pid}/comm")).ok().map(|n|crate::services::sdk::ssh_agent::clean_label(n.trim(),128)).unwrap_or_else(||"unbekannt".into());
                    format!("{name} (PID {pid})")
                }).unwrap_or_else(||"unbekannter lokaler Prozess".into());
                let shared=shared.clone();
                tasks.spawn(async move {let _permit=permit;connection_loop(stream,shared,process).await;});
            },
            _=tasks.join_next(),if !tasks.is_empty()=>{},
        }
    }
}
