//! polaroid-cards: fetching a card's link against a local HTTPS server, and
//! reading a page's tags (change `channels-tab-and-cards`).

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use client::cards::fetch::Fetcher;
use client::cards::page::{PageTags, is_complete, tags};
use client::cards::{CardDefaults, defaults, plain};
use client::media::encode::webp_size;
use protocol::cards::{
    CARD_FETCH_TIMEOUT, MAX_CARD_CAPTION_CHARS, MAX_CARD_PAGE_BYTES, MAX_CARD_PICTURE_BYTES,
    MAX_CARD_REDIRECTS, refused_card_address,
};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{RootCertStore, ServerConfig};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

use crate::support::Check;

#[derive(Clone)]
enum Answer {
    Page(Vec<u8>),
    Moved(String),
    Refused,
    /// A body with no length that never ends.
    Endless(Vec<u8>),
    /// Accepts the request and never answers.
    Silent,
}

/// An HTTPS server for `localhost` that answers by path and keeps the requests.
struct Site {
    port: u16,
    roots: RootCertStore,
    answers: Arc<Mutex<HashMap<String, Answer>>>,
    requests: Arc<Mutex<Vec<String>>>,
    _task: tokio::task::JoinSet<()>,
}

impl Site {
    async fn start() -> Self {
        let key = rcgen::KeyPair::generate().check("a key");
        let cert = rcgen::CertificateParams::new(vec!["localhost".to_owned()])
            .check("the names")
            .self_signed(&key)
            .check("a certificate");
        let der: CertificateDer<'static> = cert.der().clone();
        let mut roots = RootCertStore::empty();
        roots.add(der.clone()).check("the root");
        let config =
            ServerConfig::builder_with_provider(rustls::crypto::ring::default_provider().into())
                .with_safe_default_protocol_versions()
                .check("versions")
                .with_no_client_auth()
                .with_single_cert(
                    vec![der],
                    PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
                )
                .check("the server's TLS");
        let acceptor = TlsAcceptor::from(Arc::new(config));
        let listener = TcpListener::bind("127.0.0.1:0").await.check("a port");
        let port = listener.local_addr().check("the address").port();
        let answers: Arc<Mutex<HashMap<String, Answer>>> = Arc::default();
        let requests: Arc<Mutex<Vec<String>>> = Arc::default();
        let mut task = tokio::task::JoinSet::new();
        let (served, seen) = (answers.clone(), requests.clone());
        task.spawn(async move {
            let mut open = tokio::task::JoinSet::new();
            while let Ok((tcp, _)) = listener.accept().await {
                let (acceptor, served, seen) = (acceptor.clone(), served.clone(), seen.clone());
                open.spawn(async move {
                    let Ok(mut stream) = acceptor.accept(tcp).await else {
                        return;
                    };
                    let mut request = Vec::new();
                    let mut chunk = [0u8; 4096];
                    while !request.ends_with(b"\r\n\r\n") {
                        match stream.read(&mut chunk).await {
                            Ok(n) if n > 0 => request.extend_from_slice(&chunk[..n]),
                            _ => return,
                        }
                    }
                    let request = String::from_utf8_lossy(&request).into_owned();
                    let path = request.split(' ').nth(1).unwrap_or_default().to_owned();
                    seen.lock().check("requests").push(request);
                    let answer = served.lock().check("answers").get(&path).cloned();
                    answer_with(&mut stream, answer.unwrap_or(Answer::Refused)).await;
                    let _ = stream.shutdown().await;
                });
            }
        });
        Self {
            port,
            roots,
            answers,
            requests,
            _task: task,
        }
    }

    fn url(&self, path: &str) -> String {
        format!("https://localhost:{}{path}", self.port)
    }

    fn serve(&self, path: &str, answer: Answer) -> &Self {
        self.answers
            .lock()
            .check("answers")
            .insert(path.to_owned(), answer);
        self
    }

