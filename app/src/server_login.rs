//! What a server asks before it lets in: the user, domain and password it wants, or whether its unknown key is trusted.

use zelazo::{
    app::{Element, ViewCx},
    widgets::{ElementExt, button, dialog, muted, text_input},
};

use crate::{
    dialog_fit::dismissable,
    gio_mount::{Agreed, Login, LoginAsk, Secret},
    i18n::{tr, trf},
    model::{FileManager, Msg},
    open_in::OpenIn,
    password_dialog::PasswordKind,
    remote_uri::display_authority,
    text_fields::FieldMenu,
};

pub const USER_KEY: &str = "login-user";
const DOMAIN_KEY: &str = "login-domain";

/// An address being connected to; it holds no password, `login` does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connection {
    pub uri: String,
    pub login: Login,
    pub open_in: OpenIn,
}

/// The login dialog: what the server asks and, in `ask`, what is typed so far.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerLogin {
    pub connection: Connection,
    pub ask: LoginAsk,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerQuestion {
    pub connection: Connection,
    pub message: String,
    pub choices: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginField {
    User,
    Domain,
}

/// A key or an address longer than a line of the dialog may go on in the next one.
fn breakable(text: &str) -> String {
    const LONG_WORD: usize = 24;
    const BREAK: char = '\u{200b}';
    let mut broken = String::with_capacity(text.len());
    let mut run = 0;
    for letter in text.chars() {
        run = if letter.is_whitespace() { 0 } else { run + 1 };
        if run > LONG_WORD {
            broken.push(BREAK);
            run = 1;
        }
        broken.push(letter);
    }
    broken
}

impl ServerLogin {
    pub fn new(connection: Connection, mut ask: LoginAsk) -> Self {
        // what was typed for the last attempt stays
        for (field, typed) in [
            (&mut ask.user, &connection.login.user),
            (&mut ask.domain, &connection.login.domain),
        ] {
            if let (Some(shown), Some(typed)) = (field, typed) {
                shown.clone_from(typed);
            }
        }
        Self { connection, ask }
    }

    pub fn edit(&mut self, field: LoginField, text: String) {
        match field {
            LoginField::User => self.ask.user = Some(text),
            LoginField::Domain => self.ask.domain = Some(text),
        }
    }

    pub fn with_password(self, password: String) -> Connection {
        Connection {
            login: Login {
                anonymous: false,
                user: self.ask.user,
                domain: self.ask.domain,
                password: Some(Secret(password)),
                agreed: self.connection.login.agreed,
            },
            ..self.connection
        }
    }
}

impl ServerQuestion {
    fn answered(&self, choice: usize) -> Connection {
        let mut connection = self.connection.clone();
        connection.login.agreed.push(Agreed {
            question: self.message.clone(),
            choice,
        });
        connection
    }
}

impl FileManager {
    pub(crate) fn server_login_dialog(&self, cx: &ViewCx, login: &ServerLogin) -> Element<Msg> {
        let field = |key: &'static str, name: &'static str, field: LoginField, text: &Option<String>| {
            text.as_ref().map(|text| {
                text_input(cx, key, name, text.clone())
                    .placeholder(name)
                    .build()
                    .with_menu(cx)
                    .on_input(move |text| Msg::LoginInput(field, text))
                    .on_submit(|_| Msg::DialogOk)
            })
        };
        let above = [
            field(USER_KEY, tr("User name"), LoginField::User, &login.ask.user),
            field(DOMAIN_KEY, tr("Domain"), LoginField::Domain, &login.ask.domain),
        ];
        let server = display_authority(&login.connection.uri);
        let hint = (!login.ask.message.is_empty()).then(|| breakable(&login.ask.message));
        self.password_dialog(
            cx,
            &server,
            login.ask.refused,
            PasswordKind::Remote {
                hint,
                above: above.into_iter().flatten().collect(),
            },
        )
    }

    /// The last of several choices is the one that gives up, as gvfs orders them.
    pub(crate) fn server_question_dialog(cx: &ViewCx, asked: &ServerQuestion) -> Element<Msg> {
        let last = asked.choices.len().saturating_sub(1);
        let mut buttons: Vec<_> = asked
            .choices
            .iter()
            .enumerate()
            .filter(|(i, _)| last == 0 || *i < last)
            .map(|(i, choice)| {
                button(cx, format!("server-choice-{i}"), choice.clone())
                    .secondary()
                    .on_press(Msg::Connect(Box::new(asked.answered(i))))
            })
            .collect();
        buttons.insert(
            0,
            button(cx, "dialog-cancel", tr("Cancel"))
                .ghost()
                .on_press(Msg::DialogCancel),
        );
        let title = trf(
            "{server} asks",
            &[("server", &display_authority(&asked.connection.uri))],
        );
        let body = vec![
            muted("server-question", breakable(&asked.message)),
            crate::dialogs::footer(cx, "dialog-buttons", buttons),
        ];
        dismissable(dialog(cx, "dialog", &title, body), Msg::DialogCancel)
    }
}
