//! HTTPS requests for the library: metadata services, web pages and PDFs. Blocking: the app calls it off
//! the UI thread. The system decides which certificates are trusted, and `HTTPS_PROXY` is respected.

use std::{
    fmt,
    io::{self, Read},
    sync::{Arc, LazyLock},
    time::Duration,
};

use logic::lang::tr;
use ureq::{
    Agent, Error, ResponseExt,
    http::Uri,
    tls::{RootCerts, TlsConfig},
};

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
        .max_redirects(5)
        .user_agent("stacks");
    config.build().into()
});

/// A proxy cannot reach this computer's own addresses.
fn is_loopback(url: &str) -> bool {
    let uri = url.parse::<Uri>().ok();
    let host = uri.as_ref().and_then(Uri::host).unwrap_or_default().trim_matches(['[', ']']);
    host == "localhost" || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Asks for a web address, follows at most five redirects, and reads a body of `max_bytes` at most.
/// `timeout` is for everything together, from the name of the server to the last byte.
pub fn get(url: &str, headers: &[(String, String)], timeout: Duration, max_bytes: u64) -> Result<Response, Failure> {
    let mut request = AGENT.get(url).config().timeout_global(Some(timeout));
    if is_loopback(url) {
        request = request.proxy(None);
    }
    let request = headers.iter().fold(request.build(), |request, (name, value)| request.header(name, value));
    let response = request.call()?;
    let (status, url) = (response.status().as_u16(), response.get_uri().to_string());
    let text = |value: &ureq::http::HeaderValue| String::from_utf8_lossy(value.as_bytes()).into_owned();
    let headers = response.headers().iter().map(|(name, value)| (name.to_string(), text(value))).collect();
    let mut body = Vec::new();
    // Counted once decompressed: a small file can unfold into gigabytes.
    let mut reader = response.into_body().into_reader().take(max_bytes.saturating_add(1));
    reader.read_to_end(&mut body).map_err(Error::from)?;
    if body.len() as u64 > max_bytes { Err(Failure::TooLarge) } else { Ok(Response { status, headers, body, url }) }
}

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead, BufReader, Write},
        net::{TcpListener, ToSocketAddrs},
        thread,
        time::Instant,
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
