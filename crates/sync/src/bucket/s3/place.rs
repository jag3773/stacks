//! Where a bucket is, as its user typed or pasted it.

use serde::{Deserialize, Serialize};
use url::{Host, Url};

/// Where a bucket is. Not a secret.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    /// `https://<account>.r2.cloudflarestorage.com`, as the service shows it: with the bucket's name at its end or not.
    pub endpoint: String,
    pub bucket: String,
    /// `auto` for R2, and when left empty.
    pub region: String,
}

/// The address as typed or pasted. Only this computer may be spoken to in clear: an address on its way could be read.
pub(super) fn endpoint(typed: &str, bucket: &str) -> Option<Url> {
    let (scheme, rest) = typed.trim().split_once("://").unwrap_or(("https", typed.trim()));
    let typed = format!("{scheme}://{}", rest.trim_end_matches('/'));
    // The dashboard of R2 shows the address with the bucket's name.
    let typed = typed.strip_suffix(&format!("/{bucket}")).filter(|rest| !rest.ends_with('/')).unwrap_or(&typed);
    let url = Url::parse(typed).ok()?;
    let here = match url.host()? {
        Host::Domain(name) => name == "localhost",
        Host::Ipv4(ip) => ip.is_loopback(),
        Host::Ipv6(ip) => ip.is_loopback(),
    };
    let sure = url.scheme() == "https" || url.scheme() == "http" && here;
    (sure && url.username().is_empty() && url.password().is_none() && url.query().is_none()).then_some(url)
}
