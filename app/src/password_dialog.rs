//! The dialog asking for the password of an encrypted archive, a locked disk or a server: what it unlocks, a masked
//! field with "Show password", a wrong password said in the danger color, the button named for the action.

use zelazo::{
    app::{Element, ViewCx},
    widgets::{ElementExt, button, checkbox, dialog, error_text, muted, text_input},
};

use crate::{
    dialog_fit::dismissable,
    dialogs::NAME_FIELD,
    i18n::{tr, trf},
    model::{FileManager, Msg},
    text_fields::FieldMenu,
};

pub const SHOW_KEY: &str = "dialog-show-password";
pub const ERROR_KEY: &str = "dialog-error";

pub enum PasswordKind {
    Archive,
    Disk,
    /// `hint` is what the server says, `above` the fields for what else it asks.
    Remote {
        hint: Option<String>,
        above: Vec<Element<Msg>>,
    },
}

impl PasswordKind {
    fn prompt(&self, name: &str) -> String {
        let name = [("name", name)];
        match self {
            Self::Archive => trf("{name} is encrypted. Enter its password to extract it.", &name),
            Self::Disk => trf("{name} is encrypted. Enter its passphrase to unlock it.", &name),
            Self::Remote { hint: Some(hint), .. } => hint.clone(),
            Self::Remote { hint: None, .. } => {
                trf("{name} refused anonymous access. Enter the password to connect.", &name)
            }
        }
    }

    fn wrong(&self) -> &'static str {
        match self {
            Self::Archive | Self::Disk => tr("Wrong password, try again."),
            Self::Remote { .. } => tr("Could not connect, check the password."),
        }
    }

    fn action(&self) -> &'static str {
        match self {
            Self::Archive => tr("Extract"),
            Self::Disk => tr("Unlock"),
            Self::Remote { .. } => tr("Connect"),
        }
    }
}

impl FileManager {
    /// `name` is the archive, the disk or the server the password is for.
    pub(crate) fn password_dialog(&self, cx: &ViewCx, name: &str, retry: bool, kind: PasswordKind) -> Element<Msg> {
        let field = text_input(cx, NAME_FIELD, tr("Password"), self.dialog_text.clone())
            .masked(!self.password_shown)
            .placeholder(tr("Password"))
            .invalid(retry)
            .build()
            .with_menu(cx)
            .on_input(Msg::DialogInput)
            .on_submit(|_| Msg::DialogOk);
        let show = checkbox(cx, SHOW_KEY, tr("Show password"), self.password_shown).on_toggle(Msg::ShowPassword);
        let buttons = crate::dialogs::footer(
            cx,
            "dialog-buttons",
            [
                button(cx, "dialog-cancel", tr("Cancel"))
                    .ghost()
                    .on_press(Msg::DialogCancel),
                button(cx, "dialog-ok", kind.action())
                    .primary()
                    // a server may have users without a password
                    .disabled(self.dialog_text.is_empty() && !matches!(kind, PasswordKind::Remote { .. }))
                    .on_press(Msg::DialogOk),
            ],
        );
        let mut body = vec![muted("dialog-hint", kind.prompt(name))];
        let wrong = kind.wrong();
        match kind {
            PasswordKind::Remote { above, .. } if !above.is_empty() => {
                cx.focus_on_show(crate::server_login::USER_KEY);
                body.extend(above);
            }
            _ => cx.focus_on_show(NAME_FIELD),
        }
        body.push(field);
        if retry {
            body.push(error_text(ERROR_KEY, wrong));
        }
        body.extend([show, buttons]);
        dismissable(dialog(cx, "dialog", tr("Password required"), body), Msg::DialogCancel)
    }
}
