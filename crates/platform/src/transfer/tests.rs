use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::SeqCst},
    },
};

use rustls::{
    ServerConfig, ServerConnection, StreamOwned, SupportedProtocolVersion,
    crypto::{SupportedKxGroup, aws_lc_rs},
    pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer},
    version::{TLS12, TLS13},
};

use super::*;

/// Made for these tests, for `localhost`; nothing else trusts it.
const CERTIFICATE: &[u8] = include_bytes!("../../tests/fixtures/tls/certificate.der");
const KEY: &[u8] = include_bytes!("../../tests/fixtures/tls/key.der");
const LONG: Duration = Duration::from_secs(20);

const HYBRID: &dyn SupportedKxGroup = aws_lc_rs::kx_group::X25519MLKEM768;
const X25519: &dyn SupportedKxGroup = aws_lc_rs::kx_group::X25519;
const P256: &dyn SupportedKxGroup = aws_lc_rs::kx_group::SECP256R1;

/// A server on this computer, and how many requests it read.
struct Server {
    port: u16,
    asked: Arc<AtomicUsize>,
    /// TLS connections begun.
    opened: Arc<AtomicUsize>,
}

impl Server {
    /// Answers on each connection, for as long as it lasts: to `/echo` with what was sent, to `/long` with 2000 bytes, to
    /// `/slow` with a byte now and then, to `/moved` with a redirection, to `/cut` with half an answer.
    fn start(groups: &[&'static dyn SupportedKxGroup], versions: &[&'static SupportedProtocolVersion]) -> Server {
        let mut provider = aws_lc_rs::default_provider();
        provider.kx_groups = groups.to_vec();
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(KEY.to_vec()));
        let config = ServerConfig::builder_with_provider(Arc::new(provider))
            .with_protocol_versions(versions)
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![CertificateDer::from(CERTIFICATE.to_vec())], key)
            .unwrap();
        let config = Arc::new(config);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (asked, opened) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let counts = (asked.clone(), opened.clone());
        thread::spawn(move || {
            for stream in listener.incoming() {
                let (config, asked) = (config.clone(), counts.0.clone());
                counts.1.fetch_add(1, SeqCst);
                thread::spawn(move || {
                    let conn = ServerConnection::new(config).unwrap();
                    let mut stream = BufReader::new(StreamOwned::new(conn, stream.unwrap()));
                    while answer(&mut stream, &asked).is_some() {}
                });
            }
        });
        Server { port, asked, opened }
    }

    fn url(&self, path: &str) -> String {
        format!("https://localhost:{}{path}", self.port)
    }
}

fn answer(stream: &mut BufReader<StreamOwned<ServerConnection, TcpStream>>, asked: &AtomicUsize) -> Option<()> {
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        if stream.read_line(&mut head).ok()? == 0 {
            return None;
        }
    }
    asked.fetch_add(1, SeqCst);
    let length = head.to_lowercase().lines().find_map(|l| l.strip_prefix("content-length: ")?.parse().ok());
    let mut body = vec![0; length.unwrap_or(0)];
    stream.read_exact(&mut body).ok()?;
    let out = stream.get_mut();
    let (status, extra, body) = match head.split(' ').nth(1)? {
        "/echo" => ("200 OK", "", [head.as_bytes(), &body].concat()),
        "/long" => ("200 OK", "", vec![b'a'; 2000]),
        "/moved" => ("307 Temporary Redirect", "Location: /echo\r\n", Vec::new()),
        "/cut" => {
            out.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nhalf").ok()?;
            return None;
        }
        "/slow" => {
            out.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000000\r\n\r\n").ok()?;
            loop {
                out.write_all(b"a").ok()?;
                thread::sleep(Duration::from_millis(2));
            }
        }
        _ => ("404 Not Found", "", b"no".to_vec()),
    };
    write!(out, "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{extra}\r\n", body.len()).ok()?;
    out.write_all(&body).ok()
}

