//! The connection to a mail server: destination checks, time limits and encryption.

use std::fmt::Debug;
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::time::{Instant, Sleep};
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::rustls::{crypto, ClientConfig, RootCertStore};
use tokio_rustls::TlsConnector;
use tracing::warn;

use super::error::{EmailError, EmailResult};
use crate::models::EmailSourceConfig;
use crate::utils::outbound;

#[derive(Debug, Clone, Copy)]
pub struct TimeLimits {
    /// For the connection to be made, and again for the greeting of the server.
    pub connect: Duration,
    /// For the server to send or accept anything at all; a large message may take longer.
    pub silence: Duration,
}

impl TimeLimits {
    /// For somebody who waits for the answer.
    pub const IMPATIENT: Self = Self {
        connect: Duration::from_secs(10),
        silence: Duration::from_secs(20),
    };
}

impl Default for TimeLimits {
    fn default() -> Self {
        Self {
            connect: Duration::from_secs(20),
            silence: Duration::from_secs(60),
        }
    }
}

pub trait MailStream: AsyncRead + AsyncWrite + Unpin + Send + Debug {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send + Debug> MailStream for T {}

pub type BoxedStream = Box<dyn MailStream>;

/// The mail server as the URL the destination checks take; `None` when its address is not a
/// plain host name or IP address.
pub fn outbound_url(config: &EmailSourceConfig) -> Option<String> {
    let host = url::Host::parse(config.host.trim()).ok()?;
    (config.port != 0).then(|| format!("https://{host}:{}/", config.port))
}

/// The server as it is looked up and named in its certificate: a domain in ASCII letters, an IP
/// address without brackets.
pub fn server_name(config: &EmailSourceConfig) -> EmailResult<String> {
    match url::Host::parse(config.host.trim()) {
        Ok(url::Host::Domain(domain)) => Ok(domain),
        Ok(url::Host::Ipv4(ip)) => Ok(ip.to_string()),
        Ok(url::Host::Ipv6(ip)) => Ok(ip.to_string()),
        Err(_) => Err(EmailError::Unreachable),
    }
}

pub async fn connect(host: &str, port: u16, limits: TimeLimits) -> EmailResult<BoxedStream> {
    let connecting = outbound::connect_permitted(host, port);
    let stream = tokio::time::timeout(limits.connect, connecting)
        .await
        .map_err(|_| EmailError::Timeout)?
        .map_err(|error| match error.kind() {
            io::ErrorKind::PermissionDenied => EmailError::AddressNotAllowed,
            io::ErrorKind::TimedOut => EmailError::Timeout,
            _ => EmailError::Unreachable,
        })?;
    Ok(Box::new(ImpatientStream::new(stream, limits.silence)))
}

/// Encrypts the connection. The certificate has to be signed by somebody the operating system
/// trusts (or `SSL_CERT_FILE`, when it is set) and to name `host`.
pub async fn encrypt(
    stream: BoxedStream,
    host: &str,
    limits: TimeLimits,
) -> EmailResult<BoxedStream> {
    let name = ServerName::try_from(host.to_string()).map_err(|_| EmailError::Unreachable)?;
    let connector = TlsConnector::from(Arc::new(client_config()?));
    let stream =
        connector
            .connect(name, stream)
            .await
            .map_err(|error| match EmailError::from(error) {
                error @ (EmailError::Certificate(_) | EmailError::Timeout) => error,
                _ => EmailError::Tls,
            })?;
    Ok(Box::new(ImpatientStream::new(stream, limits.silence)))
}

fn client_config() -> EmailResult<ClientConfig> {
    let mut trusted = RootCertStore::empty();
    let found = rustls_native_certs::load_native_certs();
    for error in &found.errors {
        warn!("A trusted certificate could not be read: {error}");
    }
    trusted.add_parsable_certificates(found.certs);
    let provider = Arc::new(crypto::aws_lc_rs::default_provider());
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|_| EmailError::Tls)?
        .with_root_certificates(trusted)
        .with_no_client_auth();
    Ok(config)
}

