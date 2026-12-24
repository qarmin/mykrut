//! `org.freedesktop.FileManager1` on the session bus: "Show in folder" of browsers and other programs.
#![expect(clippy::used_underscore_binding, reason = "the interface macro reads every argument")]

use tracing::{info, warn};
use zbus::{
    fdo::{RequestNameFlags, RequestNameReply},
    interface,
};
use zelazo::app::Inbox;

use crate::{
    model::Msg,
    show_request::{ShowKind, ShowRequest},
};

pub const NAME: &str = "org.freedesktop.FileManager1";
pub const PATH: &str = "/org/freedesktop/FileManager1";

pub struct FileManager1 {
    inbox: Inbox<Msg>,
}

impl FileManager1 {
    fn ask(&self, kind: ShowKind, targets: Vec<String>) {
        let request = ShowRequest { kind, targets }.local_only();
        self.inbox.send(Msg::ShowAsked(request));
    }
}

/// The startup ids are for raising a window without the focus being stolen; a new window needs none.
#[interface(name = "org.freedesktop.FileManager1")]
impl FileManager1 {
    fn show_folders(&self, uris: Vec<String>, _startup_id: &str) {
        self.ask(ShowKind::Open, uris);
    }

    fn show_items(&self, uris: Vec<String>, _startup_id: &str) {
        self.ask(ShowKind::Select, uris);
    }

    fn show_item_properties(&self, uris: Vec<String>, _startup_id: &str) {
        self.ask(ShowKind::Properties, uris);
    }
}

/// Answers on the bus until dropped.
pub struct ShowService {
    _stop: tokio::sync::oneshot::Sender<()>,
}

impl ShowService {
    /// Starts answering on its own thread. While another file manager has the name, this one waits in the queue of the
    /// bus and takes over when that one ends.
    pub fn start(inbox: Inbox<Msg>) -> Option<Self> {
        Self::start_with(zbus::connection::Builder::session, inbox)
    }

    pub(crate) fn start_with<'a>(
        builder: impl FnOnce() -> zbus::connection::Builder<'a> + Send + 'static,
        inbox: Inbox<Msg>,
    ) -> Option<Self> {
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let spawned = std::thread::Builder::new()
            .name("show-service".to_owned())
            .spawn(move || {
                let served = crate::udisks::block_on(async move {
                    let connection = builder().serve_at(PATH, FileManager1 { inbox }).build().await?;
                    let reply = connection
                        .request_name_with_flags(NAME, RequestNameFlags::empty())
                        .await?;
                    match reply {
                        RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner => {
                            info!("answering Show in folder of other programs");
                        }
                        RequestNameReply::InQueue | RequestNameReply::Exists => {
                            info!("another file manager answers Show in folder");
                        }
                    }
                    let _ = stopped.await;
                    Ok::<(), zbus::Error>(())
                });
                match served {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => warn!(error = %e, "cannot answer Show in folder"),
                    Err(e) => warn!(error = ?e, "cannot answer Show in folder"),
                }
            });
        if let Err(e) = spawned {
            warn!(error = %e, "cannot start the Show in folder thread");
            return None;
        }
        Some(Self { _stop: stop })
    }
}
