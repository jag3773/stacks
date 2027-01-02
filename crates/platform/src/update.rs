use std::{
    fs::{DirBuilder, File},
    io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

use sha2::{Digest, Sha256};

use super::config;
use crate::command;
use logic::lang::tr;

const DAY: u64 = 24 * 3600;
const HOUR: u64 = 3600;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Release {
    pub version: String,
    pub asset: Option<String>,
    pub sha256: Option<String>,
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
    if installable { release } else { Release { asset: None, sha256: None, ..release } }
}

pub fn install(url: &str, sha256: Option<&str>) -> Result<(), String> {
    if cfg!(any(test, feature = "testing")) {
        return Err("no installation in tests".into());
    }
    if !trusted(url) {
        return Err(tr("untrusted download address", "adresse de téléchargement non fiable").into());
    }
    let Some(sha256) = sha256 else {
        return Err(tr("this release publishes no checksum", "cette version ne publie pas de somme de contrôle").into());
    };
    let dir = private_dir().map_err(|e| e.to_string())?;
    let name = url.rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or("stacks-update");
    let file = dir.join(name);
    let installed = run(curl(url).args(["-fL", "--max-time", "900", "-A", "stacks", "-o"]).arg(&file).arg(url))
        .and_then(|()| verify(&file, sha256))
        .and_then(|()| apply(&file));
    if installed.is_err() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    installed
}

fn private_dir() -> io::Result<PathBuf> {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    for n in 0..100 {
        let dir = std::env::temp_dir().join(format!("stacks-update-{}-{stamp:x}-{n}", std::process::id()));
        let builder = DirBuilder::new();
        #[cfg(unix)]
        let builder = {
            let mut builder = builder;
            std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
            builder
        };
        match builder.create(&dir) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            made => return made.map(|()| dir),
        }
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, tr("no free folder", "aucun dossier libre")))
}

fn verify(file: &Path, expected: &str) -> Result<(), String> {
    let mut hasher = Sha256::new();
    io::copy(&mut File::open(file).map_err(|e| e.to_string())?, &mut hasher).map_err(|e| e.to_string())?;
    if format!("{:x}", hasher.finalize()).eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err(tr(
            "the download does not match its checksum",
            "le fichier téléchargé ne correspond pas à sa somme de contrôle",
        )
        .into())
    }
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

fn run(command: &mut Command) -> Result<(), String> {
    let out = command.stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let message = String::from_utf8_lossy(&out.stderr);
    Err(message.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("failed").trim().to_string())
}

#[cfg(any(windows, target_os = "macos"))]
#[cfg(not(windows))]
fn relaunch(program: &str, args: &[&Path]) -> Result<(), String> {
    Command::new("sh")
        .args(["-c", r#"while kill -0 "$0" 2>/dev/null; do sleep 0.2; done; exec "$@""#])
        .arg(std::process::id().to_string())
        .arg(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|e| e.to_string())
}

#[cfg(windows)]
fn apply(file: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    Command::new(file)
        .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS", "/RELAUNCH=1"])
        .creation_flags(0x0000_0208)
        .stdin(Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|e| e.to_string())
}

#[cfg(windows)]
fn asset_name() -> Option<&'static str> {
    let exe = std::env::current_exe().ok()?;
    exe.with_file_name("unins000.exe").is_file().then_some("stacks-windows-x86_64-setup.exe")
}

#[cfg(target_os = "macos")]
fn app_bundle() -> Option<std::path::PathBuf> {
    std::env::current_exe().ok()?.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).map(Path::to_path_buf)
}

#[cfg(target_os = "macos")]
fn asset_name() -> Option<&'static str> {
    app_bundle().map(|_| "stacks-macos.dmg")
}

#[cfg(target_os = "macos")]
fn apply(file: &Path) -> Result<(), String> {
    let app = app_bundle().ok_or("not running from an app bundle")?;
    replace_app(file, &app)?;
    relaunch("open", &[&app])
}

#[cfg(target_os = "macos")]
fn replace_app(dmg: &Path, app: &Path) -> Result<(), String> {
    let dir = app.parent().ok_or("no parent folder")?;
    let (fresh, old) = (dir.join(".Stacks.app.new"), dir.join(".Stacks.app.old"));
    let mount = std::env::temp_dir().join(format!("stacks-update-mount-{}", std::process::id()));
    std::fs::create_dir_all(&mount).map_err(|e| e.to_string())?;
    run(Command::new("hdiutil")
        .args(["attach", "-nobrowse", "-readonly", "-noverify", "-mountpoint"])
        .arg(&mount)
        .arg(dmg))?;
    let swapped = (|| {
        let _ = std::fs::remove_dir_all(&fresh);
        let _ = std::fs::remove_dir_all(&old);
        run(Command::new("ditto").arg(mount.join("Stacks.app")).arg(&fresh))?;
        std::fs::rename(app, &old).map_err(|e| e.to_string())?;
        if let Err(e) = std::fs::rename(&fresh, app) {
            let _ = std::fs::rename(&old, app);
            return Err(e.to_string());
        }
        Ok(())
    })();
    let _ = run(Command::new("hdiutil").args(["detach", "-force"]).arg(&mount));
    let _ = std::fs::remove_dir(&mount);
    let _ = std::fs::remove_dir_all(&fresh);
    let _ = std::fs::remove_dir_all(&old);
    swapped
}

#[cfg(not(any(windows, target_os = "macos")))]
fn asset_name() -> Option<&'static str> {
    None
}