fn client(policy: Policy) -> Client {
    Client::trusting(policy, CERTIFICATE).unwrap()
}

fn get(url: String) -> Request {
    Request { method: Method::Get, url, headers: Vec::new(), body: Vec::new(), timeout: LONG, max: 1 << 20 }
}

#[test]
fn the_key_is_agreed_by_x25519mlkem768_even_when_classical_is_allowed() {
    // The server prefers the classical group: what counts is that both have the better one.
    let server = Server::start(&[HYBRID, X25519, P256], &[&TLS13, &TLS12]);
    for policy in [Policy::PostQuantum, Policy::AllowClassical] {
        let client = client(policy);
        // The second one on the connection of the first.
        for _ in 0..2 {
            let answer = client.send(get(server.url("/echo"))).unwrap();
            assert_eq!((answer.status, answer.exchange), (200, Some(Exchange::PostQuantum)), "{policy:?}");
        }
    }
    assert_eq!(server.opened.load(SeqCst), 2, "one connection for each client");
}

#[test]
fn a_classical_server_is_refused_before_anything_is_asked_of_it() {
    for versions in [&[&TLS13][..], &[&TLS13, &TLS12], &[&TLS12]] {
        let server = Server::start(&[X25519, P256], versions);
        let answer = client(Policy::PostQuantum).send(get(server.url("/echo")));
        assert_eq!(answer, Err(Failure::Classical), "{versions:?}");
        assert_eq!(server.asked.load(SeqCst), 0);
    }
}

#[test]
fn a_classical_server_is_used_when_the_user_allows_it_and_the_answer_says_so() {
    let server = Server::start(&[X25519], &[&TLS13]);
    let answer = client(Policy::AllowClassical).send(get(server.url("/echo"))).unwrap();
    assert_eq!((answer.status, answer.exchange), (200, Some(Exchange::Classical)));
    // TLS 1.2 is not for sale.
    let old = Server::start(&[X25519], &[&TLS12]);
    let answer = client(Policy::AllowClassical).send(get(old.url("/echo")));
    assert!(matches!(answer, Err(Failure::Other(_))), "{answer:?}");
}

/// A mistake in the address must not send the user to the setting that lowers the protection.
#[test]
fn a_server_that_refuses_every_handshake_is_not_called_classical() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("https://localhost:{}/", listener.local_addr().unwrap().port());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut head = [0; 5];
            stream.read_exact(&mut head).unwrap();
            let mut hello = vec![0; usize::from(u16::from_be_bytes([head[3], head[4]]))];
            stream.read_exact(&mut hello).unwrap();
            // An alert, fatal, handshake_failure: what a shared host answers to a name it does not know.
            stream.write_all(&[21, 3, 3, 0, 2, 2, 40]).unwrap();
        }
    });
    let answer = client(Policy::PostQuantum).send(get(url));
    assert!(matches!(answer, Err(Failure::Other(_))), "{answer:?}");
}

#[test]
fn a_certificate_nobody_vouches_for_is_refused() {
    let server = Server::start(&[HYBRID], &[&TLS13]);
    // The system does not know the certificate of the tests.
    let Ok(client) = Client::new(Policy::PostQuantum) else { return eprintln!("no list of certificates: skipped") };
    let answer = client.send(get(server.url("/echo")));
    assert!(matches!(answer, Err(Failure::Other(_))), "{answer:?}");
    assert_eq!(server.asked.load(SeqCst), 0);
}