    fn requests(&self) -> Vec<String> {
        self.requests.lock().check("requests").clone()
    }

    /// A fetcher that trusts this site and, unlike the app's, may reach this
    /// computer.
    fn fetcher(&self) -> Fetcher {
        Fetcher::with(self.roots.clone(), |address: IpAddr| {
            !address.is_loopback() && refused_card_address(address)
        })
        .check("a fetcher")
    }
}

async fn answer_with(stream: &mut (impl AsyncWriteExt + Unpin), answer: Answer) {
    let head = |status: &str, more: String| format!("HTTP/1.1 {status}\r\n{more}\r\n").into_bytes();
    let _ = match answer {
        Answer::Page(body) => {
            let _ = stream
                .write_all(&head(
                    "200 OK",
                    format!("content-length: {}\r\n", body.len()),
                ))
                .await;
            stream.write_all(&body).await
        }
        Answer::Moved(to) => {
            stream
                .write_all(&head(
                    "302 Found",
                    format!("location: {to}\r\ncontent-length: 0\r\n"),
                ))
                .await
        }
        Answer::Refused => {
            stream
                .write_all(&head("403 Forbidden", "content-length: 0\r\n".into()))
                .await
        }
        Answer::Endless(start) => {
            let _ = stream
                .write_all(&head("200 OK", "connection: close\r\n".into()))
                .await;
            let _ = stream.write_all(&start).await;
            while stream.write_all(&[b' '; 16 * 1024]).await.is_ok() {}
            Ok(())
        }
        Answer::Silent => {
            tokio::time::sleep(Duration::from_secs(600)).await;
            Ok(())
        }
    };
}

fn song_page(picture: &str) -> Vec<u8> {
    format!(
        r#"<html><head><meta property="og:title" content="Night &amp; Day">
        <meta property="og:image" content="{picture}"></head></html>"#
    )
    .into_bytes()
}

fn picture() -> Vec<u8> {
    plain::picture("a cover").check("a picture").webp
}

// spec: polaroid-cards/the-link-fills-in-the-card
// spec: polaroid-cards/fetching-a-link-is-bounded
#[tokio::test]
async fn a_song_link_gives_its_title_and_picture() {
    let site = Site::start().await;
    site.serve("/s?id=1", Answer::Moved("/song".into()))
        .serve("/song", Answer::Page(song_page("/cover")))
        .serve("/cover", Answer::Page(picture()));
    let found = defaults(&site.fetcher(), &site.url("/s?id=1"), CARD_FETCH_TIMEOUT).await;
    assert_eq!(found.caption.as_deref(), Some("Night & Day"));
    assert_eq!(
        webp_size(&found.picture.check("the picture")),
        Some((512, 512))
    );
    let requests = site.requests();
    assert_eq!(requests.len(), 3);
    for request in requests {
        let mut names: Vec<_> = request
            .lines()
            .skip(1)
            .filter_map(|line| line.split_once(':'))
            .map(|(name, _)| name.to_ascii_lowercase())
            .collect();
        names.sort();
        assert_eq!(names, ["accept", "accept-encoding", "host", "user-agent"]);
        assert!(!request.to_ascii_lowercase().contains("vyajena"));
    }
}

// spec: polaroid-cards/the-link-fills-in-the-card
#[tokio::test]
async fn a_site_that_gives_nothing_leaves_the_card_empty() {
    let site = Site::start().await;
    site.serve("/plain", Answer::Page(b"<html>hello</html>".to_vec()))
        .serve("/no-cover", Answer::Page(song_page("/gone")))
        .serve("/not-a-picture", Answer::Page(song_page("/plain")));
    let fetcher = site.fetcher();
    for path in ["/refused", "/plain"] {
        assert_eq!(
            defaults(&fetcher, &site.url(path), CARD_FETCH_TIMEOUT).await,
            CardDefaults::default(),
            "{path}"
        );
    }
    for path in ["/no-cover", "/not-a-picture"] {
        let found = defaults(&fetcher, &site.url(path), CARD_FETCH_TIMEOUT).await;
        assert_eq!(found.caption.as_deref(), Some("Night & Day"), "{path}");
        assert_eq!(found.picture, None, "{path}");
    }
}

