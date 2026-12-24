//! A mail server that knows just enough IMAP for the source to be tested against, and that can
//! be told to misbehave.

// Each suite uses some of it.
#![allow(dead_code)]

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard};

use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::rustls::pki_types::PrivatePkcs8KeyDer;
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::TlsAcceptor;

pub const USER: &str = "an@example.com";
pub const PASSWORD: &str = "correct \"horse\" \\ battery";

#[derive(Debug, Clone)]
pub struct Message {
    pub uid: u32,
    pub raw: Vec<u8>,
    pub received: String,
    pub is_read: bool,
}

#[derive(Debug, Clone)]
pub struct Folder {
    /// As it goes over the wire.
    pub name: String,
    pub validity: u32,
    pub messages: Vec<Message>,
}

#[derive(Default)]
pub struct Mail {
    pub folders: Vec<Folder>,
    pub commands: Vec<String>,
    pub no_move: bool,
    pub refuse_moves: bool,
    /// How often the connection breaks in the middle of these messages.
    pub breaks: Vec<(u32, usize)>,
    /// Hang up on everybody who connects.
    pub is_down: bool,
    /// Answers to these messages are not IMAP.
    pub garbled: HashSet<u32>,
    pub connections: usize,
}

impl Mail {
    pub fn folder(&mut self, name: &str) -> &mut Folder {
        let found = self.folders.iter_mut().find(|f| f.name == name);
        found.unwrap_or_else(|| panic!("no folder {name}"))
    }

    pub fn count(&self, command: &str) -> usize {
        self.commands.iter().filter(|c| c.contains(command)).count()
    }

    fn breaks_at(&mut self, uid: u32) -> bool {
        match self
            .breaks
            .iter_mut()
            .find(|(at, times)| *at == uid && *times > 0)
        {
            Some((_, times)) => {
                *times -= 1;
                true
            }
            None => false,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Security {
    Tls,
    StartTls,
    None,
}

pub struct ImapServer {
    pub port: u16,
    /// Signed the certificate of the server.
    pub ca_pem: String,
    mail: Arc<Mutex<Mail>>,
}

impl ImapServer {
    /// An empty INBOX on a port of its own.
    pub async fn start(security: Security) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let mail = Arc::new(Mutex::new(Mail::default()));
        let (ca_pem, acceptor) = certificates("localhost");
        let server = Self { port, ca_pem, mail };
        server.add_folder("INBOX");
        let mail = server.mail.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(serve(stream, security, acceptor.clone(), mail.clone()));
            }
        });
        server
    }

    pub fn mail(&self) -> MutexGuard<'_, Mail> {
        self.mail.lock().unwrap()
    }

    pub fn add_folder(&self, name: &str) {
        self.mail().folders.push(Folder {
            name: name.into(),
            validity: 1,
            messages: Vec::new(),
        });
    }

    /// Puts a message that came in `days` ago into a folder and returns its UID.
    pub fn deliver(&self, folder: &str, raw: impl AsRef<[u8]>, days: i64) -> u32 {
        let received = chrono::Utc::now() - chrono::Duration::days(days);
        let mut mail = self.mail();
        let folder = mail.folder(folder);
        let uid = folder.messages.iter().map(|m| m.uid).max().unwrap_or(0) + 1;
        folder.messages.push(Message {
            uid,
            raw: raw.as_ref().to_vec(),
            received: received.format("%d-%b-%Y %H:%M:%S +0000").to_string(),
            is_read: false,
        });
        uid
    }
}

fn certificates(name: &str) -> (String, TlsAcceptor) {
    let ca_key = rcgen::KeyPair::generate().unwrap();
    let mut ca = rcgen::CertificateParams::new(Vec::new()).unwrap();
    ca.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    let ca_pem = ca.self_signed(&ca_key).unwrap().pem();
    let issuer = rcgen::Issuer::new(ca, ca_key);
    let key = rcgen::KeyPair::generate().unwrap();
    let own = rcgen::CertificateParams::new(vec![name.to_string()]).unwrap();
    let own = own.signed_by(&key, &issuer).unwrap();
    let provider = tokio_rustls::rustls::crypto::aws_lc_rs::default_provider();
    let config = ServerConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![own.der().clone()],
            PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
        )
        .unwrap();
    (ca_pem, TlsAcceptor::from(Arc::new(config)))
}