/// A stream that fails once the other side has neither sent nor accepted anything for a while,
/// and when it hangs up: the IMAP client takes the end of the stream for the end of an answer.
#[derive(Debug)]
struct ImpatientStream<S> {
    inner: S,
    silence: Duration,
    limit: Pin<Box<Sleep>>,
    is_waiting: bool,
}

impl<S> ImpatientStream<S> {
    fn new(inner: S, silence: Duration) -> Self {
        Self {
            inner,
            silence,
            limit: Box::pin(tokio::time::sleep(silence)),
            is_waiting: false,
        }
    }

    fn or_time_out<T>(
        &mut self,
        result: Poll<io::Result<T>>,
        cx: &mut Context<'_>,
    ) -> Poll<io::Result<T>> {
        if result.is_ready() {
            self.is_waiting = false;
            return result;
        }
        if !self.is_waiting {
            self.is_waiting = true;
            self.limit.as_mut().reset(Instant::now() + self.silence);
        }
        self.limit
            .as_mut()
            .poll(cx)
            .map(|()| Err(io::ErrorKind::TimedOut.into()))
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for ImpatientStream<S> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let before = buf.filled().len();
        let result = Pin::new(&mut this.inner).poll_read(cx, buf);
        if matches!(result, Poll::Ready(Ok(()))) && buf.filled().len() == before {
            return Poll::Ready(Err(io::ErrorKind::UnexpectedEof.into()));
        }
        this.or_time_out(result, cx)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for ImpatientStream<S> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        let result = Pin::new(&mut this.inner).poll_write(cx, buf);
        this.or_time_out(result, cx)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let result = Pin::new(&mut this.inner).poll_flush(cx);
        this.or_time_out(result, cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let result = Pin::new(&mut this.inner).poll_shutdown(cx);
        this.or_time_out(result, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test(start_paused = true)]
    async fn only_silence_runs_out() {
        let (ours, mut theirs) = tokio::io::duplex(64);
        let mut stream = ImpatientStream::new(ours, Duration::from_secs(10));
        tokio::spawn(async move {
            for _ in 0..5 {
                tokio::time::sleep(Duration::from_secs(8)).await;
                theirs.write_all(b"x").await.unwrap();
            }
            std::future::pending::<()>().await;
        });
        for _ in 0..5 {
            assert_eq!(stream.read_u8().await.unwrap(), b'x');
        }
        let error = stream.read_u8().await.unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }

    #[test]
    fn the_server_is_a_host_and_nothing_else() {
        let url = |host: &str| {
            outbound_url(&EmailSourceConfig {
                host: host.into(),
                ..Default::default()
            })
        };
        assert_eq!(
            url(" imap.example.com ").unwrap(),
            "https://imap.example.com:993/"
        );
        assert_eq!(url("[fd12::1]").unwrap(), "https://[fd12::1]:993/");
        for wrong in [
            "",
            "https://imap.example.com",
            "imap.example.com:993",
            "a b",
            "a/b",
            "a@b",
        ] {
            assert_eq!(url(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn the_server_is_named_as_dns_does() {
        for (host, name) in [
            (" IMAP.example.com ", "imap.example.com"),
            ("thư.example.com", "xn--th-e0a.example.com"),
            ("[fd12::1]", "fd12::1"),
            ("192.168.1.5", "192.168.1.5"),
        ] {
            let config = EmailSourceConfig {
                host: host.into(),
                ..Default::default()
            };
            assert_eq!(server_name(&config).unwrap(), name);
        }
    }

    #[tokio::test]
    async fn hanging_up_is_an_error() {
        let (ours, theirs) = tokio::io::duplex(64);
        drop(theirs);
        let mut stream = ImpatientStream::new(ours, Duration::from_secs(10));
        let error = stream.read(&mut [0; 8]).await.unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
    }
}
