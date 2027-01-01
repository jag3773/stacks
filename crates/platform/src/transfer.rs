//! HTTPS requests for sync: bodies both ways, and the best TLS there is. Blocking, as `http`, which stays the client of
//! the library.
//!
//! Every connection is TLS 1.3 and agrees on its key by X25519MLKEM768, which a quantum computer does not open. Only a
//! `Policy` of the user's lets a server without it in, and each answer says how its connection was made. The system
//! decides which certificates are trusted, and `HTTPS_PROXY` is respected.

use std::{
    fmt,
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

use logic::lang::tr;
use ureq::{
    Agent, Error,
    unversioned::{
        resolver::DefaultResolver,
        transport::{ConnectProxyConnector, Connector, TcpConnector},
    },
};

use crate::http::{self, is_loopback};

mod tls;
mod wire;

use wire::{Failed, explain, run};

/// Requests at once to one server that keep their connection for the next.
const KEPT: usize = 6;
/// A connection unused for so long is closed: longer than the pause between two looks at the bucket.
const IDLE: Duration = Duration::from_secs(60);
/// A line that brings nothing for so long is dead, however much time the whole answer may take.
const SILENCE: Duration = Duration::from_secs(60);
/// The most any request may take.
const LONGEST: Duration = Duration::from_secs(86_400);

/// What the user asks of the key exchange.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Policy {
    /// X25519MLKEM768 or nothing.
    #[default]
    PostQuantum,
    /// X25519MLKEM768 first, then X25519 for a server that has nothing better.
    AllowClassical,
}

/// How a connection agreed on its key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exchange {
    /// X25519MLKEM768.
    PostQuantum,
    /// X25519 alone.
    Classical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Put,
    Delete,
}

pub struct Request {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    /// Sent with `Put` only.
    pub body: Vec<u8>,
    /// For everything together, from the name of the server to the last byte.
    pub timeout: Duration,
    /// The longest body to take.
    pub max: u64,
}

/// Whatever the server answered, an error status or a redirection included.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// `None`: a server on this computer, without TLS.
    pub exchange: Option<Exchange>,
}

