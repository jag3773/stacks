//! HTTPS requests for the library: metadata services, web pages and PDFs. Blocking: the app calls it off
//! the UI thread. The system decides which certificates are trusted, and `HTTPS_PROXY` is respected.

use std::{
    fmt,
    io::{self, Read},
    sync::{
        Arc, LazyLock,
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

use logic::{lang::tr, net::is_nearby};
use ureq::{
    Agent, Body, Error,
    http::{self, Uri},
    tls::{RootCerts, TlsConfig},
};
use url::Url;

const MAX_REDIRECTS: usize = 5;

/// Whatever the server answered, an error status included.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    /// Decompressed.
    pub body: Vec<u8>,
    /// Where the redirects ended.
    pub url: String,
}

/// Why there is no answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The computer is offline, or the server cannot be reached.
    Offline(String),
    Timeout,
    /// The body is larger than the caller takes.
    TooLarge,
    Other(String),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::Timeout => f.write_str(tr("no answer in time", "pas de réponse à temps")),
            Failure::TooLarge => f.write_str(tr("the answer is too large", "la réponse est trop grande")),
            Failure::Offline(why) | Failure::Other(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for Failure {}

impl From<Error> for Failure {
    fn from(e: Error) -> Failure {
        use io::ErrorKind::*;
        let why = e.to_string();
        match e {
            Error::Timeout(_) => Failure::Timeout,
            Error::HostNotFound | Error::ConnectionFailed | Error::ConnectProxyFailed(_) => Failure::Offline(why),
            Error::Io(e) => match e.kind() {
                TimedOut | WouldBlock => Failure::Timeout,
                ConnectionRefused | HostUnreachable | NetworkUnreachable | NetworkDown | AddrNotAvailable => {
                    Failure::Offline(why)
                }
                // Without a network no name is found, and the standard library has no kind for it.
                _ if why.contains("failed to lookup address") => Failure::Offline(why),
                _ => Failure::Other(why),
            },
            _ => Failure::Other(why),
        }
    }
}

/// ring, as in the rest of the app. rustls would have aws-lc instead, for its post-quantum key exchange.
#[expect(deprecated, reason = "aws-lc is more C to build, under other licences")]
fn cryptography() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// One client for the whole app: it keeps its connections open from one request to the next.
static AGENT: LazyLock<Agent> = LazyLock::new(|| {
    let tls =
        TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).unversioned_rustls_crypto_provider(cryptography());
    let config = Agent::config_builder()
        .tls_config(tls.build())
        // A 404 is an answer.
        .http_status_as_error(false)
        // `get` follows them itself: it looks at where each one leads.
        .max_redirects(0)
        .user_agent("stacks");
    config.build().into()
});

/// A proxy cannot reach this computer's own addresses.
pub(crate) fn is_loopback(url: &str) -> bool {
    let uri = url.parse::<Uri>().ok();
    let host = uri.as_ref().and_then(Uri::host).unwrap_or_default().trim_matches(['[', ']']);
    host == "localhost" || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Asks for a web address, follows at most five redirects, and reads a body of `max_bytes` at most.
/// `timeout` is for everything together, from the name of the server to the last byte.
///
/// `ureq` measures each wait for the network, and forgives a late one: a server that sends a byte now and then would
/// hold it for hours. So it works on a thread of its own, and is left there when the time is over.
// ponytail: that thread ends with the next piece of the body, but crumbs of headers keep it until they are too long.
pub fn get(url: &str, headers: &[(String, String)], timeout: Duration, max_bytes: u64) -> Result<Response, Failure> {
    let (url, headers) = (url.to_string(), headers.to_vec());
    let (done, answer) = mpsc::channel();
    let work = move || done.send(follow(url, &headers, timeout, max_bytes)).ok();
    thread::Builder::new().spawn(work).map_err(|e| Failure::Other(e.to_string()))?;
    answer.recv_timeout(timeout).unwrap_or_else(|e| match e {
        RecvTimeoutError::Timeout => Err(Failure::Timeout),
        RecvTimeoutError::Disconnected => Err(Failure::Other("the network thread stopped".into())),
    })
}

fn follow(
    mut url: String,
    headers: &[(String, String)],
    timeout: Duration,
    max_bytes: u64,
) -> Result<Response, Failure> {
    let start = Instant::now();
    let left = || timeout.checked_sub(start.elapsed()).filter(|left| !left.is_zero()).ok_or(Failure::Timeout);
    for _ in 0..=MAX_REDIRECTS {
        let response = ask_once(&url, headers, left()?)?;
        let location = response.headers().get("location").filter(|_| response.status().is_redirection());
        let Some(location) = location else { return read(response, url, max_bytes, &left) };
        url = redirected(&url, &String::from_utf8_lossy(location.as_bytes()))?;
    }
    Err(Failure::Other(tr("too many redirects", "trop de redirections").into()))
}

/// The address is one of the web, not of this computer nor of its network.
// ponytail: as `is_nearby`, it does not know where a public name leads.
pub fn is_on_the_web(url: &str) -> bool {
    Url::parse(url).is_ok_and(|url| matches!(url.scheme(), "http" | "https") && !leads_nearby(&url))
}

fn leads_nearby(url: &Url) -> bool {
    url.host_str().is_some_and(is_nearby)
}

/// Where a redirect leads. A page of the web never sends to a file, nor to this computer or its network, where
/// another program would answer in its place.
fn redirected(from: &str, location: &str) -> Result<String, Failure> {
    let refused = |why: &str| Failure::Other(why.into());
    let bad = || refused(tr("a redirect to an invalid address", "une redirection vers une adresse non valide"));
    let from = Url::parse(from).map_err(|_| bad())?;
    let mut to = from.join(location).map_err(|_| bad())?;
    if !matches!(to.scheme(), "http" | "https") || (leads_nearby(&to) && !leads_nearby(&from)) {
        return Err(refused(tr("a redirect away from the web", "une redirection hors du web")));
    }
    to.set_fragment(None);
    Ok(to.into())
}

fn ask_once(url: &str, headers: &[(String, String)], timeout: Duration) -> Result<http::Response<Body>, Error> {
    let mut request = AGENT.get(url).config().timeout_global(Some(timeout));
    if is_loopback(url) {
        request = request.proxy(None);
    }
    headers.iter().fold(request.build(), |request, (name, value)| request.header(name, value)).call()
}

fn read(
    response: http::Response<Body>,
    url: String,
    max_bytes: u64,
    left: &dyn Fn() -> Result<Duration, Failure>,
) -> Result<Response, Failure> {
    let status = response.status().as_u16();
    let text = |value: &http::HeaderValue| String::from_utf8_lossy(value.as_bytes()).into_owned();
    let headers = response.headers().iter().map(|(name, value)| (name.to_string(), text(value))).collect();
    let mut body = Vec::new();
    // Counted once decompressed: a small file can unfold into gigabytes.
    let mut reader = response.into_body().into_reader().take(max_bytes.saturating_add(1));
    let mut piece = vec![0; 1 << 16];
    loop {
        match reader.read(&mut piece) {
            Ok(0) => break,
            Ok(n) => body.extend_from_slice(&piece[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(Error::from(e).into()),
        }
        left()?;
    }
    if body.len() as u64 > max_bytes { Err(Failure::TooLarge) } else { Ok(Response { status, headers, body, url }) }
}

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead, BufReader, Write},
        net::{TcpListener, ToSocketAddrs},
    };

    use super::*;

    const LONG: Duration = Duration::from_secs(20);

    /// A server on this computer that answers each request by its path, and gives its address. `None`
    /// keeps the client waiting.
    fn serve(answer: fn(path: &str, head: &str) -> Option<Vec<u8>>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                thread::spawn(move || {
                    let lines = BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok);
                    let head = lines.take_while(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
                    match answer(head.split(' ').nth(1).unwrap_or_default(), &head) {
                        // The client may leave before the end.
                        Some(bytes) => drop(stream.write_all(&bytes)),
                        None => thread::sleep(LONG),
                    }
                });
            }
        });
        address
    }

    fn reply(status: &str, headers: &str, body: &[u8]) -> Option<Vec<u8>> {
        let head = format!("HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\n{headers}\r\n", body.len());
        Some([head.as_bytes(), body].concat())
    }

    fn ask(url: &str, max_bytes: u64) -> Result<Response, Failure> {
        get(url, &[("Accept".into(), "text/x-test".into())], LONG, max_bytes)
    }

    #[test]
    fn an_answer_comes_with_its_status_headers_and_final_address() {
        let server = serve(|path, head| match path {
            "/start" => reply("302 Found", "Location: /end\r\n", b""),
            "/end" => reply("200 OK", "X-Kind: page\r\n", head.to_lowercase().as_bytes()),
            _ => reply("404 Not Found", "", b"no"),
        });
        let page = ask(&format!("{server}/start"), 1000).unwrap();
        assert_eq!((page.status, page.url), (200, format!("{server}/end")));
        assert!(page.headers.contains(&("x-kind".into(), "page".into())), "{:?}", page.headers);
        let sent = String::from_utf8(page.body).unwrap();
        assert!(sent.contains("accept: text/x-test") && sent.contains("user-agent: stacks"), "{sent}");
        let missing = ask(&format!("{server}/other"), 1000).unwrap();
        assert_eq!((missing.status, missing.body.as_slice()), (404, &b"no"[..]));
    }

    #[test]
    fn redirects_end_after_five_and_stay_on_the_web() {
        let server = serve(|path, _| match path {
            "/file" => reply("302 Found", "Location: file:///etc/passwd\r\n", b""),
            _ => reply("302 Found", "Location: /again\r\n", b""),
        });
        for path in ["/again", "/file"] {
            let answer = ask(&format!("{server}{path}"), 1000);
            assert!(matches!(answer, Err(Failure::Other(_))), "{answer:?}");
        }
    }

    /// No test can be a page of the web: what it may do is asked of `redirected`.
    #[test]
    fn a_page_of_the_web_never_sends_to_this_computer() {
        let web = "https://example.org/a/b?c";
        for (location, to) in [
            ("d", "https://example.org/a/d"),
            ("/d#part", "https://example.org/d"),
            ("//example.com/x", "https://example.com/x"),
            ("http://8.8.8.8/", "http://8.8.8.8/"),
        ] {
            assert_eq!(redirected(web, location).as_deref(), Ok(to), "{location}");
        }
        // `Url` reads the other ways to write an address: 2130706433 is 127.0.0.1.
        for location in [
            "http://127.0.0.1:631/",
            "http://2130706433/",
            "http://0x7f.1/",
            "http://[::1]/",
            "http://localhost/",
            "http://192.168.1.1/",
            "//169.254.169.254/latest",
            "file:///etc/passwd",
            "javascript:1",
            "http://",
        ] {
            assert!(redirected(web, location).is_err(), "{location}");
            assert!(!is_on_the_web(location), "{location}");
        }
        assert!(is_on_the_web(web) && is_on_the_web("http://8.8.8.8/"));
        // A library on the user's own network is free to.
        assert!(redirected("http://192.168.1.5/", "http://192.168.1.6/x").is_ok());
    }

    /// Data that never ends, in the headers or in the body, and a server that sends one byte at a time.
    #[test]
    fn a_server_without_end_is_left() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                thread::spawn(move || {
                    let mut line = String::new();
                    BufReader::new(stream.try_clone().unwrap()).read_line(&mut line).unwrap();
                    let (first, again, pause) = match line.split(' ').nth(1).unwrap() {
                        "/headers" => ("HTTP/1.1 200 OK\r\n", "X-More: again and again\r\n", 0),
                        // So quick that no single read of it is ever late.
                        "/slow" => ("HTTP/1.1 200 OK\r\n\r\n", "a", 1),
                        "/crumbs" => ("HTTP/1.1 200 OK\r\nX-Long: ", "a", 1),
                        _ => ("HTTP/1.1 200 OK\r\n\r\n", "again and again", 0),
                    };
                    let mut sent = stream.write_all(first.as_bytes());
                    while sent.is_ok() {
                        sent = stream.write_all(again.as_bytes());
                        thread::sleep(Duration::from_millis(pause));
                    }
                });
            }
        });
        let start = Instant::now();
        let ask = |path: &str, ms| get(&format!("{address}/{path}"), &[], Duration::from_millis(ms), 1 << 20);
        assert_eq!(ask("body", 20_000), Err(Failure::TooLarge));
        assert!(matches!(ask("headers", 20_000), Err(Failure::Other(_))));
        assert_eq!(ask("slow", 400), Err(Failure::Timeout));
        assert_eq!(ask("crumbs", 400), Err(Failure::Timeout));
        assert!(start.elapsed() < Duration::from_secs(40));
    }

    /// Five redirects that each take their time still end when the time is over.
    #[test]
    fn redirects_share_one_timeout() {
        let server = serve(|_, _| {
            thread::sleep(Duration::from_millis(150));
            reply("302 Found", "Location: /again\r\n", b"")
        });
        // Each has its own time, and there would be too many of them instead.
        assert_eq!(get(&server, &[], Duration::from_millis(400), 1000), Err(Failure::Timeout));
    }

    #[test]
    fn a_silent_or_stalled_server_is_a_timeout() {
        let server = serve(|path, _| match path {
            "/stalled" => Some(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nhalf".to_vec()),
            _ => None,
        });
        let start = Instant::now();
        assert_eq!(get(&server, &[], Duration::from_millis(300), 1000), Err(Failure::Timeout));
        assert!(start.elapsed() < Duration::from_secs(5));
        // Closed before the end: not a whole answer either.
        assert!(matches!(ask(&format!("{server}/stalled"), 1000), Err(Failure::Other(_))));
    }

    #[test]
    fn a_body_over_the_limit_is_refused_even_compressed() {
        let server = serve(|path, _| match path {
            "/gzip" => {
                let mut zip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
                zip.write_all(&vec![b'a'; 5 << 20]).unwrap();
                reply("200 OK", "Content-Encoding: gzip\r\n", &zip.finish().unwrap())
            }
            _ => reply("200 OK", "", &[b'a'; 2000]),
        });
        assert_eq!(ask(&server, 2000).unwrap().body.len(), 2000);
        assert_eq!(ask(&server, 1999), Err(Failure::TooLarge));
        assert_eq!(ask(&format!("{server}/gzip"), 1 << 20), Err(Failure::TooLarge));
        assert_eq!(ask(&format!("{server}/gzip"), 5 << 20).unwrap().body.len(), 5 << 20);
    }

    #[test]
    fn a_refused_connection_is_offline() {
        let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        let answer = ask(&format!("http://{free}/"), 1000);
        assert!(matches!(answer, Err(Failure::Offline(_))), "{answer:?}");
    }

    /// The first sign of a computer without a network. The name is too long to be asked to any server.
    #[test]
    fn a_name_that_is_not_found_is_offline() {
        let unknown = (format!("{}.invalid", "a".repeat(70)), 80).to_socket_addrs().unwrap_err();
        let failure = Failure::from(Error::Io(unknown));
        assert!(matches!(failure, Failure::Offline(_)), "{failure:?}");
    }

    #[test]
    fn a_bad_address_or_header_is_an_error() {
        for url in ["", "not a url", "ftp://127.0.0.1/", "http://"] {
            assert!(matches!(ask(url, 10), Err(Failure::Other(_))), "{url}");
        }
        let answer = get("http://127.0.0.1:9/", &[("bad name".into(), "x".into())], LONG, 10);
        assert!(matches!(answer, Err(Failure::Other(_))), "{answer:?}");
    }

    /// The certificates and the cryptography are set up: a server that does not speak TLS is an error.
    #[test]
    fn https_needs_a_tls_server() {
        let server = serve(|_, _| reply("200 OK", "", b"plain"));
        let answer = ask(&server.replace("http:", "https:"), 1000);
        assert!(answer.is_err(), "{answer:?}");
    }
}
