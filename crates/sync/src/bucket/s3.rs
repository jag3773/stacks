//! A bucket of any service that speaks as S3 does: Cloudflare R2, Amazon, MinIO and others. `rusty-s3` signs, `Http`
//! sends. Each address is signed just before it is used, by the clock of `Clock`, so that a wrong clock can be told.

mod answer;
mod place;

use std::{fmt, ops::Add, sync::Arc, time::Duration};

use futures::future::BoxFuture;
use logic::lang::tr;
use rusty_s3::{Bucket as Signer, Credentials, S3Action, UrlStyle, actions::ListObjectsV2};

pub use self::place::Place;
use self::place::endpoint;
use super::{
    http::{Http, Method, Request, Response},
    retry::Patient,
};
use crate::{
    doors::{Bucket, Clock, Created},
    error::BucketError,
};

/// How long a signed address is good for: what Amazon allows between two clocks.
const SIGNED_FOR: Duration = Duration::from_secs(15 * 60);
/// Always taken, whatever the caller's limit: an error says why in a few hundred bytes.
const ERROR_BODY: u64 = 64 * 1024;
/// A thousand names of a thousand bytes, each written `%XX`, with room for the rest.
const LIST_BODY: u64 = 8 * 1024 * 1024;
/// The most names S3 gives at once.
const PAGE: usize = 1000;
/// Pages of a list with no name in them, one after the other, before the server is taken for broken.
const EMPTY_PAGES: usize = 10;
/// The last second the calendar of `rusty-s3` has, in the year 9999: one more would be a panic.
const LAST_SECOND: i64 = 253_402_207_200;

pub struct S3 {
    signer: Signer,
    credentials: Credentials,
    http: Arc<dyn Http>,
    clock: Arc<dyn Clock>,
}

impl fmt::Debug for S3 {
    /// Never the keys.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "S3({})", self.signer.base_url())
    }
}

impl S3 {
    /// Asks the network nothing: `check` does.
    pub fn new(
        place: Place,
        access_key: impl Into<String>,
        secret_key: impl Into<String>,
        http: Arc<dyn Http>,
        clock: Arc<dyn Clock>,
    ) -> Result<S3, BucketError> {
        let (access_key, secret_key) = (access_key.into(), secret_key.into());
        let (access_key, secret_key) = (access_key.trim(), secret_key.trim());
        if access_key.is_empty() || secret_key.is_empty() {
            return Err(BucketError::Refused(tr("it is empty", "elle est vide").to_string()));
        }
        let bucket = place.bucket.trim();
        let good = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_');
        if bucket.len() < 3 || bucket.len() > 255 || !bucket.chars().all(good) || bucket.contains("..") {
            return Err(BucketError::NoBucket);
        }
        let region = Some(place.region.trim()).filter(|region| !region.is_empty()).unwrap_or("auto");
        let endpoint = endpoint(&place.endpoint, bucket).ok_or_else(|| {
            let text = tr(
                "the bucket's address must be one that starts with https://",
                "l'adresse du bucket doit commencer par https://",
            );
            BucketError::Other(text.to_string())
        })?;
        let signer = Signer::new(endpoint, UrlStyle::Path, bucket.to_string(), region.to_string())
            .map_err(|e| BucketError::Other(e.to_string()))?;
        Ok(S3 { signer, credentials: Credentials::new(access_key, secret_key), http, clock })
    }

    /// Proves that this service does all that sync stands on: to write an object once only, and to read, list and
    /// delete it. One that ignores the condition would let two devices write the same entry, and lose one.
    pub async fn check(&self) -> Result<(), BucketError> {
        // With patience: R2 takes one write a second of one name.
        let bucket = Patient::new(self, self.clock.clone());
        let key = format!("stacks/check/{}", self.clock.now_ms());
        let fit = keeps(&bucket, &key).await;
        // Removed whatever was found, but what was found is what matters.
        let removed = bucket.delete(&key).await;
        fit?;
        removed?;
        if bucket.read(&key, None, ERROR_BODY).await?.is_some() { Err(unfit()) } else { Ok(()) }
    }