// spec: polaroid-cards/fetching-a-link-is-bounded
#[tokio::test]
async fn a_link_cannot_reach_a_private_address() {
    let site = Site::start().await;
    site.serve("/song", Answer::Page(song_page("/cover")))
        .serve("/router", Answer::Moved("https://192.168.1.1/".into()))
        .serve("/mapped", Answer::Moved("https://0x0a000001/".into()))
        .serve("/http", Answer::Moved("http://example.com/".into()));
    let fetcher = site.fetcher();
    for path in ["/router", "/mapped", "/http"] {
        let url = site.url(path).parse().check("a url");
        assert_eq!(fetcher.get(url, 1024, |_| false).await, None, "{path}");
    }
    // The app's own fetcher refuses this computer, by name and by address.
    let strict = Fetcher::with(site.roots.clone(), refused_card_address).check("a fetcher");
    let before = site.requests().len();
    for url in [
        site.url("/song"),
        format!("https://127.0.0.1:{}/song", site.port),
    ] {
        let url = url.parse().check("a url");
        assert_eq!(strict.get(url, 1024, |_| false).await, None);
    }
    assert_eq!(site.requests().len(), before);
}

// spec: polaroid-cards/fetching-a-link-is-bounded
#[tokio::test]
async fn an_untrusted_certificate_is_refused() {
    let site = Site::start().await;
    site.serve("/song", Answer::Page(song_page("/cover")));
    let other = Fetcher::with(RootCertStore::empty(), |_| false).check("a fetcher");
    let url = site.url("/song").parse().check("a url");
    assert_eq!(other.get(url, 1024, |_| false).await, None);
    assert!(site.requests().is_empty());
}

// spec: polaroid-cards/fetching-a-link-is-bounded
#[tokio::test]
async fn redirects_stop_after_the_limit() {
    let site = Site::start().await;
    for hop in 0..=MAX_CARD_REDIRECTS {
        site.serve(&format!("/{hop}"), Answer::Moved(format!("/{}", hop + 1)));
    }
    site.serve(
        &format!("/{}", MAX_CARD_REDIRECTS + 1),
        Answer::Page(b"here".to_vec()),
    );
    let fetcher = site.fetcher();
    let get = |path: &str| {
        let url = site.url(path).parse().check("a url");
        fetcher.get(url, 1024, |_| false)
    };
    assert_eq!(get("/0").await, None);
    assert_eq!(get("/1").await.check("a body").body, b"here");
}

// spec: polaroid-cards/fetching-a-link-is-bounded
#[tokio::test]
async fn a_body_is_read_up_to_its_limit() {
    let site = Site::start().await;
    let titled = b"<meta property=og:title content=Song>".to_vec();
    site.serve("/endless", Answer::Endless(Vec::new()))
        .serve("/titled", Answer::Endless(titled))
        .serve("/song", Answer::Endless(song_page("/huge")))
        .serve("/huge", Answer::Endless(picture()));
    let fetcher = site.fetcher();
    assert_eq!(
        defaults(&fetcher, &site.url("/endless"), CARD_FETCH_TIMEOUT).await,
        CardDefaults::default()
    );
    assert_eq!(
        defaults(&fetcher, &site.url("/titled"), CARD_FETCH_TIMEOUT)
            .await
            .caption
            .as_deref(),
        Some("Song")
    );
    let found = defaults(&fetcher, &site.url("/song"), CARD_FETCH_TIMEOUT).await;
    assert_eq!(found.caption.as_deref(), Some("Night & Day"));
    assert_eq!(found.picture, None, "over MAX_CARD_PICTURE_BYTES");
    let url = site.url("/endless").parse().check("a url");
    let page = fetcher.get(url, MAX_CARD_PAGE_BYTES, |_| false).await;
    let page = page.check("a body");
    assert_eq!((page.body.len(), page.cut), (MAX_CARD_PAGE_BYTES, true));
    const { assert!(MAX_CARD_PICTURE_BYTES > MAX_CARD_PAGE_BYTES) };
}

