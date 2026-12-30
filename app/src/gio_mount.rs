//! `gio mount ADDRESS` and what it asks on the way: the user, the domain and the password of a server, or a question
//! such as whether the unknown key of an ssh host is trusted. Each prompt gets its own answer, and one without an answer
//! ends the attempt with [`MountStop`], so the window can ask the user and try again.

use std::{
    io::{Read, Write},
    process::{ChildStdin, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError, channel},
    },
    time::{Duration, Instant},
};

use crate::{
    device_error::DeviceError,
    gio::{self, Running},
    i18n::tr,
};

/// Printed without a line end in front of a prompt when the input is no terminal.
const ECHO_WARNING: &str = "Warning! Password will be echoed";

/// How often a server that says nothing is left to see whether the user gave up.
const GIVE_UP_POLL: Duration = Duration::from_millis(100);

/// Raised when the user does not want to wait for a server any more.
#[derive(Clone, Debug, Default)]
pub struct GiveUp(Arc<AtomicBool>);

impl GiveUp {
    pub fn raise(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_raised(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// A password that does not show in logs.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// What the user agreed to: the question as it was shown and the number of the choice, from 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agreed {
    pub question: String,
    pub choice: usize,
}

/// The answers known before an attempt.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Login {
    /// Log in as nobody where the server allows it.
    pub anonymous: bool,
    pub user: Option<String>,
    pub domain: Option<String>,
    pub password: Option<Secret>,
    pub agreed: Vec<Agreed>,
}

/// What a server wants to know; a user or domain it asks for comes with what gvfs proposes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoginAsk {
    pub message: String,
    pub user: Option<String>,
    pub domain: Option<String>,
    /// The login just tried was not accepted.
    pub refused: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MountStop {
    Login(LoginAsk),
    Question { message: String, choices: Vec<String> },
    Failed(DeviceError),
    GivenUp,
}

impl From<DeviceError> for MountStop {
    fn from(e: DeviceError) -> Self {
        Self::Failed(e)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Prompt {
    User,
    Domain,
    Password,
    Choice,
}

impl Prompt {
    const ALL: [Self; 4] = [Self::User, Self::Domain, Self::Password, Self::Choice];

    const fn word(self) -> &'static str {
        match self {
            Self::User => "User",
            Self::Domain => "Domain",
            Self::Password => "Password",
            Self::Choice => "Choice",
        }
    }

    /// The prompt an unfinished line is, with the answer it proposes: `User [me]: `.
    fn parse(line: &str) -> Option<(Self, String)> {
        let line = line.strip_prefix(ECHO_WARNING).unwrap_or(line).strip_suffix(": ")?;
        Self::ALL.into_iter().find_map(|prompt| {
            let rest = line.strip_prefix(prompt.word())?;
            if rest.is_empty() {
                return Some((prompt, String::new()));
            }
            let proposed = rest.strip_prefix(" [")?.strip_suffix(']')?;
            Some((prompt, proposed.to_owned()))
        })
    }
}

/// `[1] Log In Anyway`, the lines after the text of a question.
fn choice_of(line: &str) -> Option<&str> {
    let (number, text) = line.strip_prefix('[')?.split_once("] ")?;
    number.parse::<usize>().ok().map(|_| text)
}

struct Talk<'a> {
    login: &'a Login,
    ask: LoginAsk,
    user_given: bool,
    password_given: bool,
}

impl Talk<'_> {
    /// What to write for `prompt`, which follows the finished lines `said`.
    fn answer(&mut self, prompt: Prompt, proposed: String, said: &str) -> Result<String, MountStop> {
        let lines: Vec<&str> = said.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
        if prompt == Prompt::Choice {
            return self.choice(&lines);
        }
        if !lines.is_empty() {
            self.ask.message = lines.join("\n");
        }
        match prompt {
            Prompt::User => {
                self.ask.user = Some(proposed);
                if std::mem::replace(&mut self.user_given, true) && !self.password_given {
                    return Err(self.stop());
                }
                Ok(self.login.user.clone().unwrap_or_default())
            }
            Prompt::Domain => {
                self.ask.domain = Some(proposed);
                Ok(self.login.domain.clone().unwrap_or_default())
            }
            Prompt::Password | Prompt::Choice => match &self.login.password {
                Some(Secret(password)) if !self.password_given => {
                    self.password_given = true;
                    Ok(password.clone())
                }
                _ => Err(self.stop()),
            },
        }
    }

    fn stop(&self) -> MountStop {
        MountStop::Login(LoginAsk {
            refused: self.login.password.is_some(),
            ..self.ask.clone()
        })
    }

