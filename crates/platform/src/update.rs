use std::{
    path::PathBuf,
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

use super::config;
use crate::command;
use logic::{lang::tr, release::has_key};

mod install;

pub use install::{Ready, prepare};

const KEYS: &str = include_str!("../../../packaging/update-keys.txt");
const DAY: u64 = 24 * 3600;
const HOUR: u64 = 3600;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Release {
    pub version: String,
    pub asset: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Silence {
    Offline,
    None,
    Refused,
    Unreadable,
    NoCurl,
}

impl Silence {
    fn of(code: Option<i32>, stderr: &str) -> Self {
        match code {
            Some(22) if stderr.contains("404") => Silence::None,
            Some(22) => Silence::Refused,
            _ => Silence::Offline,
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Silence::Offline => {
                tr("No answer from GitHub: check the connection", "GitHub ne répond pas : vérifiez la connexion")
            }
            Silence::None => {
                tr("No version of Stacks is published yet", "Aucune version de Stacks n'est encore publiée")
            }
            Silence::Refused => tr(
                "GitHub refused the request: try again in an hour",
                "GitHub a refusé la demande : réessayez dans une heure",
            ),
            Silence::Unreadable => tr(
                "GitHub's answer could not be read: try again later",
                "La réponse de GitHub est illisible : réessayez plus tard",
            ),
            Silence::NoCurl => tr(
                "Updates cannot be checked: the curl program is not installed",
                "Impossible de chercher les mises à jour : le programme curl n'est pas installé",
            ),
        }
    }
}

pub fn releases_url() -> String {
    format!("{}/releases/latest", env!("CARGO_PKG_REPOSITORY"))
}

fn api_url() -> String {
    let default = || {
        let repo = env!("CARGO_PKG_REPOSITORY").replace("https://github.com/", "https://api.github.com/repos/");
        format!("{repo}/releases/latest")
    };
    match std::env::var("STACKS_RELEASES_API") {
        Ok(url) if local_or_https(&url) => url,
        _ => default(),
    }
}

fn local_or_https(url: &str) -> bool {
    url.starts_with("file://") || url.starts_with("https://")
}

fn trusted(url: &str) -> bool {
    url.strip_prefix(env!("CARGO_PKG_REPOSITORY")).is_some_and(|rest| rest.starts_with("/releases/download/"))
        || (url.starts_with("file://") && std::env::var("STACKS_RELEASES_API").is_ok_and(|feed| local_or_https(&feed)))
}

fn curl(url: &str) -> Command {
    let mut curl = command("curl");
    let proto = if url.starts_with("file://") { "=file" } else { "=https" };
    curl.args(["--proto", proto, "--proto-redir", "=https"]);
    curl
}

pub fn check() -> Option<Release> {
    let now = now();
    let (at, known) = parse_state(&config::load(config::File::Update));
    let installable = asset_name().is_some();
    let waiting_for_files = !known.version.is_empty() && known.asset.is_none() && installable;
    let latest = if at <= now && now - at < if waiting_for_files { HOUR } else { DAY } {
        known
    } else if let Ok(found) = fetch() {
        config::keep(config::File::Update, &state_text(now, &found));
        found
    } else {
        known
    };
    is_new(&latest).then(|| only_if_installable(latest, installable))
}

pub fn check_now() -> Result<Release, Silence> {
    let found = fetch()?;
    config::keep(config::File::Update, &state_text(now(), &found));
    Ok(found)
}

pub fn is_new(release: &Release) -> bool {
    newer(env!("CARGO_PKG_VERSION"), &release.version)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn only_if_installable(release: Release, installable: bool) -> Release {
    if installable { release } else { Release { asset: None, ..release } }
}

fn fetch() -> Result<Release, Silence> {
    let url = api_url();
    let out = curl(&url)
        .args(["-fsSL", "--max-time", "10", "-A", "stacks", "-H", "Accept: application/vnd.github+json"])
        .arg(&url)
        .stdin(Stdio::null())
        .output()
        .map_err(|_| Silence::NoCurl)?;
    if !out.status.success() {
        return Err(Silence::of(out.status.code(), &String::from_utf8_lossy(&out.stderr)));
    }
    release_of(&String::from_utf8_lossy(&out.stdout), asset_name()).ok_or(Silence::Unreadable)
}

#[cfg(windows)]
fn installed_app() -> Option<PathBuf> {
    std::env::current_exe().ok().filter(|exe| exe.with_file_name("unins000.exe").is_file())
}

#[cfg(target_os = "macos")]
fn installed_app() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).map(PathBuf::from)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn installed_app() -> Option<PathBuf> {
    None
}

fn asset_name() -> Option<&'static str> {
    let name = if cfg!(windows) { "stacks-windows-x86_64-setup.exe" } else { "stacks-macos.dmg" };
    installed_app().filter(|_| has_key(KEYS)).map(|_| name)
}

fn release_of(json: &str, asset: Option<&str>) -> Option<Release> {
    let release: serde_json::Value = serde_json::from_str(json).ok()?;
    let flag = |key| release[key].as_bool().unwrap_or(false);
    if flag("draft") || flag("prerelease") {
        return None;
    }
    let version = release["tag_name"].as_str()?.trim_start_matches('v').to_string();
    let url = |name: &str| {
        let found = release["assets"].as_array()?.iter().find(|a| a["name"] == name)?;
        found["browser_download_url"].as_str().map(String::from)
    };
    let signed = |name: &&str| url(&format!("{name}{}", install::SIGNED)).is_some();
    Some(Release { version, asset: asset.filter(signed).and_then(url) })
}

fn newer(current: &str, latest: &str) -> bool {
    let parts = |v: &str| -> Option<Vec<u64>> {
        let parts: Vec<u64> = v.trim().split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
        (parts.len() == 3).then_some(parts)
    };
    matches!((parts(current), parts(latest)), (Some(c), Some(l)) if l > c)
}

fn parse_state(text: &str) -> (u64, Release) {
    let mut lines = text.lines().map(str::trim);
    let at = lines.next().and_then(|l| l.parse().ok()).unwrap_or(0);
    let version = lines.next().unwrap_or_default().to_string();
    let asset = lines.next().filter(|l| !l.is_empty()).map(String::from);
    (at, Release { version, asset })
}

fn state_text(at: u64, release: &Release) -> String {
    format!("{at}\n{}\n{}\n", release.version, release.asset.as_deref().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = r#"{"tag_name": "v0.2.0", "draft": false, "prerelease": false, "assets": [
        {"name": "stacks-x86_64.pkg.tar.zst", "browser_download_url": "https://x/stacks-x86_64.pkg.tar.zst"},
        {"name": "stacks-macos.dmg", "browser_download_url": "https://x/stacks-macos.dmg"},
        {"name": "stacks-macos.dmg.sig", "browser_download_url": "https://x/stacks-macos.dmg.sig"}]}"#;

    #[test]
    fn the_feed_override_is_local_or_https() {
        assert!(local_or_https("file:///C:/feed/latest.json") && local_or_https("https://x/y.json"));
        assert!(!local_or_https("http://x/y.json") && !local_or_https("ftp://x") && !local_or_https(""));
    }

    #[test]
    fn only_the_projects_releases_are_trusted() {
        let ok = format!("{}/releases/download/v1/stacks.exe", env!("CARGO_PKG_REPOSITORY"));
        assert!(trusted(&ok));
        assert!(!trusted("http://evil/releases/download/x") && !trusted("https://evil/stacks.exe"));
        assert!(!trusted("file:///tmp/stacks.exe") || std::env::var("STACKS_RELEASES_API").is_ok());
    }

    #[test]
    fn tells_why_there_is_no_answer() {
        let of = |code, status: &str| Silence::of(Some(code), &format!("curl: ({code}) {status}"));
        assert_eq!(of(22, "The requested URL returned error: 404"), Silence::None);
        assert_eq!(of(22, "The requested URL returned error: 403"), Silence::Refused);
        assert_eq!(of(6, "Could not resolve host: api.github.com"), Silence::Offline);
        assert_eq!(of(28, "Connection timed out after 10404 milliseconds"), Silence::Offline);
        assert_eq!(Silence::of(None, ""), Silence::Offline);
    }

    #[test]
    fn reads_the_published_release() {
        let release = |asset| release_of(JSON, asset).unwrap();
        assert_eq!(release(None), Release { version: "0.2.0".into(), ..Default::default() });
        let dmg = release(Some("stacks-macos.dmg"));
        assert_eq!(dmg.asset.as_deref(), Some("https://x/stacks-macos.dmg"));
        assert_eq!(release(Some("stacks-x86_64.pkg.tar.zst")).asset, None, "it has no signature");
        assert_eq!(release(Some("stacks-windows-x86_64-setup.exe")).asset, None);
        assert_eq!(release_of(r#"{"tag_name": "0.3.1"}"#, Some("a")).unwrap().version, "0.3.1");
        assert_eq!(release_of(r#"{"tag_name": "v0.3.0-rc1", "prerelease": true}"#, None), None);
        assert_eq!(release_of(r#"{"tag_name": "v0.3.0", "draft": true}"#, None), None);
        assert_eq!(release_of(r#"{"message": "Not Found"}"#, None), None);
        assert_eq!(release_of("<html>", None), None);
    }

    #[test]
    fn keeps_the_file_only_for_an_installable_app() {
        let found = Release { version: "0.2.0".into(), asset: Some("https://x/a.dmg".into()) };
        assert_eq!(only_if_installable(found.clone(), true), found);
        assert_eq!(only_if_installable(found, false), Release { version: "0.2.0".into(), ..Default::default() });
    }

    #[test]
    fn only_trusts_release_files_of_this_repository() {
        let repo = env!("CARGO_PKG_REPOSITORY");
        assert!(trusted(&format!("{repo}/releases/download/v0.2.2/stacks-macos.dmg")));
        assert!(!trusted("http://github.com/thinkwithstacks/stacks/releases/download/v1/a"));
        assert!(!trusted(&format!("{repo}-evil/releases/download/v1/a")));
        assert!(!trusted("https://github.com/other/stacks/releases/download/v1/a"));
        assert!(!trusted("file:///tmp/a.pkg.tar.zst"));
    }

    #[test]
    fn compares_versions_as_numbers() {
        assert!(newer("0.1.9", "0.2.0"));
        assert!(newer("0.9.9", "0.10.0"));
        assert!(!newer("0.2.0", "0.2.0"));
        assert!(!newer("0.2.1", "0.2.0"));
        assert!(!newer("0.2.0", ""));
        assert!(!newer("0.2.0", "latest"));
        assert!(!newer("0.2.0", "0.3"));
    }

    #[test]
    fn reads_the_saved_check() {
        let found = Release { version: "0.2.0".into(), asset: Some("https://x/a.dmg".into()) };
        assert_eq!(parse_state(&state_text(1_730_000_000, &found)), (1_730_000_000, found));
        let bare = Release { version: "0.2.0".into(), ..Default::default() };
        assert_eq!(parse_state(&state_text(5, &bare)), (5, bare));
        assert_eq!(parse_state("1730000000\n0.2.0\n").1.version, "0.2.0");
        assert_eq!(parse_state(""), (0, Release::default()));
        assert_eq!(parse_state("not a number\n0.2.0").0, 0);
    }
}
