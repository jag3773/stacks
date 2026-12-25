//! A GitHub repository as software, through GitHub's API (60 requests an hour without an account).

use serde_json::Value;

use super::{
    dates::{parse_date, year_of},
    http::{SourceError, encode_component, field, get_json},
    sites::github_repo,
    types::ReferenceData,
};
use crate::{citekey::family_from_full_name, js::re, traits::Http};

/// The repository's name, its owner (by the name shown when there is one), its description, and the day it
/// was created: that of its last change moves at every push.
pub fn parse_github_repo(repo: &Value, owner: Option<&Value>) -> Option<ReferenceData> {
    let account = repo.get("owner");
    let shown = owner.and_then(|o| field(o, "name"));
    let author = shown.or_else(|| field(account?, "login"));
    let is_organization = account.and_then(|a| field(a, "type")) == Some("Organization");
    // A person's family name; the whole name of an organization or an account.
    let family = author.map(|a| if shown.is_some() && !is_organization { family_from_full_name(a) } else { a.into() });
    let date = field(repo, "created_at").and_then(parse_date);
    Some(ReferenceData {
        kind: "software".to_string(),
        title: field(repo, "name")?.to_string(),
        authors: author.map(String::from).into_iter().collect(),
        family_names: family.into_iter().collect(),
        year: date.as_deref().and_then(year_of),
        date,
        journal: Some("GitHub".to_string()),
        url: field(repo, "html_url").filter(|u| u.starts_with("https://github.com/")).map(String::from),
        abstract_text: field(repo, "description").map(String::from),
        source: "GitHub".to_string(),
        ..ReferenceData::default()
    })
}

/// The repository an address shows; `None` for any other address, without a request.
pub async fn lookup_github(http: &dyn Http, url: &str) -> Result<Option<ReferenceData>, SourceError> {
    const API: &str = "https://api.github.com";
    const JSON: &str = "application/vnd.github+json";
    let Some((owner, name)) = github_repo(url) else { return Ok(None) };
    let Some(repo) = get_json(http, &format!("{API}/repos/{owner}/{}", encode_component(&name)), JSON).await? else {
        return Ok(None);
    };
    let login = repo.get("owner").and_then(|o| field(o, "login")).filter(|l| re!("^[A-Za-z0-9-]+$").is_match(l));
    let owner = match login {
        // The name shown is a nicety: without it the account's name does.
        Some(login) => get_json(http, &format!("{API}/users/{login}"), JSON).await.ok().flatten(),
        None => None,
    };
    Ok(parse_github_repo(&repo, owner.as_ref()))
}
