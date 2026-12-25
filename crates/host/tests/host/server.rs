//! A server on this computer that stands for the whole web.

use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use futures::future::BoxFuture;
use host::Web;
use library::traits::{Http, HttpError, Request, Response};

/// What it answers to `host/path`; `None` keeps the client waiting.
type Answer = Arc<dyn Fn(&str) -> Option<(u16, &'static str, String)> + Send + Sync>;

pub struct Server {
    pub address: String,
    pub asked: Arc<Mutex<Vec<String>>>,
}

pub fn json(body: impl Into<String>) -> Option<(u16, &'static str, String)> {
    Some((200, "application/json", body.into()))
}

pub fn not_found() -> Option<(u16, &'static str, String)> {
    Some((404, "text/plain", "no".into()))
}

pub fn serve(answer: impl Fn(&str) -> Option<(u16, &'static str, String)> + Send + Sync + 'static) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (answer, asked): (Answer, _) = (Arc::new(answer), Arc::new(Mutex::new(Vec::new())));
    let log = asked.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let (mut stream, answer, log) = (stream.unwrap(), answer.clone(), log.clone());
            thread::spawn(move || {
                let lines = BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok);
                let head: Vec<String> = lines.take_while(|l| !l.is_empty()).collect();
                let Some(line) = head.first() else { return };
                let path = line.split(' ').nth(1).unwrap_or_default().trim_start_matches('/').to_string();
                log.lock().unwrap().push(path.clone());
                match answer(&path) {
                    Some((status, kind, body)) => {
                        let head = format!("HTTP/1.1 {status} X\r\nConnection: close\r\nContent-Type: {kind}\r\n");
                        write!(stream, "{head}Content-Length: {}\r\n\r\n{body}", body.len()).ok();
                    }
                    None => thread::sleep(Duration::from_secs(20)),
                }
            });
        }
    });
    Server { address, asked }
}

/// A web where nothing is found.
pub fn empty() -> Server {
    serve(|_| not_found())
}

impl Server {
    pub fn network(&self) -> Arc<dyn Http> {
        Arc::new(Redirected { web: Web::new(), address: self.address.clone() })
    }

    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

/// The real network of the app, every address leading to the server.
struct Redirected {
    web: Web,
    address: String,
}

impl Http for Redirected {
    fn send(&self, request: Request) -> BoxFuture<'_, Result<Response, HttpError>> {
        let url = format!("{}/{}", self.address, request.url.split_once("://").unwrap().1);
        self.web.send(Request { url, ..request })
    }
}