    /// The address of `action`, signed now.
    fn sign<'a>(&self, action: &impl S3Action<'a>) -> String {
        /// The moment in the type of `rusty-s3`'s calendar, which it does not name for its callers.
        fn moment<T: Default + Add<Duration, Output = T>>(seconds: i64) -> T {
            T::default() + Duration::from_secs(seconds.clamp(0, LAST_SECOND).unsigned_abs())
        }
        action.sign_with_time(SIGNED_FOR, &moment(self.clock.now_ms().div_euclid(1000))).into()
    }

    /// `large`: about how many bytes go one way or the other.
    async fn send(
        &self,
        method: Method,
        url: String,
        header: Option<(&str, String)>,
        body: Vec<u8>,
        max: u64,
        large: u64,
    ) -> Result<Response, BucketError> {
        let headers = header.into_iter().map(|(name, value)| (name.to_string(), value)).collect();
        let max = max.max(ERROR_BODY);
        let request = Request { method, url, headers, body, timeout_ms: timeout_ms(large), max };
        let response = self.http.send(request).await?;
        if response.body.len() as u64 > max {
            return Err(BucketError::TooLarge);
        }
        Ok(response)
    }

    /// One page of names, and where the next one starts.
    async fn page(
        &self,
        prefix: &str,
        most: usize,
        token: Option<String>,
    ) -> Result<(Vec<String>, Option<String>), BucketError> {
        let url = {
            let mut action = self.signer.list_objects_v2(Some(&self.credentials));
            action.with_prefix(prefix);
            action.with_max_keys(most.min(PAGE));
            if let Some(token) = token {
                action.with_continuation_token(token);
            }
            self.sign(&action)
        };
        let response = self.send(Method::Get, url, None, Vec::new(), LIST_BODY, 0).await?;
        if response.status != 200 {
            return Err(answer::failure(&response));
        }
        let text = String::from_utf8_lossy(&response.body);
        let list = ListObjectsV2::parse_response(&text).map_err(|_| not_a_list())?;
        Ok((list.contents.into_iter().map(|object| object.key).collect(), list.next_continuation_token))
    }
}

impl Bucket for S3 {
    fn create<'a>(&'a self, key: &'a str, bytes: Vec<u8>) -> BoxFuture<'a, Result<Created, BucketError>> {
        Box::pin(async move {
            fits(key)?;
            let url = {
                let mut action = self.signer.put_object(Some(&self.credentials), key);
                // Signed: if anything on the way drops the condition, the write is refused instead of done without it.
                action.headers_mut().insert("if-none-match", "*");
                self.sign(&action)
            };
            let large = bytes.len() as u64;
            let response = self.send(Method::Put, url, Some(("if-none-match", "*".into())), bytes, 0, large).await?;
            match response.status {
                200 | 201 | 204 => Ok(Created::New),
                412 => Ok(Created::Taken),
                // On R2, a lock on the bucket answers before the condition does: what it protects is there already.
                409 if answer::code(&response).0 == "ObjectLockedByBucketPolicy" => Ok(Created::Taken),
                _ => Err(answer::failure(&response)),
            }
        })
    }

