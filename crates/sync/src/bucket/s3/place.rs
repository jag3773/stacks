use serde::{Deserialize, Serialize};
use url::{Host, Url};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub endpoint: String,
    pub bucket: String,
    pub region: String,
}

pub(super) fn endpoint(typed: &str, bucket: &str) -> Option<Url> {
    let (scheme, rest) = typed.trim().split_once("://").unwrap_or(("https", typed.trim()));
    let typed = format!("{scheme}://{}", rest.trim_end_matches('/'));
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
