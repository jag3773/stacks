//! The bucket over S3, against answers recorded from MinIO and written from the documentation of Amazon and Cloudflare
//! (`fixtures/s3/README.md`). No network.

use std::{
    collections::VecDeque,
    path::Path,
    sync::{Arc, Mutex},
};

use futures::{executor::block_on, future::BoxFuture};
use sync::{
    BucketError,
    bucket::{
        http::{Http, Method, Request, Response},
        s3::{Place, S3},
    },
    doors::{Bucket, Created},
    testing::FakeClock,
};

const ENTRY: &str = "stacks/t/log/0000000001";

/// A server that gives its answers in order, and remembers what it was asked.
#[derive(Default)]
struct Recorded {
    answers: Mutex<VecDeque<Response>>,
    asked: Mutex<Vec<Request>>,
}

impl Http for Recorded {
    fn send(&self, request: Request) -> BoxFuture<'_, Result<Response, BucketError>> {
        self.asked.lock().unwrap().push(request);
        let answer = self.answers.lock().unwrap().pop_front().ok_or(BucketError::Timeout);
        Box::pin(async { answer })
    }
}

impl Recorded {
    fn asked(&self) -> Vec<Request> {
        self.asked.lock().unwrap().clone()
    }
}

fn fixture(name: &str) -> Response {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/s3").join(format!("{name}.http"));
    let raw = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let end = raw.windows(2).position(|w| w == b"\n\n").expect("an empty line ends the headers");
    let head = std::str::from_utf8(&raw[..end]).unwrap();
    let mut lines = head.lines().skip_while(|line| line.starts_with('#'));
    let status = lines.next().unwrap().split(' ').nth(1).unwrap().parse().unwrap();
    let pair = |line: &str| line.split_once(':').map(|(n, v)| (n.to_string(), v.trim().to_string())).unwrap();
    Response { status, headers: lines.map(pair).collect(), body: raw[end + 2..].to_vec() }
}

fn place(endpoint: &str) -> Place {
    Place { endpoint: endpoint.into(), bucket: "vault-test".into(), region: String::new() }
}

fn open(endpoint: &str, answers: Vec<Response>) -> (Result<S3, BucketError>, Arc<Recorded>) {
    let http = Arc::new(Recorded { answers: Mutex::new(answers.into()), ..Recorded::default() });
    let s3 = S3::new(place(endpoint), "testuser", "testsecret", http.clone(), Arc::new(FakeClock::default()));
    (s3, http)
}

fn s3(answers: &[&str]) -> (S3, Arc<Recorded>) {
    let (s3, http) = open("https://account.example", answers.iter().map(|name| fixture(name)).collect());
    (s3.unwrap(), http)
}

fn create(answer: &str) -> Result<Created, BucketError> {
    block_on(s3(&[answer]).0.create(ENTRY, b"0123456789".to_vec()))
}

fn read(answer: &str, part: Option<(u64, u64)>, max: u64) -> Result<Option<Vec<u8>>, BucketError> {
    block_on(s3(&[answer]).0.read(ENTRY, part, max))
}

fn list(answer: &str, prefix: &str, max: usize) -> Result<Vec<String>, BucketError> {
    block_on(s3(&[answer]).0.list(prefix, max))
}

fn page(keys: &[&str], next: Option<&str>) -> Response {
    let keys: String = keys.iter().map(|key| format!("<Contents><Key>{key}</Key></Contents>")).collect();
    let next = next.map(|token| format!("<NextContinuationToken>{token}</NextContinuationToken>"));
    let body = format!(
        "<ListBucketResult xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\"><IsTruncated>{}</IsTruncated>{}{keys}\
         </ListBucketResult>",
        next.is_some(),
        next.unwrap_or_default(),
    );
    Response { status: 200, headers: Vec::new(), body: body.into_bytes() }
}

#[test]
fn a_write_is_asked_for_once_only_in_a_way_nobody_can_drop() {
    let (s3, http) = s3(&["minio/created"]);
    assert_eq!(block_on(s3.create(ENTRY, b"sealed".to_vec())), Ok(Created::New));
    let asked = &http.asked()[0];
    assert_eq!((asked.method, asked.body.as_slice()), (Method::Put, &b"sealed"[..]));
    assert_eq!(asked.headers, [("if-none-match".to_string(), "*".to_string())]);
    assert!(asked.url.starts_with("https://account.example/vault-test/stacks/t/log/0000000001?"), "{}", asked.url);
    for part in ["X-Amz-SignedHeaders=host%3Bif-none-match", "X-Amz-Date=20270101T000000Z", "%2Fauto%2Fs3%2F"] {
        assert!(asked.url.contains(part), "{part} in {}", asked.url);
    }
    assert!(!asked.url.contains("testsecret"));
}