async fn serve(
    stream: TcpStream,
    security: Security,
    acceptor: TlsAcceptor,
    mail: Arc<Mutex<Mail>>,
) {
    let is_down = {
        let mut mail = mail.lock().unwrap();
        mail.connections += 1;
        mail.is_down
    };
    if is_down {
        return;
    }
    let session = Session {
        mail,
        folder: None,
        is_writable: false,
    };
    match security {
        Security::None => {
            session.talk(stream, false, true).await;
        }
        Security::Tls => {
            if let Ok(stream) = acceptor.accept(stream).await {
                session.talk(stream, false, true).await;
            }
        }
        Security::StartTls => {
            if let Some((session, stream)) = session.talk(stream, true, true).await {
                if let Ok(stream) = acceptor.accept(stream).await {
                    session.talk(stream, false, false).await;
                }
            }
        }
    }
}

enum Next {
    Answer(Vec<u8>),
    /// Send this and hang up.
    HangUp(Vec<u8>),
    StartTls,
}

struct Session {
    mail: Arc<Mutex<Mail>>,
    folder: Option<String>,
    is_writable: bool,
}

impl Session {
    /// Returns the stream when the client asked for STARTTLS.
    async fn talk<S: AsyncRead + AsyncWrite + Unpin>(
        mut self,
        stream: S,
        offers_tls: bool,
        greets: bool,
    ) -> Option<(Self, S)> {
        let mut stream = BufReader::new(stream);
        if greets {
            stream.write_all(b"* OK ready\r\n").await.ok()?;
        }
        loop {
            let mut line = String::new();
            if stream.read_line(&mut line).await.ok()? == 0 {
                return None;
            }
            let (tag, command) = line.trim_end().split_once(' ')?;
            let next = if command.starts_with("STARTTLS") && !offers_tls {
                Next::Answer(format!("{tag} BAD unknown command\r\n").into_bytes())
            } else {
                self.answer(tag, command)
            };
            match next {
                Next::Answer(bytes) => {
                    stream.write_all(&bytes).await.ok()?;
                    stream.flush().await.ok()?;
                }
                Next::HangUp(bytes) => {
                    let _ = stream.write_all(&bytes).await;
                    let _ = stream.shutdown().await;
                    return None;
                }
                Next::StartTls => {
                    let answer = format!("{tag} OK begin\r\n");
                    stream.write_all(answer.as_bytes()).await.ok()?;
                    stream.flush().await.ok()?;
                    return Some((self, stream.into_inner()));
                }
            }
        }
    }

    fn answer(&mut self, tag: &str, command: &str) -> Next {
        let mail = self.mail.clone();
        let mut mail = mail.lock().unwrap();
        // The password stays out, so that a test can print the commands.
        let is_login = command.starts_with("LOGIN ");
        mail.commands
            .push(if is_login { "LOGIN" } else { command }.to_string());
        let ok = |text: &str| Next::Answer(format!("{text}{tag} OK done\r\n").into_bytes());
        let no = |why: &str| Next::Answer(format!("{tag} NO {why}\r\n").into_bytes());
        let words = words_of(command);
        let word = |at: usize| words.get(at).map(String::as_str).unwrap_or_default();
        match (word(0), word(1)) {
            ("STARTTLS", _) => Next::StartTls,
            ("LOGIN", user) if user == USER && word(2) == PASSWORD => ok(""),
            ("LOGIN", _) => no("[AUTHENTICATIONFAILED] Authentication failed."),
            ("CAPABILITY", _) if mail.no_move => ok("* CAPABILITY IMAP4rev1\r\n"),
            ("CAPABILITY", _) => ok("* CAPABILITY IMAP4rev1 MOVE\r\n"),
            ("LIST", _) => {
                let mut names = String::from("* LIST (\\Noselect) \"/\" \"Archive\"\r\n");
                for folder in &mail.folders {
                    names += &format!("* LIST () \"/\" \"{}\"\r\n", folder.name);
                }
                ok(&names)
            }
            (opening @ ("SELECT" | "EXAMINE"), name) => {
                let Some(folder) = mail.folders.iter().find(|f| f.name == name) else {
                    return no("[NONEXISTENT] no such mailbox");
                };
                self.folder = Some(name.to_string());
                self.is_writable = opening == "SELECT";
                ok(&format!(
                    "* {} EXISTS\r\n* OK [UIDVALIDITY {}] valid\r\n",
                    folder.messages.len(),
                    folder.validity
                ))
            }
            ("LOGOUT", _) => Next::HangUp(format!("* BYE bye\r\n{tag} OK\r\n").into_bytes()),
            ("UID", "SEARCH") => {
                let found = self.search(&mut mail, &words[2..]);
                ok(&format!("* SEARCH{found}\r\n"))
            }
            ("UID", "FETCH") => self.fetch(&mut mail, tag, word(2), command),
            ("UID", "STORE") if self.is_writable => {
                let uids = uids_of(word(2));
                for message in &mut self.opened(&mut mail).messages {
                    message.is_read |= uids.contains(&message.uid);
                }
                ok("")
            }
            ("UID", "MOVE" | "COPY") if self.is_writable => {
                if mail.refuse_moves || !mail.folders.iter().any(|f| f.name == word(3)) {
                    return no("[TRYCREATE] no such mailbox");
                }
                self.transfer(&mut mail, word(1) == "MOVE", &uids_of(word(2)), word(3));
                ok("")
            }
            _ => Next::Answer(format!("{tag} BAD unknown command\r\n").into_bytes()),
        }
    }