    fn choice(&self, lines: &[&str]) -> Result<String, MountStop> {
        let choices: Vec<String> = lines
            .iter()
            .filter_map(|line| choice_of(line))
            .map(str::to_owned)
            .collect();
        let text: Vec<&str> = lines.iter().copied().filter(|line| choice_of(line).is_none()).collect();
        let message = text.join("\n");
        match self.login.agreed.iter().find(|agreed| agreed.question == message) {
            Some(agreed) => Ok((agreed.choice + 1).to_string()),
            None => Err(MountStop::Question { message, choices }),
        }
    }
}

fn write_line(input: &mut ChildStdin, answer: &str) {
    // an address or a name with a line end would answer the next prompt too
    let line = answer.lines().next().unwrap_or_default();
    // a closed input means that gio ended, which its status tells better
    let _ = writeln!(input, "{line}").and_then(|()| input.flush());
}

/// The output of `gio` in the pieces it comes in: a prompt has no line end to wait for.
fn pieces(mut output: impl Read + Send + 'static) -> Receiver<Vec<u8>> {
    let (sender, receiver) = channel();
    std::thread::spawn(move || {
        let mut buffer = [0; 1024];
        while let Ok(read @ 1..) = output.read(&mut buffer) {
            let Some(piece) = buffer.get(..read) else { return };
            if sender.send(piece.to_vec()).is_err() {
                return;
            }
        }
    });
    receiver
}

fn talk(mut command: Command, uri: &str, login: &Login, limit: Duration, give_up: &GiveUp) -> Result<(), MountStop> {
    command.arg("mount");
    if login.anonymous {
        command.arg("-a");
    }
    let deadline = Instant::now() + limit;
    let mut child = Running(
        command
            .arg(uri)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| DeviceError::from_gio_start(&e))?,
    );
    let errors = gio::read_all(child.0.stderr.take());
    let (Some(mut input), Some(output)) = (child.0.stdin.take(), child.0.stdout.take()) else {
        return Err(DeviceError::GioMissing.into());
    };
    let output = pieces(output);
    let mut talk = Talk {
        login,
        ask: LoginAsk::default(),
        user_given: false,
        password_given: false,
    };
    let mut heard = Vec::new();
    loop {
        if give_up.is_raised() {
            return Err(MountStop::GivenUp);
        }
        let left = deadline.saturating_duration_since(Instant::now());
        match output.recv_timeout(left.min(GIVE_UP_POLL)) {
            Ok(piece) => heard.extend(piece),
            Err(RecvTimeoutError::Timeout) if left > GIVE_UP_POLL => continue,
            Err(RecvTimeoutError::Timeout) => return Err(DeviceError::TimedOut.into()),
            Err(RecvTimeoutError::Disconnected) => break,
        }
        let text = String::from_utf8_lossy(&heard);
        let (said, line) = text.rsplit_once('\n').unwrap_or(("", &text));
        if let Some((prompt, proposed)) = Prompt::parse(line) {
            let answer = talk.answer(prompt, proposed, said)?;
            write_line(&mut input, &answer);
            heard.clear();
        }
    }
    drop(input);
    let status = child.0.wait().map_err(|e| DeviceError::from_gio_start(&e))?;
    if status.success() {
        return Ok(());
    }
    let errors = errors.join().unwrap_or_default();
    match DeviceError::from_gio(&String::from_utf8_lossy(&errors), uri) {
        DeviceError::AlreadyMounted => Ok(()),
        e => Err(e.into()),
    }
}