#[cfg(not(any(windows, target_os = "macos")))]
fn apply(_: &Path) -> Result<(), String> {
    Err("not supported on this system".into())
}

fn release_of(json: &str, asset: Option<&str>) -> Option<Release> {
    let release: serde_json::Value = serde_json::from_str(json).ok()?;
    let flag = |key| release[key].as_bool().unwrap_or(false);
    if flag("draft") || flag("prerelease") {
        return None;
    }
    let version = release["tag_name"].as_str()?.trim_start_matches('v').to_string();
    let found = asset.and_then(|name| release["assets"].as_array()?.iter().find(|a| a["name"] == name));
    let text = |key| found.and_then(|a| a[key].as_str());
    Some(Release {
        version,
        asset: text("browser_download_url").map(String::from),
        sha256: text("digest").and_then(|d| d.strip_prefix("sha256:")).map(String::from),
    })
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
    let mut optional = || lines.next().filter(|l| !l.is_empty()).map(String::from);
    let (asset, sha256) = (optional(), optional());
    (at, Release { version, asset, sha256 })
}

fn state_text(at: u64, release: &Release) -> String {
    let text = |value: &Option<String>| value.clone().unwrap_or_default();
    format!("{at}\n{}\n{}\n{}\n", release.version, text(&release.asset), text(&release.sha256))
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = r#"{"tag_name": "v0.2.0", "draft": false, "prerelease": false, "assets": [
        {"name": "stacks-x86_64.pkg.tar.zst", "browser_download_url": "https://x/stacks-x86_64.pkg.tar.zst"},
        {"name": "stacks-macos.dmg", "browser_download_url": "https://x/stacks-macos.dmg", "digest": "sha256:ab12"}]}"#;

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
        assert_eq!(dmg.sha256.as_deref(), Some("ab12"));
        assert_eq!(release(Some("stacks-x86_64.pkg.tar.zst")).sha256, None);
        assert_eq!(release(Some("stacks-windows-x86_64-setup.exe")).asset, None);
        assert_eq!(release_of(r#"{"tag_name": "0.3.1"}"#, Some("a")).unwrap().version, "0.3.1");
        assert_eq!(release_of(r#"{"tag_name": "v0.3.0-rc1", "prerelease": true}"#, None), None);
        assert_eq!(release_of(r#"{"tag_name": "v0.3.0", "draft": true}"#, None), None);
        assert_eq!(release_of(r#"{"message": "Not Found"}"#, None), None);
        assert_eq!(release_of("<html>", None), None);
    }

    #[test]
    fn keeps_the_file_only_for_an_installable_app() {
        let found =
            Release { version: "0.2.0".into(), asset: Some("https://x/a.dmg".into()), sha256: Some("ab12".into()) };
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
    fn refuses_a_download_that_does_not_match_its_checksum() {
        let dir = private_dir().unwrap();
        let file = dir.join("a");
        std::fs::write(&file, "abc").unwrap();
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(verify(&file, abc).is_ok());
        assert!(verify(&file, &abc.to_uppercase()).is_ok());
        assert!(verify(&file, "00").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn downloads_into_a_private_folder() {
        use std::os::unix::fs::PermissionsExt;
        let (a, b) = (private_dir().unwrap(), private_dir().unwrap());
        assert_ne!(a, b);
        assert_eq!(std::fs::metadata(&a).unwrap().permissions().mode() & 0o777, 0o700);
        std::fs::remove_dir_all(&a).unwrap();
        std::fs::remove_dir_all(&b).unwrap();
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
        let found =
            Release { version: "0.2.0".into(), asset: Some("https://x/a.dmg".into()), sha256: Some("ab12".into()) };
        assert_eq!(parse_state(&state_text(1_730_000_000, &found)), (1_730_000_000, found));
        let bare = Release { version: "0.2.0".into(), ..Default::default() };
        assert_eq!(parse_state(&state_text(5, &bare)), (5, bare));
        assert_eq!(parse_state("1730000000\n0.2.0\n").1.version, "0.2.0");
        assert_eq!(parse_state(""), (0, Release::default()));
        assert_eq!(parse_state("not a number\n0.2.0").0, 0);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn replaces_the_app_from_a_disk_image() {
        use crate::scratch::TempDir;
        use std::fs;
        let dir = TempDir::new("update-test");
        let program = |root: &Path| root.join("Stacks.app/Contents/MacOS/stacks");
        let write = |root: &Path, text: &str| {
            fs::create_dir_all(program(root).parent().unwrap()).unwrap();
            fs::write(program(root), text).unwrap();
        };
        write(&dir.join("image"), "new one");
        let dmg = dir.join("new.dmg");
        run(Command::new("hdiutil")
            .args(["create", "-volname", "Stacks", "-format", "UDZO", "-srcfolder"])
            .arg(dir.join("image"))
            .arg(&dmg))
        .unwrap();
        write(&dir.join("Applications"), "old one");
        let installed = dir.join("Applications/Stacks.app");
        replace_app(&dmg, &installed).unwrap();
        assert_eq!(fs::read_to_string(program(&dir.join("Applications"))).unwrap(), "new one");
        let left: Vec<_> = fs::read_dir(dir.join("Applications")).unwrap().flatten().collect();
        assert_eq!(left.len(), 1, "neither .new nor .old may be left");
        fs::write(dir.join("bad.dmg"), "not a disk").unwrap();
        assert!(replace_app(&dir.join("bad.dmg"), &installed).is_err());
        assert_eq!(fs::read_to_string(program(&dir.join("Applications"))).unwrap(), "new one");
    }
}
