//! Learns from gvfs itself that a server or phone was mounted or let go: its daemon tells the session bus. Watching the
//! folder of the mounts instead would report every listing of it as a change, and needs the folder to exist.

use futures_lite::StreamExt;
use tracing::{debug, info};
use zbus::{Connection, MatchRule, MessageStream, message::Type};

use crate::udisks;

const MOUNT_TRACKER: &str = "org.gtk.vfs.MountTracker";

pub async fn watch(connection: &Connection, changed: &(dyn Fn() + Sync)) -> zbus::Result<()> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(MOUNT_TRACKER)
        .build()?;
    let mut signals = MessageStream::for_match_rule(rule, connection, None).await?;
    while let Some(signal) = signals.next().await {
        signal?;
        changed();
    }
    Ok(())
}

/// Calls `changed` on a thread of its own for the life of the process.
pub fn start(changed: impl Fn() + Send + Sync + 'static) {
    std::thread::spawn(move || {
        loop {
            let watched = udisks::block_on(async {
                let connection = Connection::session().await?;
                info!("watching the mounts of gvfs");
                watch(&connection, &changed).await
            });
            debug!(?watched, "the watch of gvfs ended");
            std::thread::sleep(udisks::RECONNECT);
        }
    });
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc::channel, time::Duration};

    use super::*;
    use crate::tests_udisks::{connect, start_bus};

    #[test]
    fn a_mount_made_by_another_program_is_noticed() {
        let Some((_bus, address)) = start_bus() else {
            return;
        };
        let (sender, changes) = channel();
        let sender = std::sync::Mutex::new(sender);
        udisks::block_on(async move {
            let (watcher, gvfs) = (connect(&address).await, connect(&address).await);
            let notify = || sender.lock().unwrap().send(()).unwrap();
            let tell = async {
                loop {
                    let name = "Mounted";
                    let path = "/org/gtk/vfs/mounttracker";
                    gvfs.emit_signal(None::<&str>, path, MOUNT_TRACKER, name, &())
                        .await
                        .unwrap();
                    if changes.try_recv().is_ok() {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            };
            let heard = async {
                tokio::select! {
                    ended = watch(&watcher, &notify) => panic!("{ended:?}"),
                    () = tell => {}
                }
            };
            tokio::time::timeout(Duration::from_secs(20), heard).await.unwrap();
        })
        .unwrap();
    }
}
