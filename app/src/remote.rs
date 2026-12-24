//! Servers (ssh/sftp/smb/ftp/dav/nfs) through GVFS: `gio mount` the address, then browse its FUSE directory under
//! `/run/user/<uid>/gvfs`, which is an ordinary local folder for the rest of the app.

use std::path::PathBuf;

use tracing::warn;
use zelazo::app::{Element, Task, ViewCx};

use crate::{
    gio_mount::{GiveUp, Login, MountStop, Secret},
    i18n::{tr, trf},
    model::{Dialog, FileManager, Msg},
    network::NetworkState,
    remote_uri::{display_authority, parse_uri, resolve_mounted, split_password},
    server_login::{Connection, ServerLogin, ServerQuestion},
    status_bar::status_button,
};

/// How long the question of a server waits for the user to be done with another dialog.
const DIALOG_WAIT: std::time::Duration = std::time::Duration::from_millis(500);

/// What a server that let in leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reached {
    Folder(PathBuf),
    /// Mounted, but gvfs shows no folder for it.
    NoFolder,
    /// A Samba server without a share named: its shares are to be listed.
    Server,
}

/// Beside what the status bar says while a server has not answered yet.
pub const STOP_CONNECTING: &str = "status-stop-connecting";

/// An attempt to reach a server that has not ended yet.
#[derive(Debug)]
pub struct Attempt {
    uri: String,
    give_up: GiveUp,
}

fn reach(connection: &Connection, give_up: &GiveUp) -> Result<Reached, MountStop> {
    let uri = &connection.uri;
    let whole_server = crate::shares::names_only_a_server(uri);
    if let Some(folder) = resolve_mounted(uri).filter(|_| !whole_server) {
        return Ok(Reached::Folder(folder));
    }
    crate::gio_mount::mount(uri, &connection.login, give_up)?;
    Ok(if whole_server {
        Reached::Server
    } else {
        resolve_mounted(uri).map_or(Reached::NoFolder, Reached::Folder)
    })
}

impl FileManager {
    pub(crate) fn save_servers(&self) {
        if let Err(e) = crate::servers::save(&self.servers) {
            warn!(error = %e, "could not save the server list");
        }
    }

    fn connect(&mut self, connection: Connection) {
        let give_up = self.wait_for_server(&connection.uri);
        self.run_waiting(move || Msg::ServerAnswered {
            result: match reach(&connection, &give_up) {
                _ if give_up.is_raised() => Err(MountStop::GivenUp),
                result => result,
            },
            connection: Box::new(connection),
        });
    }

    /// Says which server is waited for; the user can give it up.
    pub(crate) fn wait_for_server(&mut self, uri: &str) -> GiveUp {
        let server = display_authority(uri);
        self.status_note = Some(trf("Connecting to {server}...", &[("server", &server)]));
        let give_up = GiveUp::default();
        self.connecting.push(Attempt {
            uri: uri.to_owned(),
            give_up: give_up.clone(),
        });
        give_up
    }

    fn give_up_servers(&mut self) {
        for attempt in self.connecting.drain(..) {
            attempt.give_up.raise();
        }
        self.status_note = None;
    }

    pub(crate) fn stop_connecting_button(&self, cx: &ViewCx) -> Option<Element<Msg>> {
        let label = || tr("Stop connecting").to_owned();
        (!self.connecting.is_empty()).then(|| status_button(cx, STOP_CONNECTING, label(), Msg::StopConnecting))
    }

