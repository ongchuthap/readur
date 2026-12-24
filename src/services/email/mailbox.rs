//! What a source needs of an IMAP server. Reading leaves no trace: messages are fetched with
//! `BODY.PEEK`, and a folder that is only read is opened with `EXAMINE`.

use async_imap::types::{Fetch, NameAttribute};
use async_imap::{Client, Session};
use chrono::{DateTime, NaiveDate, Utc};
use futures::TryStreamExt;

use super::connection::{self, BoxedStream, TimeLimits};
use super::error::{EmailError, EmailResult};
use super::folders;
use super::message::{self, MessageInfo};
use crate::models::{EmailEncryption, EmailSourceConfig};

const HEAD_FIELDS: &str = "(UID RFC822.SIZE INTERNALDATE \
    BODY.PEEK[HEADER.FIELDS (FROM SUBJECT DATE MESSAGE-ID CONTENT-TYPE)])";

/// A message before it is downloaded.
#[derive(Debug, Clone)]
pub struct MessageHead {
    pub uid: u32,
    pub size: u64,
    /// When the server received it.
    pub received_at: Option<DateTime<Utc>>,
    pub info: MessageInfo,
}

pub struct Mailbox {
    session: Session<BoxedStream>,
    can_move: bool,
}

impl Mailbox {
    /// Connects and signs in.
    pub async fn open(
        config: &EmailSourceConfig,
        password: &str,
        limits: TimeLimits,
    ) -> EmailResult<Self> {
        let host = &connection::server_name(config)?;
        let mut stream = connection::connect(host, config.port, limits).await?;
        if config.encryption == EmailEncryption::Tls {
            stream = connection::encrypt(stream, host, limits).await?;
        }
        let mut client = Client::new(stream);
        // On the port for the other kind of encryption both sides wait for each other to begin.
        tokio::time::timeout(limits.connect, greeting(&mut client))
            .await
            .map_err(|_| EmailError::Timeout)??;
        if config.encryption == EmailEncryption::StartTls {
            client
                .run_command_and_check_ok("STARTTLS", None)
                .await
                .map_err(|error| match EmailError::from(error) {
                    EmailError::Refused => EmailError::NoStartTls,
                    other => other,
                })?;
            // Whatever came in the clear after the answer is dropped with the old client.
            let stream = connection::encrypt(client.into_inner(), host, limits).await?;
            client = Client::new(stream);
        }
        let mut session = client
            .login(config.username.trim(), password)
            .await
            .map_err(|(error, _)| EmailError::of_login(host, error))?;
        let can_move = session.capabilities().await?.has_str("MOVE");
        Ok(Self { session, can_move })
    }

    /// The folders that can hold messages: INBOX, then the others by name.
    pub async fn folders(&mut self) -> EmailResult<Vec<String>> {
        let names: Vec<_> = self
            .session
            .list(Some(""), Some("\"*\""))
            .await?
            .try_collect()
            .await?;
        let mut folders: Vec<String> = names
            .iter()
            .filter(|name| !name.attributes().contains(&NameAttribute::NoSelect))
            .map(|name| folders::decoded(name.name()))
            .collect();
        folders.sort_by_key(|name| (!name.eq_ignore_ascii_case("INBOX"), name.to_lowercase()));
        Ok(folders)
    }

    /// Opens a folder and returns its UIDVALIDITY: the UIDs of its messages mean something only
    /// together with it.
    pub async fn select(&mut self, folder: &str, read_only: bool) -> EmailResult<u32> {
        let name = folders::encoded(folder);
        let opened = if read_only {
            self.session.examine(&name).await
        } else {
            self.session.select(&name).await
        };
        match opened {
            Ok(mailbox) => Ok(mailbox.uid_validity.unwrap_or(0)),
            Err(error) => Err(match EmailError::from(error) {
                EmailError::Refused => EmailError::FolderMissing(folder.to_string()),
                other => other,
            }),
        }
    }

    /// The messages received on `day` or later, or all of them, newest first.
    pub async fn uids_since(&mut self, day: Option<NaiveDate>) -> EmailResult<Vec<u32>> {
        let query = match day {
            Some(day) => format!("SINCE {}", day.format("%-d-%b-%Y")),
            None => "ALL".to_string(),
        };
        let mut uids: Vec<u32> = self.session.uid_search(query).await?.into_iter().collect();
        uids.sort_unstable_by(|a, b| b.cmp(a));
        Ok(uids)
    }

