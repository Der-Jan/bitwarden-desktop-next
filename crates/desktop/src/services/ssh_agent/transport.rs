//! Bounded local transport shared by Unix sockets and private Windows pipes.
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;
use super::{
    Shared,
    protocol::{Bindings, MAX_PACKET},
};
use std::{sync::Arc, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::{mpsc, watch},
};
#[cfg(unix)]
pub(super) use unix::{SocketGuard, bind, serve};
#[cfg(windows)]
pub(super) use windows::{SocketGuard, bind, default_path, serve};
struct AbortTask(tokio::task::JoinHandle<()>);
impl Drop for AbortTask {
    fn drop(&mut self) {
        self.0.abort();
    }
}
async fn connection_loop<S>(stream: S, shared: Arc<Shared>, process: String)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let mut changed = shared.changes.subscribe();
    let epoch = *changed.borrow_and_update();
    let (mut read, mut write) = tokio::io::split(stream);
    let (frames, mut pending) = mpsc::channel(4);
    let (closed, mut disconnected) = watch::channel(false);
    let _reader = AbortTask(tokio::spawn(async move {
        for _ in 0..256 {
            // Header/body share one absolute deadline. Occasional bytes do not renew it.
            let packet = tokio::time::timeout(Duration::from_secs(60), async {
                let length = read.read_u32().await? as usize;
                if length == 0 || length > MAX_PACKET {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "Invalid SSH frame",
                    ));
                }
                let mut bytes = zeroize::Zeroizing::new(vec![0; length]);
                read.read_exact(&mut bytes).await?;
                Ok(bytes)
            })
            .await;
            let Ok(Ok(packet)) = packet else { break };
            if frames.try_send(packet).is_err() {
                break;
            }
        }
        closed.send_replace(true);
    }));
    let mut bindings = Bindings::default();
    loop {
        let packet = tokio::select! { _=changed.changed()=>break,_=disconnected.changed()=>break,packet=pending.recv()=>packet };
        let Some(packet) = packet else { break };
        if *disconnected.borrow() || *changed.borrow() != epoch {
            break;
        }
        let reply = tokio::select! { _=changed.changed()=>break,_=disconnected.changed()=>break,reply=shared.handle(packet,&mut bindings,epoch,&process)=>reply };
        if *disconnected.borrow() || *changed.borrow() != epoch {
            break;
        }
        if reply.first() == Some(&14) && !shared.current(epoch) {
            break;
        }
        let mut frame = Vec::with_capacity(4 + reply.len());
        frame.extend_from_slice(&(reply.len() as u32).to_be_bytes());
        frame.extend_from_slice(&reply);
        if !matches!(
            tokio::time::timeout(Duration::from_secs(5), write.write_all(&frame)).await,
            Ok(Ok(()))
        ) {
            break;
        }
    }
}