    fn server_answered(&mut self, connection: Connection, result: Result<Reached, MountStop>) -> Task<Msg> {
        if result == Err(MountStop::GivenUp) {
            // the server may have been mounted just before
            return self.devices_changed();
        }
        if let Some(at) = self.connecting.iter().position(|attempt| attempt.uri == connection.uri) {
            self.connecting.remove(at);
        }
        let asks = matches!(
            result,
            Ok(Reached::Server) | Err(MountStop::Login(_) | MountStop::Question { .. })
        );
        if asks && self.dialog.is_some() {
            // what is typed in the open dialog must not be lost
            let connection = Box::new(connection);
            return Task::after(DIALOG_WAIT, Msg::ServerAnswered { connection, result });
        }
        self.status_note = None;
        let uri = &connection.uri;
        let server = display_authority(uri);
        if result.is_ok() && self.servers.remember(uri) {
            self.save_servers();
        }
        match result {
            Ok(Reached::Folder(folder)) => {
                let open = self.open_in(&connection.open_in, folder, &server);
                return Task::batch([open, self.devices_changed()]);
            }
            Ok(Reached::NoFolder) => {
                self.error = Some(trf("Mounted, but no folder found for {uri}", &[("uri", uri)]));
            }
            Ok(Reached::Server) => {
                self.start_dialog(Dialog::Network(NetworkState::ReadingShares), String::new());
                let uri = connection.uri;
                self.run_waiting(move || crate::shares::read(&uri));
            }
            Err(MountStop::Login(ask)) => {
                let login = ServerLogin::new(connection, ask);
                self.start_dialog(Dialog::ServerLogin(Box::new(login)), String::new());
            }
            Err(MountStop::Question { message, choices }) => {
                let question = ServerQuestion {
                    connection,
                    message,
                    choices,
                };
                self.start_dialog(Dialog::ServerQuestion(Box::new(question)), String::new());
            }
            Err(MountStop::GivenUp) => {}
            Err(MountStop::Failed(e)) => self.error = Some(format!("{server}: {}", e.text())),
        }
        Task::none()
    }

    pub(crate) fn apply_remote(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::RemoteOpen(address) => {
                let (uri, password) = split_password(&address);
                self.tab_mut().editing_path = false;
                let named = parse_uri(&uri).is_some_and(|parsed| parsed.names_a_user());
                let login = Login {
                    anonymous: password.is_none() && !named,
                    password: password.map(Secret),
                    ..Login::default()
                };
                let open_in = self.this_tab();
                self.connect(Connection { uri, login, open_in });
            }
            Msg::Connect(connection) => {
                self.dialog = None;
                self.connect(*connection);
            }
            Msg::StopConnecting => self.give_up_servers(),
            Msg::LoginInput(field, text) => {
                if let Some(Dialog::ServerLogin(login)) = &mut self.dialog {
                    login.edit(field, text);
                }
            }
            Msg::ServerAnswered { connection, result } => return self.server_answered(*connection, result),
            Msg::StartNetwork => {
                self.start_dialog(Dialog::Network(NetworkState::Scanning), String::new());
                self.run_waiting(|| {
                    Msg::NetworkScanned(if crate::mock::is_mock() {
                        Err(tr("Network browsing is off in mock mode.").to_owned())
                    } else {
                        crate::network::scan()
                    })
                });
            }
            Msg::NetworkScanned(result) => {
                let awaited = !matches!(
                    self.dialog,
                    Some(Dialog::Network(
                        NetworkState::ReadingShares | NetworkState::Shares { .. }
                    ))
                );
                if awaited && matches!(self.dialog, Some(Dialog::Network(_))) {
                    self.dialog = Some(Dialog::Network(match result {
                        Ok(hosts) => NetworkState::Found(hosts),
                        Err(why) => NetworkState::Failed(why),
                    }));
                }
            }
            Msg::SharesListed(state) => {
                if matches!(self.dialog, Some(Dialog::Network(NetworkState::ReadingShares))) {
                    self.dialog = Some(Dialog::Network(state));
                }
            }
            Msg::NetworkOpen(uri) => {
                self.dialog = None;
                return self.apply_remote(Msg::RemoteOpen(uri));
            }
            Msg::StartConnect => self.start_dialog(Dialog::ConnectServer, "sftp://".to_owned()),
            Msg::RemoveServer(uri) => {
                self.servers.forget(&uri);
                self.dialog = None;
                self.save_servers();
            }
            Msg::EditServer(uri) => {
                let name = self
                    .servers
                    .entries
                    .iter()
                    .find(|e| e.uri == uri)
                    .map(|e| e.name.clone());
                if let Some(name) = name {
                    self.start_dialog(Dialog::EditServer(uri), name);
                }
            }
            _ => {}
        }
        Task::none()
    }
}