#[test]
fn a_taken_name_is_told_by_every_service() {
    for answer in ["minio/taken", "aws/taken", "r2/taken", "r2/locked"] {
        assert_eq!(create(answer), Ok(Created::Taken), "{answer}");
    }
}

#[test]
fn what_passes_is_told_from_what_does_not() {
    let passes = ["aws/conflict", "aws/aborted", "aws/slow_down", "aws/internal", "aws/timeout", "aws/incomplete"];
    for answer in passes.into_iter().chain(["r2/too_many", "r2/internal", "r2/unavailable", "r2/disconnect"]) {
        let error = create(answer).unwrap_err();
        assert!(error.passes(), "{answer}: {error:?}");
        assert_eq!(read(answer, None, 10), Err(error), "{answer}");
    }
    for answer in ["aws/not_implemented", "aws/elsewhere"] {
        assert!(matches!(create(answer), Err(BucketError::Other(_))), "{answer}");
    }
}

#[test]
fn a_wrong_key_a_missing_bucket_and_a_wrong_clock_each_have_their_name() {
    for answer in ["minio/no_bucket", "minio/no_bucket_write", "minio/no_bucket_list", "aws/no_bucket", "r2/no_bucket"]
    {
        assert_eq!(create(answer), Err(BucketError::NoBucket), "{answer}");
        assert_eq!(read(answer, None, 10), Err(BucketError::NoBucket), "{answer}");
        assert_eq!(list(answer, "stacks/", 10), Err(BucketError::NoBucket), "{answer}");
    }
    let wrong =
        ["minio/bad_key", "minio/bad_secret", "aws/denied", "aws/bad_key", "aws/bad_secret", "aws/expired_token"];
    for answer in wrong.into_iter().chain(["r2/bad_key", "r2/denied", "r2/bad_secret"]) {
        assert!(matches!(create(answer), Err(BucketError::Refused(_))), "{answer}: {:?}", create(answer));
    }
    for answer in ["minio/clock_behind", "minio/clock_ahead", "aws/clock", "r2/expired"] {
        assert_eq!(create(answer), Err(BucketError::Clock), "{answer}");
    }
}

#[test]
fn an_object_is_read_whole() {
    assert_eq!(read("minio/read", None, 10), Ok(Some(b"0123456789".to_vec())));
    assert_eq!(read("minio/read", None, 9), Err(BucketError::TooLarge));
    for answer in ["minio/absent", "aws/absent", "r2/absent"] {
        assert_eq!(read(answer, None, 10), Ok(None), "{answer}");
    }
}

#[test]
fn a_missing_page_on_the_way_is_not_a_missing_object() {
    let page = Response { status: 404, headers: Vec::new(), body: b"<html>Not found</html>".to_vec() };
    let (s3, _) = open("https://account.example", vec![page.clone(), page]);
    let s3 = s3.unwrap();
    assert!(block_on(s3.read(ENTRY, None, 10)).is_err() && block_on(s3.delete(ENTRY)).is_err());
}

#[test]
fn a_part_of_an_object_is_read() {
    let (s3, http) = s3(&["minio/read_part"]);
    assert_eq!(block_on(s3.read(ENTRY, Some((2, 3)), 3)), Ok(Some(b"234".to_vec())));
    assert_eq!(http.asked()[0].headers, [("range".to_string(), "bytes=2-4".to_string())]);
    assert_eq!(read("minio/read_part_short", Some((8, 30)), 30), Ok(Some(b"89".to_vec())));
    for answer in ["minio/read_part_beyond", "aws/range", "r2/range"] {
        assert_eq!(read(answer, Some((10, 3)), 3), Ok(Some(Vec::new())), "{answer}");
    }
    assert!(read("minio/read_part", Some((3, 3)), 3).is_err(), "another part than the one asked");
    // A service that gives the whole object all the same.
    assert_eq!(read("minio/read", Some((2, 3)), 3), Ok(Some(b"234".to_vec())));
}

#[test]
fn a_part_longer_than_the_limit_is_not_even_asked_for() {
    let (s3, http) = s3(&[]);
    assert_eq!(block_on(s3.read(ENTRY, Some((0, 11)), 10)), Err(BucketError::TooLarge));
    assert!(http.asked().is_empty());
}

#[test]
fn names_are_listed_in_order_up_to_the_limit() {
    let snap = |n: u32| format!("stacks/t/snap/{n:010}");
    assert_eq!(list("minio/list", "stacks/t/snap/", 2), Ok(vec![snap(1), snap(2)]));
    assert_eq!(list("minio/list_all", "stacks/t/snap/", 50), Ok((1..=5).map(snap).collect()));
    assert_eq!(list("minio/list_none", "stacks/t/nothing/", 50), Ok(Vec::new()));
    assert_eq!(list("aws/list", "E", 3), Ok(vec!["ExampleObject.txt".to_string()]));
    let (s3, http) = s3(&[]);
    assert_eq!((block_on(s3.list("a", 0)), http.asked().len()), (Ok(Vec::new()), 0));
}