    /// Which of these messages are still in the folder.
    pub async fn present(&mut self, uids: &[u32]) -> EmailResult<Vec<u32>> {
        let query = format!("UID {}", uid_set(uids));
        Ok(self.session.uid_search(query).await?.into_iter().collect())
    }

    /// Size and headers of these messages. One that is gone or that the server cannot read is
    /// missing from the answer.
    pub async fn heads(&mut self, uids: &[u32]) -> EmailResult<Vec<MessageHead>> {
        let fetched = self.fetch(uids, HEAD_FIELDS).await?;
        let mut heads: Vec<MessageHead> = fetched
            .iter()
            .filter_map(|fetch| {
                Some(MessageHead {
                    uid: fetch.uid?,
                    size: u64::from(fetch.size?),
                    received_at: fetch.internal_date().map(|date| date.to_utc()),
                    info: message::read_info(fetch.header()?),
                })
            })
            .collect();
        heads.sort_unstable_by_key(|head| std::cmp::Reverse(head.uid));
        Ok(heads)
    }

    /// The whole message, or `None` when it is no longer there.
    pub async fn message(&mut self, uid: u32) -> EmailResult<Option<Vec<u8>>> {
        let fetched = self.fetch(&[uid], "(UID BODY.PEEK[])").await?;
        if let Some(body) = fetched.iter().find_map(|fetch| fetch.body()) {
            return Ok(Some(body.to_vec()));
        }
        // A refused FETCH looks the same as one for a message that was moved meanwhile.
        if self.present(&[uid]).await?.is_empty() {
            Ok(None)
        } else {
            Err(EmailError::Refused)
        }
    }

    pub async fn mark_read(&mut self, uid: u32) -> EmailResult<()> {
        self.command(&format!("UID STORE {uid} +FLAGS.SILENT (\\Seen)"))
            .await
    }

    /// Moves a message. A server without `MOVE` gets a copy in the other folder and the original
    /// marked as read, because taking it away would mean deleting it.
    pub async fn move_to(&mut self, uid: u32, folder: &str) -> EmailResult<()> {
        let name = folders::encoded(folder);
        let done = if self.can_move {
            self.session.uid_mv(uid.to_string(), &name).await
        } else {
            self.session.uid_copy(uid.to_string(), &name).await
        };
        done.map_err(|error| match EmailError::from(error) {
            EmailError::Refused => EmailError::FolderMissing(folder.to_string()),
            other => other,
        })?;
        if self.can_move {
            Ok(())
        } else {
            self.mark_read(uid).await
        }
    }

    pub async fn close(mut self) {
        let goodbye = self.session.logout();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(5), goodbye).await;
    }

    async fn command(&mut self, command: &str) -> EmailResult<()> {
        Ok(self.session.run_command_and_check_ok(command).await?)
    }

    /// Only answers about the messages asked for: a server may tell of others in between.
    async fn fetch(&mut self, uids: &[u32], what: &str) -> EmailResult<Vec<Fetch>> {
        let fetched: Vec<Fetch> = self
            .session
            .uid_fetch(uid_set(uids), what)
            .await?
            .try_collect()
            .await?;
        Ok(fetched
            .into_iter()
            .filter(|fetch| fetch.uid.is_some_and(|uid| uids.contains(&uid)))
            .collect())
    }
}

fn is_goodbye(answer: &async_imap::imap_proto::Response<'_>) -> bool {
    use async_imap::imap_proto::{Response, Status};
    matches!(
        answer,
        Response::Data {
            status: Status::Bye,
            ..
        }
    )
}

async fn greeting(client: &mut Client<BoxedStream>) -> EmailResult<()> {
    let answer = client.read_response().await?.ok_or(EmailError::Dropped)?;
    if is_goodbye(answer.parsed()) {
        return Err(EmailError::Refused);
    }
    Ok(())
}

fn uid_set(uids: &[u32]) -> String {
    let uids: Vec<String> = uids.iter().map(u32::to_string).collect();
    uids.join(",")
}