    fn read<'a>(
        &'a self,
        key: &'a str,
        part: Option<(u64, u64)>,
        max: u64,
    ) -> BoxFuture<'a, Result<Option<Vec<u8>>, BucketError>> {
        Box::pin(async move {
            fits(key)?;
            if part.is_some_and(|(_, len)| len > max) {
                return Err(BucketError::TooLarge);
            }
            let url = self.sign(&self.signer.get_object(Some(&self.credentials), key));
            // No part of no byte can be asked for: one is, and dropped below.
            let range = part.map(|(at, len)| ("range", format!("bytes={at}-{}", at.saturating_add(len.max(1) - 1))));
            let large = part.map_or(max, |(_, len)| len);
            let response = self.send(Method::Get, url, range, Vec::new(), max, large).await?;
            let body = match (response.status, part) {
                (200, None) => response.body,
                (200 | 206, Some((at, 0))) => answer::part(response, at, 1).map(|_| Vec::new())?,
                (200 | 206, Some((at, len))) => answer::part(response, at, len)?,
                // The object ends before this part starts.
                (416, Some(_)) => Vec::new(),
                // Only in these words: a missing page of something else on the way is not a missing object.
                (404, _) if answer::code(&response).0 == "NoSuchKey" => return Ok(None),
                _ => return Err(answer::failure(&response)),
            };
            if body.len() as u64 > max { Err(BucketError::TooLarge) } else { Ok(Some(body)) }
        })
    }

    fn list<'a>(&'a self, prefix: &'a str, max: usize) -> BoxFuture<'a, Result<Vec<String>, BucketError>> {
        Box::pin(async move {
            let (mut names, mut token, mut empty) = (Vec::<String>::new(), None, 0);
            while names.len() < max {
                let (page, next) = self.page(prefix, max - names.len(), token).await?;
                empty = if page.is_empty() { empty + 1 } else { 0 };
                names.extend(page);
                // The caller takes the first name for the newest snapshot: an order that is not one would mislead it.
                if !names.is_sorted_by(|a, b| a < b) || names.iter().any(|n| !n.starts_with(prefix)) {
                    return Err(not_a_list());
                }
                token = next;
                if token.is_none() {
                    break;
                }
                if empty == EMPTY_PAGES {
                    return Err(not_a_list());
                }
            }
            names.truncate(max);
            Ok(names)
        })
    }

    fn delete<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<(), BucketError>> {
        Box::pin(async move {
            fits(key)?;
            let url = self.sign(&self.signer.delete_object(Some(&self.credentials), key));
            let response = self.send(Method::Delete, url, None, Vec::new(), 0, 0).await?;
            match response.status {
                200 | 202 | 204 => Ok(()),
                404 if answer::code(&response).0 == "NoSuchKey" => Ok(()),
                _ => Err(answer::failure(&response)),
            }
        })
    }
}

/// `bucket` writes `key` once only, and gives back what it wrote.
async fn keeps(bucket: &Patient<&S3>, key: &str) -> Result<(), BucketError> {
    let first = b"first".to_vec();
    let created = bucket.create(key, first.clone()).await? == Created::New;
    let refused = bucket.create(key, b"second".to_vec()).await? == Created::Taken;
    let kept = bucket.read(key, None, ERROR_BODY).await?.as_ref() == Some(&first);
    let part = bucket.read(key, Some((1, 3)), ERROR_BODY).await?.as_deref() == first.get(1..4);
    let listed = bucket.list(key, 1).await? == [key];
    if created && refused && kept && part && listed { Ok(()) } else { Err(unfit()) }
}

/// An address cannot write every name: an empty one would be the bucket itself, and deleting it, deleting the bucket.
fn fits(key: &str) -> Result<(), BucketError> {
    if key.len() > 1024 || key.split('/').any(|part| matches!(part, "" | "." | "..")) {
        return Err(BucketError::Other(format!("{}: {key:?}", tr("not an object's name", "pas un nom d'objet"))));
    }
    Ok(())
}

/// Half a minute, and the time the bytes take on a slow line: 32 kB a second, shared by the four requests the engine
/// makes at once. Up to twenty minutes.
fn timeout_ms(bytes: u64) -> u64 {
    (30_000 + bytes / 8).min(20 * 60_000)
}

fn unfit() -> BucketError {
    let text = tr(
        "this service cannot hold a synced vault: it does not write an object once only, or does not give it back as written",
        "ce service ne peut pas porter un coffre synchronisé : il n'écrit pas un objet une seule fois, ou ne le rend pas tel quel",
    );
    BucketError::Other(text.to_string())
}

fn not_a_list() -> BucketError {
    let text = tr("the bucket's list cannot be read", "la liste du bucket est illisible");
    BucketError::Other(text.to_string())
}
