//! `S3::check` against a service that does all sync needs, and against services that leave one thing out.

use std::sync::Arc;

use futures::{executor::block_on, future::BoxFuture};
use sync::{
    BucketError,
    bucket::{
        http::{Http, Method, Request, Response},
        s3::{Place, S3},
    },
    testing::{FakeClock, MemoryBucket},
};

fn list(keys: &[String]) -> Vec<u8> {
    let keys: String = keys.iter().map(|key| format!("<Contents><Key>{key}</Key></Contents>")).collect();
    format!("<ListBucketResult xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\">{keys}</ListBucketResult>")
        .into_bytes()
}

/// A service made of what `MemoryBucket` holds, which can leave out one thing that sync needs.
struct Service {
    bucket: MemoryBucket,
    leaves_out: &'static str,
}

impl Http for Service {
    fn send(&self, request: Request) -> BoxFuture<'_, Result<Response, BucketError>> {
        let (place, query) = request.url.split_once('?').unwrap();
        let key = place.strip_prefix("https://a.example/vault-test/").unwrap().to_string();
        let answer = |status, body: Vec<u8>| Response { status, headers: Vec::new(), body };
        let wants = |name: &str| request.headers.iter().any(|(n, _)| n == name) && self.leaves_out != name;
        let response = match (request.method, self.bucket.object(&key)) {
            (Method::Put, Some(_)) if wants("if-none-match") => answer(412, Vec::new()),
            (Method::Put, _) => {
                self.bucket.put(&key, &request.body);
                answer(200, Vec::new())
            }
            (Method::Get, None) if key.is_empty() => {
                assert!(query.contains("list-type=2"));
                let keys = if self.leaves_out == "list" { Vec::new() } else { self.bucket.keys() };
                answer(200, list(&keys))
            }
            (Method::Get, None) => answer(404, b"<Error><Code>NoSuchKey</Code></Error>".to_vec()),
            (Method::Get, Some(bytes)) => answer(200, bytes),
            (Method::Delete, _) => {
                if self.leaves_out != "delete" {
                    self.bucket.remove(&key);
                }
                answer(204, Vec::new())
            }
        };
        Box::pin(async { Ok(response) })
    }
}

#[test]
fn a_service_that_writes_twice_or_forgets_is_found_out() {
    for (leaves_out, fit) in [("nothing", true), ("if-none-match", false), ("list", false), ("delete", false)] {
        let bucket = MemoryBucket::new();
        let http = Arc::new(Service { bucket: bucket.clone(), leaves_out });
        let place = Place { endpoint: "https://a.example".into(), bucket: "vault-test".into(), region: String::new() };
        let s3 = S3::new(place, "a", "b", http, Arc::new(FakeClock::default())).unwrap();
        assert_eq!(block_on(s3.check()).is_ok(), fit, "{leaves_out}");
        assert_eq!(bucket.keys().is_empty(), leaves_out != "delete", "{leaves_out}: the check cleans up after itself");
    }
}
