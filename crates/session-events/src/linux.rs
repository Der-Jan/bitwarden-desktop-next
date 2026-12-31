//! Linux lock/sleep events via systemd-logind D-Bus signals.
//!
//! - `Lock` / `Unlock` on the current session (resolved via
//!   `GetSessionByPID(self)`).
//! - `PrepareForSleep(start: bool)` on the manager — `true` means the system
//!   is about to suspend, `false` means it has resumed.
//!
//! ScreenSaver notifications can wake a pending startup check even when
//! the desktop has no logind session. They are never proof of an unlock.

use std::pin::Pin;
use std::process;
use std::task::{Context, Poll};

use futures_core::Stream;
use futures_util::StreamExt;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use zbus::proxy;
use zbus::zvariant::OwnedObjectPath;

use crate::{DesktopState, SessionEvent};

#[proxy(
    interface = "org.freedesktop.login1.Manager",
    default_service = "org.freedesktop.login1",
    default_path = "/org/freedesktop/login1"
)]
trait LogindManager {
    #[zbus(name = "GetSessionByPID")]
    fn get_session_by_pid(&self, pid: u32) -> zbus::Result<OwnedObjectPath>;

    #[zbus(signal)]
    fn prepare_for_sleep(&self, start: bool) -> zbus::Result<()>;
}

#[proxy(
    interface = "org.freedesktop.login1.Session",
    default_service = "org.freedesktop.login1"
)]
trait LogindSession {
    #[zbus(property)]
    fn locked_hint(&self) -> zbus::Result<bool>;

    #[zbus(property)]
    fn active(&self) -> zbus::Result<bool>;

    #[zbus(signal)]
    fn lock(&self) -> zbus::Result<()>;

    #[zbus(signal)]
    fn unlock(&self) -> zbus::Result<()>;
}

pub(crate) fn platform_stream() -> impl Stream<Item = SessionEvent> + Send + 'static {
    let (tx, rx) = mpsc::channel::<SessionEvent>(16);

    let handle = tokio::spawn(async move {
        let (logind, saver) = tokio::join!(run_listener(tx.clone()), watch_screensavers(tx));
        if let Err(e) = saver {
            tracing::debug!(error = %e, "session-events: screensaver listener exited");
        }
        if let Err(e) = logind {
            tracing::debug!(error = %e, "session-events: logind listener exited");
        }
    });

    LinuxStream {
        rx,
        handle: Some(handle),
    }
}

struct LinuxStream {
    rx: mpsc::Receiver<SessionEvent>,
    handle: Option<JoinHandle<()>>,
}

impl Stream for LinuxStream {
    type Item = SessionEvent;
    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.rx.poll_recv(cx)
    }
}

impl Drop for LinuxStream {
    fn drop(&mut self) {
        if let Some(h) = self.handle.take() {
            h.abort();
        }
    }
}

async fn current_session(conn: &zbus::Connection) -> zbus::Result<LogindSessionProxy<'_>> {
    let manager = LogindManagerProxy::new(conn).await?;
    let session_path = manager.get_session_by_pid(process::id()).await?;
    LogindSessionProxy::builder(conn)
        .path(session_path)?
        .build()
        .await
}

async fn logind_blocked() -> zbus::Result<bool> {
    let conn = zbus::Connection::system().await?;
    let session = current_session(&conn).await?;
    Ok(!session.active().await? || session.locked_hint().await?)
}

const SCREEN_SAVERS: [(&str, &str); 2] = [
    (
        "org.freedesktop.ScreenSaver",
        "/org/freedesktop/ScreenSaver",
    ),
    ("org.gnome.ScreenSaver", "/org/gnome/ScreenSaver"),
];

async fn saver_proxy(
    conn: &zbus::Connection,
    (name, path): (&'static str, &'static str),
) -> zbus::Result<zbus::Proxy<'static>> {
    zbus::proxy::Builder::<zbus::Proxy>::new(conn)
        .destination(name)?
        .interface(name)?
        .path(path)?
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await
}

async fn watch_screensavers(tx: mpsc::Sender<SessionEvent>) -> zbus::Result<()> {
    let conn = zbus::Connection::session().await?;
    let mut signals = futures_util::stream::SelectAll::new();
    for service in SCREEN_SAVERS {
        let proxy = saver_proxy(&conn, service).await?;
        if let Ok(stream) = proxy.receive_signal("ActiveChanged").await {
            signals.push(stream);
        }
    }
    while signals.next().await.is_some() {
        if tx.send(SessionEvent::DesktopChanged).await.is_err() {
            break;
        }
    }
    Ok(())
}

// Do not start a screen saver service just to ask if it is active.
async fn screensaver_active() -> Option<bool> {
    let conn = zbus::Connection::session().await.ok()?;
    let mut active = None;
    for service in SCREEN_SAVERS {
        let Ok(proxy) = saver_proxy(&conn, service).await else {
            continue;
        };
        if let Ok(Some(value)) = proxy
            .call_with_flags::<_, _, bool>(
                "GetActive",
                zbus::proxy::MethodFlags::NoAutoStart.into(),
                &(),
            )
            .await
        {
            if value {
                return Some(true);
            }
            active = Some(false);
        }
    }
    active
}

pub(crate) async fn desktop_state() -> DesktopState {
    let (logind, saver) = tokio::join!(logind_blocked(), screensaver_active());
    match (logind.ok(), saver) {
        (Some(true), _) | (_, Some(true)) => DesktopState::LockedOrInactive,
        (Some(false), _) | (_, Some(false)) => DesktopState::Ready,
        _ => DesktopState::Unknown,
    }
}

async fn run_listener(tx: mpsc::Sender<SessionEvent>) -> zbus::Result<()> {
    let conn = zbus::Connection::system().await?;
    let manager = LogindManagerProxy::new(&conn).await?;
    let session = current_session(&conn).await?;

    let mut sleep = manager.receive_prepare_for_sleep().await?;
    let mut lock = session.receive_lock().await?;
    let mut unlock = session.receive_unlock().await?;
    let mut locked_hint = session.receive_locked_hint_changed().await;
    let mut active = session.receive_active_changed().await;

    loop {
        tokio::select! {
            biased;
            Some(signal) = sleep.next() => {
                match signal.args() {
                    Ok(args) => {
                        let ev = if args.start { SessionEvent::Suspended } else { SessionEvent::Resumed };
                        if tx.send(ev).await.is_err() { return Ok(()); }
                    }
                    Err(e) => tracing::debug!(error = %e, "PrepareForSleep args parse failed"),
                }
            }
            Some(_) = lock.next() => {
                if tx.send(SessionEvent::Locked).await.is_err() { return Ok(()); }
            }
            Some(_) = unlock.next() => {
                if tx.send(SessionEvent::Unlocked).await.is_err() { return Ok(()); }
            }
            Some(_) = locked_hint.next() => {
                if tx.send(SessionEvent::DesktopChanged).await.is_err() { return Ok(()); }
            }
            Some(_) = active.next() => {
                if tx.send(SessionEvent::DesktopChanged).await.is_err() { return Ok(()); }
            }
            else => return Ok(()), // all streams ended
        }
    }
}