/// Mounts `uri`, which must not hold a password: the arguments of a program are open to every user of the machine.
pub fn mount(uri: &str, login: &Login, give_up: &GiveUp) -> Result<(), MountStop> {
    if crate::mock::is_mock() {
        return Err(DeviceError::Other(tr("MOCK mode: remote locations are disabled").to_owned()).into());
    }
    match talk(gio::command(), uri, login, gio::SERVER_LIMIT, give_up) {
        // refused as nobody: without that wish the server says what it wants to know
        Err(MountStop::Failed(e)) if login.anonymous && !e.is_about_connection() => {
            let named = Login {
                anonymous: false,
                ..login.clone()
            };
            talk(gio::command(), uri, &named, gio::SERVER_LIMIT, give_up)
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: Duration = Duration::from_secs(60);

    /// A `gio` that runs `script`; `ask PROMPT` prints a prompt and reads the answer into `$answer`.
    fn fake(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.args([
            "-c",
            &format!("ask() {{ printf '%s' \"$1\"; IFS= read -r answer; }}\n{script}"),
            "gio",
        ]);
        command
    }

    const SMB: &str = r#"
        case "$*" in *secret*) echo "gio: $3: the password is among the arguments" >&2; exit 2;; esac
        while true; do
            printf 'Enter user and password for\nshare on nas:\n'
            ask 'User [rafal]: '; user=$answer
            ask 'Domain [WORKGROUP]: '; domain=$answer
            ask 'Warning! Password will be echoedPassword: '; echo
            [ "$user/$domain/$answer" = "me//secret" ] && exit 0
        done"#;

    fn password(user: &str, word: &str) -> Login {
        Login {
            user: Some(user.to_owned()),
            password: Some(Secret(word.to_owned())),
            ..Login::default()
        }
    }

    #[test]
    fn a_server_that_wants_a_login_says_what_it_asks_for() {
        let asked = talk(
            fake(SMB),
            "smb://nas/share",
            &Login::default(),
            LIMIT,
            &GiveUp::default(),
        );
        let wanted = LoginAsk {
            message: "Enter user and password for\nshare on nas:".to_owned(),
            user: Some("rafal".to_owned()),
            domain: Some("WORKGROUP".to_owned()),
            refused: false,
        };
        assert_eq!(asked, Err(MountStop::Login(wanted.clone())));
        let wrong = talk(
            fake(SMB),
            "smb://nas/share",
            &password("me", "guess"),
            LIMIT,
            &GiveUp::default(),
        );
        assert_eq!(
            wrong,
            Err(MountStop::Login(LoginAsk {
                refused: true,
                ..wanted
            }))
        );
        let right = talk(
            fake(SMB),
            "smb://nas/share",
            &password("me", "secret"),
            LIMIT,
            &GiveUp::default(),
        );
        assert_eq!(
            right,
            Ok(()),
            "each prompt gets its own answer, and the password goes to the input"
        );
    }

    #[test]
    fn the_password_is_no_answer_to_the_question_about_a_host_key() {
        const SSH: &str = r"
            printf 'Identity Verification Failed\nThe identity sent is abc.\n[1] Log In Anyway\n[2] Cancel Login\n'
            ask 'Choice: '
            [ $answer = 1 ] || { echo refused >&2; exit 2; }
            printf 'Enter password for me\n'
            ask 'Password: '
            [ $answer = secret ]";
        let mut login = password("me", "secret");
        let question = "Identity Verification Failed\nThe identity sent is abc.";
        assert_eq!(
            talk(fake(SSH), "sftp://me@box/", &login, LIMIT, &GiveUp::default()),
            Err(MountStop::Question {
                message: question.to_owned(),
                choices: vec!["Log In Anyway".to_owned(), "Cancel Login".to_owned()]
            })
        );
        login.agreed.push(Agreed {
            question: "The identity sent is xyz.".to_owned(),
            choice: 0,
        });
        assert!(
            talk(fake(SSH), "sftp://me@box/", &login, LIMIT, &GiveUp::default()).is_err(),
            "another key than the one agreed to"
        );
        login.agreed.push(Agreed {
            question: question.to_owned(),
            choice: 0,
        });
        assert_eq!(
            talk(fake(SSH), "sftp://me@box/", &login, LIMIT, &GiveUp::default()),
            Ok(())
        );
    }

    #[test]
    fn failures_keep_their_reason_and_silence_ends_at_the_limit() {
        let refused = fake("echo \"gio: $2: Connection refused\" >&2; exit 2");
        assert_eq!(
            talk(refused, "sftp://box/", &Login::default(), LIMIT, &GiveUp::default()),
            Err(DeviceError::ConnectionRefused.into())
        );
        let mounted = fake("echo \"gio: $2: Location is already mounted\" >&2; exit 2");
        assert_eq!(
            talk(mounted, "sftp://box/", &Login::default(), LIMIT, &GiveUp::default()),
            Ok(())
        );
        assert_eq!(
            talk(
                fake("exec sleep 600"),
                "sftp://box/",
                &Login::default(),
                Duration::from_millis(200),
                &GiveUp::default()
            ),
            Err(DeviceError::TimedOut.into())
        );
    }

    #[test]
    fn giving_up_ends_the_wait_for_a_silent_server() {
        let give_up = GiveUp::default();
        let raised = give_up.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            raised.raise();
        });
        let started = Instant::now();
        let silent = fake("exec sleep 600");
        assert_eq!(
            talk(silent, "sftp://box/", &Login::default(), LIMIT, &give_up),
            Err(MountStop::GivenUp)
        );
        assert!(started.elapsed() < LIMIT / 2);
    }

    #[test]
    fn a_password_does_not_show_in_logs() {
        assert!(!format!("{:?}", password("me", "secret")).contains("secret"));
    }
}