#[test]
fn a_body_goes_up_whole_and_comes_back() {
    let server = Server::start(&[HYBRID], &[&TLS13]);
    let client = client(Policy::PostQuantum);
    let body: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
    let headers = vec![("if-none-match".into(), "*".into())];
    let put = |body: Vec<u8>| Request {
        method: Method::Put,
        headers: headers.clone(),
        body,
        max: 4 << 20,
        ..get(server.url("/echo"))
    };
    let answer = client.send(put(body.clone())).unwrap();
    let head = String::from_utf8_lossy(&answer.body[..answer.body.len() - body.len()]).to_lowercase();
    assert!(
        answer.body.ends_with(&body) && head.starts_with("put /echo ") && head.contains("if-none-match: *\r\n"),
        "{head}"
    );
    let empty = String::from_utf8(client.send(put(Vec::new())).unwrap().body).unwrap().to_lowercase();
    assert!(empty.contains("content-length: 0\r\n"), "{empty}");
    let gone = client.send(Request { method: Method::Delete, ..get(server.url("/echo")) }).unwrap();
    assert!(gone.body.starts_with(b"DELETE /echo "));
    assert_eq!(client.send(Request { method: Method::Delete, ..get(server.url("/none")) }).unwrap().status, 404);
}

#[test]
fn a_redirection_is_an_answer_and_is_not_followed() {
    let server = Server::start(&[HYBRID], &[&TLS13]);
    let answer = client(Policy::PostQuantum).send(get(server.url("/moved"))).unwrap();
    assert_eq!((answer.status, server.asked.load(SeqCst)), (307, 1));
}

#[test]
fn a_body_over_the_limit_or_cut_short_is_not_an_answer() {
    let server = Server::start(&[HYBRID], &[&TLS13]);
    let client = client(Policy::PostQuantum);
    let ask = |path, max| client.send(Request { max, ..get(server.url(path)) });
    assert_eq!(ask("/long", 2000).unwrap().body.len(), 2000);
    assert_eq!(ask("/long", 1999), Err(Failure::TooLarge));
    assert!(matches!(ask("/cut", 2000), Err(Failure::Offline(_))));
}

#[test]
fn a_slow_or_silent_server_is_left_when_the_time_is_over() {
    let server = Server::start(&[HYBRID], &[&TLS13]);
    // It takes the connection, and never answers the handshake.
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let silent = format!("https://localhost:{}/", silent.local_addr().unwrap().port());
    let start = Instant::now();
    for url in [server.url("/slow"), silent] {
        let answer = client(Policy::PostQuantum).send(Request { timeout: Duration::from_millis(400), ..get(url) });
        assert!(matches!(answer, Err(Failure::Timeout)), "{answer:?}");
    }
    assert!(start.elapsed() < Duration::from_secs(5));
}

/// A large file on a slow line has all the time it needs, and a line that died is not waited for that long.
#[test]
fn a_dead_line_is_told_from_a_slow_one() {
    let server = Server::start(&[HYBRID], &[&TLS13]);
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let silent = format!("https://localhost:{}/", silent.local_addr().unwrap().port());
    let client = client(Policy::PostQuantum);
    let start = Instant::now();
    let answer = client.send_within(get(silent), Duration::from_millis(300));
    assert!(matches!(answer, Err(Failure::Timeout)) && start.elapsed() < LONG, "{answer:?}");
    // It sends a byte now and then: only the whole time ends it.
    let (start, all) = (Instant::now(), Duration::from_secs(2));
    let answer = client.send_within(Request { timeout: all, ..get(server.url("/slow")) }, Duration::from_millis(700));
    assert!(matches!(answer, Err(Failure::Timeout)) && start.elapsed() >= all, "{answer:?}");
}

#[test]
fn only_this_computer_may_answer_without_tls_and_no_message_repeats_the_address() {
    let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let client = client(Policy::AllowClassical);
    for url in
        ["http://192.0.2.1/?secret", "ftp://127.0.0.1/?secret", "https://?secret", "https://a b/?secret", "secret"]
    {
        let Err(Failure::Other(why)) = client.send(get(url.into())) else { panic!("{url}") };
        assert!(!why.contains("secret"), "{why}");
    }
    let Err(Failure::Offline(why)) = client.send(get(format!("http://{free}/?secret"))) else { panic!() };
    assert!(!why.contains("secret"), "{why}");
}
