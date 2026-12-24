//! What can go wrong with a mail server, said so that it helps. Answers of the server are never
//! repeated: they may quote the mail or, for a refused sign-in, the command that was sent.

use std::io;

use tokio_rustls::rustls::{CertificateError, Error as TlsError};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EmailError {
    #[error("The mail server could not be reached. Check the address and the port")]
    Unreachable,
    #[error("The server address is not allowed")]
    AddressNotAllowed,
    #[error("The mail server did not answer in time (timed out). Check the port and the kind of encryption")]
    Timeout,
    #[error("The certificate of the mail server is not trusted: {0}")]
    Certificate(&'static str),
    #[error("The encrypted connection (TLS) could not be set up. Check the port and the kind of encryption")]
    Tls,
    #[error("The mail server does not offer STARTTLS on this port")]
    NoStartTls,
    #[error("Authentication failed: the mail server refused the user name or the password. If two-step sign-in is on, use an app password")]
    WrongPassword,
    #[error("Authentication failed: this mail provider wants an app password instead of your own password")]
    AppPassword,
    #[error(
        "Authentication failed: this mail provider no longer lets programs sign in with a password"
    )]
    PasswordsOff,
    #[error("Authentication failed: the mail server only accepts a password over an encrypted connection. Choose TLS or STARTTLS")]
    NeedsEncryption,
    #[error("The folder '{0}' was not found in the mailbox")]
    FolderMissing(String),
    #[error("The connection to the mail server broke off")]
    Dropped,
    #[error("The answer of the mail server could not be read")]
    Unreadable,
    #[error("The mail server refused the request")]
    Refused,
}

pub type EmailResult<T> = Result<T, EmailError>;

/// Providers that take nothing but app passwords from mail programs.
const APP_PASSWORD_HOSTS: [&str; 9] = [
    "gmail.com",
    "googlemail.com",
    "mail.me.com",
    "icloud.com",
    "mail.yahoo.com",
    "aol.com",
    "fastmail.com",
    "yahoodns.net",
    "mail.yahoo.co.jp",
];

/// Microsoft's servers accept only OAuth.
const NO_PASSWORD_HOSTS: [&str; 3] = ["office365.com", "outlook.com", "hotmail.com"];

fn is_host_of(host: &str, domains: &[&str]) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    domains.iter().any(|domain| {
        host.strip_suffix(domain)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    })
}

impl EmailError {
    /// A name for the error that does not change with its wording.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unreachable => "unreachable",
            Self::AddressNotAllowed => "address_not_allowed",
            Self::Timeout => "timeout",
            Self::Certificate(_) => "certificate",
            Self::Tls => "tls",
            Self::NoStartTls => "no_starttls",
            Self::WrongPassword => "wrong_password",
            Self::AppPassword => "app_password",
            Self::PasswordsOff => "passwords_off",
            Self::NeedsEncryption => "needs_encryption",
            Self::FolderMissing(_) => "folder_missing",
            Self::Dropped => "dropped",
            Self::Unreadable => "unreadable",
            Self::Refused => "refused",
        }
    }

    /// The connection cannot be used any more after this.
    pub fn ends_connection(&self) -> bool {
        matches!(
            self,
            Self::Timeout | Self::Dropped | Self::Unreadable | Self::Tls
        )
    }

    /// Why a sign-in failed, from what the server said and whose server it is.
    pub fn of_login(host: &str, error: async_imap::error::Error) -> Self {
        let said = match &error {
            async_imap::error::Error::No(said) | async_imap::error::Error::Bad(said) => {
                said.to_ascii_lowercase()
            }
            async_imap::error::Error::Validate(_) => return Self::WrongPassword,
            _ => return error.into(),
        };
        let says = |words: &[&str]| words.iter().any(|word| said.contains(word));
        if says(&[
            "privacyrequired",
            "plaintext auth",
            "logindisabled",
            "login disabled",
            "login is disabled",
        ]) {
            Self::NeedsEncryption
        } else if says(&["unavailable", "too many", "limit", "inuse"]) {
            Self::Refused
        } else if says(&["basicauth", "basic auth"]) || is_host_of(host, &NO_PASSWORD_HOSTS) {
            Self::PasswordsOff
        } else if says(&["application-specific", "app password", "app-specific"])
            || is_host_of(host, &APP_PASSWORD_HOSTS)
        {
            Self::AppPassword
        } else {
            Self::WrongPassword
        }
    }

    fn of_certificate(error: &CertificateError) -> Self {
        Self::Certificate(match error {
            CertificateError::Expired | CertificateError::ExpiredContext { .. } => "it has expired",
            CertificateError::NotValidYet | CertificateError::NotValidYetContext { .. } => {
                "it is not valid yet"
            }
            CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. } => {
                "it belongs to another address"
            }
            CertificateError::Revoked => "it was revoked",
            _ => "nobody this server trusts has signed it",
        })
    }
}