// spec: polaroid-cards/fetching-a-link-is-bounded
#[tokio::test]
async fn a_silent_site_is_given_up_on() {
    let site = Site::start().await;
    site.serve("/silent", Answer::Silent)
        .serve("/song", Answer::Page(song_page("/silent")));
    let limit = Duration::from_millis(500);
    let fetcher = site.fetcher();
    assert_eq!(
        defaults(&fetcher, &site.url("/silent"), limit).await,
        CardDefaults::default()
    );
    let found = defaults(&fetcher, &site.url("/song"), limit).await;
    assert_eq!(found.caption.as_deref(), Some("Night & Day"));
    assert_eq!(found.picture, None);
    assert_eq!(CARD_FETCH_TIMEOUT, Duration::from_secs(10));
}

fn tags_of(page: &str) -> (Option<String>, Option<String>) {
    let PageTags { title, picture } = tags(page.as_bytes());
    (title, picture)
}

// spec: polaroid-cards/the-link-fills-in-the-card
#[test]
fn a_page_names_its_title_and_picture() {
    let some = |title: &str, picture: &str| (Some(title.to_owned()), Some(picture.to_owned()));
    assert_eq!(
        tags_of(
            r#"<title>Site</title><META content='https://i.test/a?b=1&amp;c=2' PROPERTY="og:image"/>
               <meta property="og:title" content="It&#39;s &quot;fine&quot;
                 &#x1F3B5;">"#
        ),
        some("It's \"fine\" 🎵", "https://i.test/a?b=1&c=2")
    );
    assert_eq!(
        tags_of(
            r#"<meta name="twitter:title" content="T"><meta name=twitter:image content=/p.jpg>"#
        ),
        some("T", "/p.jpg")
    );
    assert_eq!(
        tags_of("<head><title>\n Only a title </title></head>"),
        (Some("Only a title".into()), None)
    );
    assert_eq!(
        tags_of("<meta property='og:title' content='A & B &unknown; &#0;x'>").0,
        Some("A & B &unknown; x".into())
    );
}

// spec: polaroid-cards/the-link-fills-in-the-card
#[test]
fn text_that_is_not_a_tag_is_not_read() {
    for page in [
        "",
        "<",
        "<meta",
        "<meta property=\"og:title\" content=\"cut off",
        "<!-- <meta property='og:title' content='no'> -->",
        "<script>'<meta property=\"og:title\" content=\"no\">'</script>",
        "<metadata property='og:title' content='no'>",
        "<meta property='og:title' content='  '>",
        "<meta property='og:title'>",
        "<meta = = ===>",
        "<title>never closed",
    ] {
        assert_eq!(tags_of(page), (None, None), "{page}");
    }
    assert_eq!(
        tags(b"<meta property='og:title' content='\xE9t\xE9'>").title,
        None,
        "not UTF-8"
    );
}

// spec: polaroid-cards/the-link-fills-in-the-card
#[test]
fn a_long_title_is_cut_to_a_caption() {
    let page = format!("<title>{}</title>", "പാട്ട് ".repeat(40));
    let title = tags_of(&page).0.check("a title");
    assert!(title.chars().count() <= MAX_CARD_CAPTION_CHARS);
    assert!(title.ends_with('…'));
}

// spec: polaroid-cards/fetching-a-link-is-bounded
#[test]
fn reading_stops_once_title_and_picture_are_there() {
    let page = song_page("/cover");
    assert!(is_complete(&page));
    assert!(!is_complete(&page[..page.len() / 2]));
    assert!(!is_complete(b"<title>Site</title>"));
}