    fn opened<'a>(&self, mail: &'a mut Mail) -> &'a mut Folder {
        mail.folder(self.folder.as_deref().expect("a folder is selected"))
    }

    fn search(&self, mail: &mut Mail, criteria: &[String]) -> String {
        let day = |text: &str| chrono::NaiveDate::parse_from_str(text, "%d-%b-%Y").unwrap();
        let matches = |message: &Message| match criteria[0].as_str() {
            "ALL" => true,
            "UID" => uids_of(&criteria[1]).contains(&message.uid),
            "SINCE" => day(message.received.split(' ').next().unwrap()) >= day(&criteria[1]),
            other => panic!("unexpected search {other}"),
        };
        let messages = &self.opened(mail).messages;
        let found = messages.iter().filter(|m| matches(m));
        found.map(|m| format!(" {}", m.uid)).collect()
    }

    fn fetch(&self, mail: &mut Mail, tag: &str, uids: &str, command: &str) -> Next {
        let uids = uids_of(uids);
        let wanted: Vec<Message> = {
            let messages = &self.opened(mail).messages;
            messages
                .iter()
                .filter(|m| uids.contains(&m.uid))
                .cloned()
                .collect()
        };
        let whole = command.contains("BODY.PEEK[]");
        assert!(whole || command.contains("BODY.PEEK[HEADER"), "{command}");
        let mut answer = b"* 1 FETCH (FLAGS (\\Seen) UID 999999)\r\n".to_vec();
        for (at, message) in wanted.iter().enumerate() {
            let Message {
                uid, raw, received, ..
            } = message;
            if mail.garbled.contains(uid) {
                return Next::Answer(format!("* what {{is}} this\r\n{tag} OK\r\n").into_bytes());
            }
            let (section, body) = if whole {
                ("BODY[]".to_string(), raw.clone())
            } else {
                (
                    "BODY[HEADER.FIELDS (FROM SUBJECT)]".to_string(),
                    header_of(raw),
                )
            };
            answer.extend(
                format!(
                    "* {} FETCH (UID {uid} RFC822.SIZE {} INTERNALDATE \"{received}\" {section} {{{}}}\r\n",
                    at + 1,
                    raw.len(),
                    body.len()
                )
                .into_bytes(),
            );
            if whole && mail.breaks_at(*uid) {
                answer.extend_from_slice(&body[..body.len() / 2]);
                return Next::HangUp(answer);
            }
            answer.extend(body);
            answer.extend_from_slice(b")\r\n");
        }
        answer.extend(format!("{tag} OK done\r\n").into_bytes());
        Next::Answer(answer)
    }

    fn transfer(&self, mail: &mut Mail, is_move: bool, uids: &[u32], target: &str) {
        let source = self.opened(mail);
        let taken: Vec<Message> = {
            let chosen = source.messages.iter().filter(|m| uids.contains(&m.uid));
            chosen.cloned().collect()
        };
        if is_move {
            source.messages.retain(|m| !uids.contains(&m.uid));
        }
        let target = mail.folder(target);
        for mut message in taken {
            message.uid = target.messages.iter().map(|m| m.uid).max().unwrap_or(0) + 1;
            target.messages.push(message);
        }
    }
}

fn header_of(raw: &[u8]) -> Vec<u8> {
    let end = raw.windows(4).position(|w| w == b"\r\n\r\n");
    raw[..end.map_or(raw.len(), |end| end + 4)].to_vec()
}

fn uids_of(set: &str) -> Vec<u32> {
    set.split(',').map(|uid| uid.parse().unwrap()).collect()
}

/// Splits a command at its spaces, reading `"quoted \"words\""`.
fn words_of(command: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut in_quotes = false;
    let mut chars = command.chars();
    while let Some(c) = chars.next() {
        let word = words.last_mut().unwrap();
        match c {
            '"' => in_quotes = !in_quotes,
            '\\' if in_quotes => word.extend(chars.next()),
            ' ' if !in_quotes => words.push(String::new()),
            c => word.push(c),
        }
    }
    words
}