impl From<io::Error> for EmailError {
    fn from(error: io::Error) -> Self {
        match error.get_ref().and_then(|inner| inner.downcast_ref()) {
            Some(TlsError::InvalidCertificate(reason)) => return Self::of_certificate(reason),
            Some(_) => return Self::Tls,
            None => {}
        }
        match error.kind() {
            io::ErrorKind::TimedOut => Self::Timeout,
            // What the client makes of an answer it does not understand.
            io::ErrorKind::Other | io::ErrorKind::InvalidData => Self::Unreadable,
            _ => Self::Dropped,
        }
    }
}

impl From<async_imap::error::Error> for EmailError {
    fn from(error: async_imap::error::Error) -> Self {
        use async_imap::error::Error;
        match error {
            Error::Io(error) => error.into(),
            Error::No(_) | Error::Bad(_) | Error::Validate(_) => Self::Refused,
            Error::ConnectionLost => Self::Dropped,
            _ => Self::Unreadable,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_imap::error::Error;

    fn login(host: &str, said: &str) -> EmailError {
        EmailError::of_login(host, Error::No(said.to_string()))
    }

    #[test]
    fn a_refused_sign_in_says_what_to_do() {
        let failed = "code: None, info: Some(\"[AUTHENTICATIONFAILED] Authentication failed.\")";
        assert_eq!(login("mail.example.com", failed), EmailError::WrongPassword);
        assert_eq!(login("imap.gmail.com", failed), EmailError::AppPassword);
        assert_eq!(login("imap.mail.me.com", failed), EmailError::AppPassword);
        assert_eq!(
            login("outlook.office365.com", "LOGIN failed."),
            EmailError::PasswordsOff
        );
        assert_eq!(login("notgmail.com", failed), EmailError::WrongPassword);
        assert_eq!(
            login("mail.example.com", "Application-specific password required"),
            EmailError::AppPassword
        );
        assert_eq!(
            login(
                "mail.example.com",
                "[PRIVACYREQUIRED] Plaintext authentication disallowed"
            ),
            EmailError::NeedsEncryption
        );
        assert_eq!(
            login("imap.gmail.com", "[UNAVAILABLE] Try later"),
            EmailError::Refused
        );
    }

    #[test]
    fn a_certificate_says_what_is_wrong_with_it() {
        let of = |reason: CertificateError| {
            EmailError::from(io::Error::new(
                io::ErrorKind::InvalidData,
                TlsError::InvalidCertificate(reason),
            ))
            .to_string()
        };
        assert!(of(CertificateError::Expired).contains("expired"));
        assert!(of(CertificateError::NotValidForName).contains("another address"));
        assert!(of(CertificateError::UnknownIssuer).contains("trusts"));
    }

    #[test]
    fn what_the_server_said_is_not_repeated() {
        let secret = "BAD: A1 LOGIN an hunter2";
        for error in [
            EmailError::from(Error::Bad(secret.into())),
            EmailError::of_login("mail.example.com", Error::Bad(secret.into())),
            EmailError::from(Error::Io(io::Error::other(secret))),
        ] {
            assert!(!format!("{error} {error:?}").contains("hunter2"));
        }
    }
}
