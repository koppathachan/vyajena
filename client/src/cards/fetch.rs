//! polaroid-cards: Fetching a link is bounded. One HTTPS GET at a time over a
//! connection of its own: public addresses only, certificates checked against
//! bundled roots, nothing sent that names the user, device or app, and no
//! address logged. It shares nothing with the pinned server connection
//! ([`crate::net`]).

use std::net::IpAddr;
use std::sync::Arc;

use http_body_util::{BodyExt, Empty};
use hyper::body::Bytes;
use hyper::client::conn::http1;
use hyper::header::{ACCEPT, ACCEPT_ENCODING, CONTENT_LENGTH, HOST, LOCATION, USER_AGENT};
use hyper::{Request, StatusCode};
use hyper_util::rt::TokioIo;
use protocol::cards::{MAX_CARD_REDIRECTS, refused_card_address};
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, RootCertStore};
use tokio::net::TcpStream;
use tokio::task::JoinSet;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use url::Url;

/// The one `User-Agent` every fetch sends; it names no app.
const GENERIC_USER_AGENT: &str = "Mozilla/5.0";

/// How much more of a body arrives before the reader checks again whether it
/// has enough.
const CHECK_EVERY: usize = 64 * 1024;

/// A fetched body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    /// Where it came from, after redirects.
    pub url: Url,
    /// Its bytes, at most the limit given.
    pub body: Vec<u8>,
    /// Whether the limit cut it short.
    pub cut: bool,
}

/// Fetches over HTTPS within the limits of a card's link.
#[derive(Clone)]
pub struct Fetcher {
    tls: TlsConnector,
    refused: fn(IpAddr) -> bool,
}

impl Fetcher {
    /// A fetcher that trusts the bundled public roots and refuses every address
    /// [`refused_card_address`] names. `None` if TLS cannot be set up.
    pub fn new() -> Option<Self> {
        let roots = RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        };
        Self::with(roots, refused_card_address)
    }

    /// A fetcher that trusts `roots` and refuses the addresses `refused` names.
    pub fn with(roots: RootCertStore, refused: fn(IpAddr) -> bool) -> Option<Self> {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let mut config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .ok()?
            .with_root_certificates(roots)
            .with_no_client_auth();
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Some(Self {
            tls: TlsConnector::from(Arc::new(config)),
            refused,
        })
    }

    /// GETs `url`, following at most [`MAX_CARD_REDIRECTS`] redirects, and reads
    /// at most `limit` bytes of its body, or until `enough` of what was read so
    /// far. `None` when anything on the way fails or is refused.
    pub async fn get(
        &self,
        mut url: Url,
        limit: usize,
        enough: impl Fn(&[u8]) -> bool,
    ) -> Option<Fetched> {
        for _ in 0..=MAX_CARD_REDIRECTS {
            match self.get_once(&url, limit, &enough).await? {
                Step::Moved(next) => url = next,
                Step::Body { body, cut } => return Some(Fetched { url, body, cut }),
            }
        }
        None
    }

    async fn get_once(
        &self,
        url: &Url,
        limit: usize,
        enough: &impl Fn(&[u8]) -> bool,
    ) -> Option<Step> {
        let stream = self.connect(url).await?;
        let (mut sender, connection) = http1::handshake(TokioIo::new(stream)).await.ok()?;
        // Dropping the set closes the connection, also when the caller gives up.
        let mut driver = JoinSet::new();
        driver.spawn(connection);
        let host = match url.port() {
            Some(port) => format!("{}:{port}", url.host_str()?),
            None => url.host_str()?.to_owned(),
        };
        let path = match url.query() {
            Some(query) => format!("{}?{query}", url.path()),
            None => url.path().to_owned(),
        };
        let request = Request::get(path)
            .header(HOST, host)
            .header(USER_AGENT, GENERIC_USER_AGENT)
            .header(ACCEPT, "*/*")
            .header(ACCEPT_ENCODING, "identity")
            .body(Empty::<Bytes>::new())
            .ok()?;
        let response = sender.send_request(request).await.ok()?;
        if response.status().is_redirection() {
            let location = response.headers().get(LOCATION)?.to_str().ok()?;
            return Some(Step::Moved(url.join(location).ok()?));
        }
        if response.status() != StatusCode::OK {
            return None;
        }
        let length = response
            .headers()
            .get(CONTENT_LENGTH)
            .and_then(|length| length.to_str().ok()?.parse::<usize>().ok());
        let mut incoming = response.into_body();
        let mut body = Vec::with_capacity(length.unwrap_or(0).min(limit));
        let mut checked = 0;
        while let Some(frame) = incoming.frame().await {
            let Ok(data) = frame.ok()?.into_data() else {
                continue;
            };
            let room = limit.saturating_sub(body.len());
            if data.len() > room {
                body.extend_from_slice(data.get(..room)?);
                return Some(Step::Body { body, cut: true });
            }
            body.extend_from_slice(&data);
            if checked == 0 || body.len() - checked >= CHECK_EVERY {
                checked = body.len();
                if enough(&body) {
                    break;
                }
            }
        }
        Some(Step::Body { body, cut: false })
    }

    /// A TLS connection to the host of `url`, which must be `https`, at an
    /// address that is not refused. The addresses are resolved once and the
    /// connection goes to one of those checked here, so a name cannot change
    /// its answer in between.
    async fn connect(&self, url: &Url) -> Option<TlsStream<TcpStream>> {
        if url.scheme() != "https" {
            return None;
        }
        let host = url.host_str()?;
        let port = url.port_or_known_default()?;
        let name = ServerName::try_from(host.to_owned()).ok()?;
        for address in tokio::net::lookup_host((host, port)).await.ok()? {
            if (self.refused)(address.ip()) {
                continue;
            }
            if let Ok(stream) = TcpStream::connect(address).await {
                return self.tls.connect(name, stream).await.ok();
            }
        }
        None
    }
}

enum Step {
    Moved(Url),
    Body { body: Vec<u8>, cut: bool },
}
