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

const KEPT: usize = 6;
const IDLE: Duration = Duration::from_secs(60);
const SILENCE: Duration = Duration::from_secs(60);
const LONGEST: Duration = Duration::from_secs(86_400);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Policy {
    #[default]
    PostQuantum,
    AllowClassical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exchange {
    PostQuantum,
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
    pub body: Vec<u8>,
    pub timeout: Duration,
    pub max: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub exchange: Option<Exchange>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Offline(String),
    Timeout,
    TooLarge,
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

#[derive(Clone)]
pub struct Client {
    agent: Agent,
    probe: Option<Agent>,
}

impl Client {
    pub fn new(policy: Policy) -> Result<Client, Failure> {
        Client::build(policy, &tls::Roots::System)
    }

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

    pub fn send(&self, request: Request) -> Result<Response, Failure> {
        self.send_within(request, SILENCE)
    }

    fn send_within(&self, request: Request, silence: Duration) -> Result<Response, Failure> {
        let (tell, told) = mpsc::channel();
        let (client, end) = (self.clone(), Instant::now() + request.timeout.min(LONGEST));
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

    fn ask(&self, request: &Request, alive: &dyn Fn()) -> Result<Response, Failure> {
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

    fn judge(&self, e: Error, request: &Request, end: Instant) -> Failure {
        if let (Some(probe), Some(refusal)) = (&self.probe, tls::refusal(&e)) {
            let classical = match refusal {
                tls::Refusal::Certain => true,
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
        .http_status_as_error(false)
        .max_redirects(0)
        .max_idle_connections_per_host(KEPT)
        .max_idle_age(IDLE)
        .accept_encoding("identity")
        .user_agent("stacks");
    let connector = ().chain(ConnectProxyConnector::default()).chain(TcpConnector::default()).chain(tls);
    Agent::with_parts(config.build(), connector, DefaultResolver::default())
}

#[cfg(test)]
mod tests;