#[test]
fn a_long_list_comes_in_pages() {
    let pages = vec![page(&["a/1", "a/2"], Some("to+ken/=")), page(&[], Some("more")), page(&["a/3", "a/4"], None)];
    let (s3, http) = open("https://account.example", pages);
    assert_eq!(block_on(s3.unwrap().list("a/", 2500)).unwrap(), ["a/1", "a/2", "a/3", "a/4"]);
    let asked = http.asked();
    assert!(asked[0].url.contains("max-keys=1000") && asked[0].url.contains("prefix=a%2F"));
    assert!(asked[1].url.contains("continuation-token=to%2Bken%2F%3D"), "{}", asked[1].url);
}

#[test]
fn a_list_that_cannot_be_trusted_is_refused() {
    let wrong = [
        vec![page(&["a/2", "a/1"], None)],
        vec![page(&["a/1", "a/1"], None)],
        vec![page(&["b/1"], None)],
        // The same page for ever, or never a name.
        vec![page(&["a/1"], Some("x")), page(&["a/1"], Some("x"))],
        (0..50).map(|_| page(&[], Some("x"))).collect(),
        vec![Response { status: 200, body: b"<html>".to_vec(), ..Response::default() }],
        vec![Response { status: 200, body: vec![0xff; 9], ..Response::default() }],
    ];
    for answers in wrong {
        let (s3, http) = open("https://account.example", answers);
        assert!(matches!(block_on(s3.unwrap().list("a/", 9)), Err(BucketError::Other(_))));
        assert!(http.asked().len() <= 10);
    }
}

#[test]
fn a_deletion_is_fine_whatever_was_there() {
    for answer in ["minio/deleted", "minio/deleted_absent", "aws/absent"] {
        assert_eq!(block_on(s3(&[answer]).0.delete(ENTRY)), Ok(()), "{answer}");
    }
    assert!(matches!(block_on(s3(&["r2/locked"]).0.delete(ENTRY)), Err(BucketError::Refused(_))));
}

#[test]
fn a_name_that_would_be_the_bucket_itself_never_leaves() {
    let (s3, http) = s3(&[]);
    for key in ["", "/", "a//b", "../other/a", "a/./b", "a/"] {
        assert!(block_on(s3.delete(key)).is_err() && block_on(s3.read(key, None, 1)).is_err(), "{key:?}");
        assert!(block_on(s3.create(key, Vec::new())).is_err(), "{key:?}");
    }
    assert!(http.asked().is_empty());
}

#[test]
fn an_address_is_taken_as_people_paste_it() {
    let asked = |endpoint: &str| {
        let (s3, http) = open(endpoint, vec![fixture("minio/deleted")]);
        block_on(s3?.delete("k")).map(|()| http.asked()[0].url.split('?').next().unwrap().to_string())
    };
    for typed in ["https://a.example", " a.example/ ", "https://a.example/vault-test", "https://a.example/vault-test/"]
    {
        assert_eq!(asked(typed).as_deref(), Ok("https://a.example/vault-test/k"), "{typed}");
    }
    assert_eq!(asked("http://127.0.0.1:9000").as_deref(), Ok("http://127.0.0.1:9000/vault-test/k"));
    // In clear only to this computer.
    for bad in
        ["http://a.example", "http://10.0.0.2:9000", "ftp://a.example", "", "https://", "https://me:pass@a.example"]
    {
        assert!(asked(bad).is_err(), "{bad}");
    }
}

#[test]
fn what_cannot_be_a_bucket_or_a_key_is_refused_at_once() {
    let of = |bucket: &str, access: &str, secret: &str| {
        let place = Place { bucket: bucket.into(), ..place("https://a.example") };
        S3::new(place, access, secret, Arc::new(Recorded::default()), Arc::new(FakeClock::default()))
    };
    for bucket in ["", "ab", "a/b/c", "../..", "a b c", "a?b=c"] {
        assert_eq!(of(bucket, "a", "b").err(), Some(BucketError::NoBucket), "{bucket}");
    }
    assert!(matches!(of("abc", " ", "b"), Err(BucketError::Refused(_))));
    let shown = format!("{:?}", of("abc", "the-access-key", "the-secret").unwrap());
    assert!(!shown.contains("the-"), "{shown}");
}

#[test]
fn a_clock_of_another_age_signs_all_the_same() {
    for now in [i64::MIN, -1, i64::MAX] {
        let http = Arc::new(Recorded::default());
        let s3 = S3::new(place("https://a.example"), "a", "b", http.clone(), Arc::new(FakeClock::new(now))).unwrap();
        assert_eq!(block_on(s3.read(ENTRY, None, 1)), Err(BucketError::Timeout));
        assert!(http.asked()[0].url.contains("X-Amz-Signature="));
    }
}