/// Why there is no answer. What was asked may have been done all the same.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The computer is offline, the server cannot be reached, or the connection was cut.
    Offline(String),
    Timeout,
    TooLarge,
    /// The server has no post-quantum key exchange, and the policy wants one. Nothing was asked of it.
    Classical,
    Other(String),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::Timeout => http::Failure::Timeout.fmt(f),
            Failure::TooLarge => http::Failure::TooLarge.fmt(f),
            Failure::Classical => f.write_str(tr(
                "the server offers no post-quantum key exchange",
                "le serveur ne propose pas d'échange de clés post-quantique",
            )),
            Failure::Offline(why) | Failure::Other(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for Failure {}

/// A client for one policy. Its clones share their connections, which it keeps open from one request to the next.
#[derive(Clone)]
pub struct Client {
    agent: Agent,
    /// Shakes hands as a classical client, and hangs up: whether a server that refused lacks the key exchange.
    probe: Option<Agent>,
}

impl Client {
    /// Fails if this computer has no list of certificates.
    pub fn new(policy: Policy) -> Result<Client, Failure> {
        Client::build(policy, &tls::Roots::System)
    }

    /// Trusts the one certificate given, and no other: for the tests.
    #[cfg(any(test, feature = "testing"))]
    pub fn trusting(policy: Policy, certificate: &[u8]) -> Result<Client, Failure> {
        Client::build(policy, &tls::Roots::Only(certificate.to_vec()))
    }

    fn build(policy: Policy, roots: &tls::Roots) -> Result<Client, Failure> {
        let other = |e: rustls::Error| Failure::Other(e.to_string());
        let agent = agent(tls::TlsConnector::new(policy, roots).map_err(other)?);
        let probe = match policy {
            Policy::PostQuantum => Some(self::agent(tls::TlsConnector::probe(roots).map_err(other)?)),
            Policy::AllowClassical => None,
        };
        Ok(Client { agent, probe })
    }

    /// Asks once. No redirection is followed, and nothing is tried again.
    ///
    /// The work is on a thread of its own, left there when the time is over: `http::get` says why.
    // ponytail: as there, crumbs of headers keep that thread until they are too long.
    pub fn send(&self, request: Request) -> Result<Response, Failure> {
        self.send_within(request, SILENCE)
    }

    fn send_within(&self, request: Request, silence: Duration) -> Result<Response, Failure> {
        let (tell, told) = mpsc::channel();
        let (client, end) = (self.clone(), Instant::now() + request.timeout.min(LONGEST));
        // What is sent leaves in silence: only what is received tells that the line is alive.
        let silence = if matches!(request.method, Method::Put) { request.timeout } else { silence };
        let work = move || {
            let answer = client.ask(&request, &|| drop(tell.send(None)));
            tell.send(Some(answer)).ok();
        };
        thread::Builder::new().spawn(work).map_err(|e| Failure::Other(e.to_string()))?;
        loop {
            match told.recv_timeout(end.saturating_duration_since(Instant::now()).min(silence)) {
                Ok(Some(answer)) => return answer,
                Ok(None) => {}
                Err(RecvTimeoutError::Timeout) => return Err(Failure::Timeout),
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(Failure::Other("the network thread stopped".into()));
                }
            }
        }
    }

    /// `alive` is called for each part of the answer.
    fn ask(&self, request: &Request, alive: &dyn Fn()) -> Result<Response, Failure> {
        // An address can hold a signature: it is never part of a message.
        let near = is_loopback(&request.url);
        if !request.url.starts_with("https://") && !(near && request.url.starts_with("http://")) {
            return Err(Failure::Other(
                tr("the address must start with https://", "l'adresse doit commencer par https://").into(),
            ));
        }
        let end = Instant::now() + request.timeout.min(LONGEST);
        tls::forget_exchange();
        match run(&self.agent, request, end, alive) {
            Ok(response) => Ok(response),
            Err(Failed::Given(failure)) => Err(failure),
            Err(Failed::Net(e)) => Err(self.judge(e, request, end)),
        }
    }

    /// What an error of the network means.
    fn judge(&self, e: Error, request: &Request, end: Instant) -> Failure {
        if let (Some(probe), Some(refusal)) = (&self.probe, tls::refusal(&e)) {
            let classical = match refusal {
                tls::Refusal::Certain => true,
                // The same alert answers a name the server does not know. Said to be classical, it would lead the user
                // to lower the policy for a mistake in the address.
                tls::Refusal::Perhaps => {
                    matches!(run(probe, request, end, &|| {}), Err(Failed::Net(e)) if tls::shook_hands(&e))
                }
            };
            if classical {
                return Failure::Classical;
            }
        }
        if matches!(tls::refusal(&e), Some(tls::Refusal::Perhaps)) {
            let text = tr(
                "the server refused the secure connection: check its address",
                "le serveur a refusé la connexion sécurisée : vérifiez son adresse",
            );
            return Failure::Other(format!("{text} ({e})"));
        }
        explain(e)
    }
}

fn agent(tls: tls::TlsConnector) -> Agent {
    let config = Agent::config_builder()
        // A 404 is an answer, and so is a redirection: the signature is good for one address.
        .http_status_as_error(false)
        .max_redirects(0)
        .max_idle_connections_per_host(KEPT)
        .max_idle_age(IDLE)
        // Sealed bytes do not shrink, and are wanted as they are.
        .accept_encoding("identity")
        .user_agent("stacks");
    let connector = ().chain(ConnectProxyConnector::default()).chain(TcpConnector::default()).chain(tls);
    Agent::with_parts(config.build(), connector, DefaultResolver::default())
}

#[cfg(test)]
mod tests;
