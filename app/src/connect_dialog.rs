//! The "Connect to server" dialog: protocol buttons that set the scheme of the address, the address field with an
//! example for the chosen protocol, the servers connected before (`connect_recent.rs`), and Connect, enabled once the
//! address names a server.

use zelazo::{
    app::{Element, Space, ViewCx},
    widgets::{ElementExt, button, dialog, muted, row_wrap, text_input},
};

use crate::{
    dialog_fit::dismissable,
    dialogs::NAME_FIELD,
    i18n::{tr, trf},
    model::{FileManager, Msg},
    text_fields::FieldMenu,
};

/// The protocols offered as buttons; `remote_uri::REMOTE_SCHEMES` accepts a few more typed by hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    Sftp,
    Smb,
    Ftp,
    Davs,
    Nfs,
}

impl Protocol {
    pub const ALL: [Self; 5] = [Self::Sftp, Self::Smb, Self::Ftp, Self::Davs, Self::Nfs];

    pub fn scheme(self) -> &'static str {
        match self {
            Self::Sftp => "sftp",
            Self::Smb => "smb",
            Self::Ftp => "ftp",
            Self::Davs => "davs",
            Self::Nfs => "nfs",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Sftp => "SSH",
            Self::Smb => "SMB",
            Self::Ftp => "FTP",
            Self::Davs => "WebDAV",
            Self::Nfs => "NFS",
        }
    }

    fn example(self) -> &'static str {
        match self {
            Self::Sftp => "sftp://user@host/path",
            Self::Smb => "smb://host/share",
            Self::Ftp => "ftp://host/path",
            Self::Davs => "davs://host/path",
            Self::Nfs => "nfs://host/export",
        }
    }

    /// The protocol `address` starts with, if it is one of the buttons.
    pub fn of(address: &str) -> Option<Self> {
        let (scheme, _) = address.trim().split_once("://")?;
        Self::ALL.into_iter().find(|p| p.scheme().eq_ignore_ascii_case(scheme))
    }

    /// `address` with its scheme replaced by this protocol (or put in front when it has none).
    pub fn applied_to(self, address: &str) -> String {
        let trimmed = address.trim();
        let rest = trimmed.split_once("://").map_or(trimmed, |(_, rest)| rest);
        format!("{}://{rest}", self.scheme())
    }
}

impl FileManager {
    pub(crate) fn connect_dialog(&self, cx: &ViewCx) -> Element<Msg> {
        let chosen = Protocol::of(&self.dialog_text);
        let protocols = row_wrap(
            cx,
            "connect-protocols",
            Space::Xs,
            Protocol::ALL.map(|p| {
                let pick = button(cx, format!("connect-protocol-{}", p.scheme()), p.label());
                let pick = if chosen == Some(p) {
                    pick.primary()
                } else {
                    pick.secondary()
                };
                pick.on_press(Msg::ConnectAddress(p.applied_to(&self.dialog_text)))
            }),
        );
        cx.focus_on_show(NAME_FIELD);
        cx.caret_to_end_on_show(NAME_FIELD);
        let field = text_input(cx, NAME_FIELD, tr("Address"), self.dialog_text.clone())
            .placeholder(Protocol::Sftp.example())
            .build()
            .with_menu(cx)
            .on_input(Msg::DialogInput)
            .on_submit(|_| Msg::DialogOk);
        let hint = match chosen {
            Some(p) => trf("For example {address}", &[("address", p.example())]),
            None if crate::remote_uri::is_remote_uri(&self.dialog_text) => String::new(),
            None => tr("Start the address with a protocol, such as sftp:// or smb://").to_owned(),
        };
        let buttons = crate::dialogs::footer(
            cx,
            "dialog-buttons",
            [
                button(cx, "dialog-cancel", tr("Cancel"))
                    .ghost()
                    .on_press(Msg::DialogCancel),
                button(cx, "dialog-ok", tr("Connect"))
                    .primary()
                    .disabled(!crate::remote_uri::names_a_server(&self.dialog_text))
                    .on_press(Msg::DialogOk),
            ],
        );
        let mut body = vec![protocols, field];
        if !hint.is_empty() {
            body.push(muted("connect-hint", hint));
        }
        body.extend(self.connect_recent(cx));
        body.push(buttons);
        dismissable(dialog(cx, "dialog", tr("Connect to server"), body), Msg::DialogCancel)
    }
}

#[cfg(test)]
mod tests {
    use super::Protocol;

    #[test]
    fn a_protocol_button_swaps_the_scheme_and_keeps_the_rest() {
        assert_eq!(Protocol::Smb.applied_to("sftp://me@box/x"), "smb://me@box/x");
        assert_eq!(Protocol::Ftp.applied_to("  box.local "), "ftp://box.local");
        assert_eq!(Protocol::of("SMB://nas/share"), Some(Protocol::Smb));
        assert_eq!(Protocol::of("ssh://host"), None);
        assert_eq!(Protocol::of("host"), None);
    }
}
