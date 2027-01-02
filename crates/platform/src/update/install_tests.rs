use std::fs;

use logic::release::{public_key, to_hex};

use super::*;
use crate::scratch::TempDir;

const OURS: [u8; 32] = [7; 32];
const THEIRS: [u8; 32] = [8; 32];
const IMAGE: &[u8] = b"a new version of Stacks";

struct Feed {
    dir: TempDir,
    url: String,
}

fn statement() -> Statement {
    Statement { version: "0.2.0".into(), file: "stacks-macos.dmg".into(), sha256: to_hex(&Sha256::digest(IMAGE)) }
}

fn feed(signed: &str, image: &[u8]) -> Feed {
    let dir = TempDir::new("update-feed");
    fs::create_dir(dir.join("to")).unwrap();
    fs::write(dir.join("stacks-macos.dmg"), image).unwrap();
    fs::write(dir.join("stacks-macos.dmg.sig"), signed).unwrap();
    let url = format!("file://{}", dir.join("stacks-macos.dmg").display());
    Feed { dir, url }
}

impl Feed {
    fn download(&self) -> Result<PathBuf, String> {
        download(&self.url, "0.2.0", &public_key(&OURS), &self.dir.join("to"))
    }

    fn refuses(&self, why: &str) {
        let said = self.download().unwrap_err();
        assert!(said.contains(why), "{said}");
    }
}

#[cfg(unix)]
#[test]
fn downloads_what_our_key_signed() {
    let file = feed(&statement().sign(&OURS), IMAGE).download();
    assert!(file.is_ok_and(|file| file.ends_with("to/stacks-macos.dmg")));
}

#[cfg(unix)]
#[test]
fn refuses_a_wrong_signature_before_the_download() {
    for signed in [statement().sign(&THEIRS), String::new(), "not a signature".into()] {
        let feed = feed(&signed, IMAGE);
        feed.refuses("signature is not the one of Stacks");
        assert!(!feed.dir.join("to/stacks-macos.dmg").exists());
    }
}

#[cfg(unix)]
#[test]
fn refuses_the_signature_of_another_version_or_file() {
    let older = Statement { version: "0.1.0".into(), ..statement() };
    let other = Statement { file: "stacks-sync.tar.gz".into(), ..statement() };
    for signed in [older.sign(&OURS), other.sign(&OURS)] {
        feed(&signed, IMAGE).refuses("signature is for another version");
    }
}

#[cfg(unix)]
#[test]
fn refuses_a_wrong_sum_and_a_download_cut_short() {
    let signed = statement().sign(&OURS);
    feed(&signed, b"another program").refuses("does not match its checksum");
    feed(&signed, &IMAGE[..IMAGE.len() / 2]).refuses("does not match its checksum");
}

#[cfg(unix)]
#[test]
fn a_download_that_fails_says_why() {
    let gone = feed(&statement().sign(&OURS), IMAGE);
    fs::remove_file(gone.dir.join("stacks-macos.dmg")).unwrap();
    assert!(gone.download().is_err_and(|why| why.contains("curl")));
    fs::remove_file(gone.dir.join("stacks-macos.dmg.sig")).unwrap();
    assert!(gone.download().is_err_and(|why| why.contains("curl")));
}

#[test]
fn refuses_a_download_that_does_not_match_its_checksum() {
    let dir = TempDir::new("update-sum");
    let file = dir.join("a");
    fs::write(&file, "abc").unwrap();
    let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    assert!(verify(&file, abc).is_ok());
    assert!(verify(&file, &abc.to_uppercase()).is_ok());
    assert!(verify(&file, "00").is_err());
}

#[cfg(unix)]
#[test]
fn downloads_into_a_private_folder() {
    use std::os::unix::fs::PermissionsExt;
    let (a, b) = (private_dir().unwrap(), private_dir().unwrap());
    assert_ne!(a, b);
    assert_eq!(fs::metadata(&a).unwrap().permissions().mode() & 0o777, 0o700);
    fs::remove_dir_all(&a).unwrap();
    fs::remove_dir_all(&b).unwrap();
}

#[test]
fn the_app_holds_a_key_to_check_updates_with() {
    assert!(logic::release::has_key(KEYS));
    assert_eq!(KEYS.lines().filter(|line| logic::release::has_key(line)).count(), KEYS.lines().count());
}

#[cfg(target_os = "macos")]
mod on_macos {
    use super::*;

    fn program(root: &Path) -> PathBuf {
        root.join("Stacks.app/Contents/MacOS/stacks")
    }

    fn write(root: &Path, text: &str) {
        fs::create_dir_all(program(root).parent().unwrap()).unwrap();
        fs::write(program(root), text).unwrap();
    }

    fn says(root: &Path) -> String {
        fs::read_to_string(program(root)).unwrap()
    }

    fn left(root: &Path) -> Vec<String> {
        fs::read_dir(root).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn stages_beside_the_app_then_takes_its_place() {
        let dir = TempDir::new("update-swap");
        let (folder, work) = (dir.join("Applications"), dir.join("work"));
        fs::create_dir(&work).unwrap();
        write(&dir.join("image"), "new one");
        write(&folder, "old one");
        let image = dir.join("new.dmg");
        run(Command::new("hdiutil")
            .args(["create", "-volname", "Stacks", "-format", "UDZO", "-srcfolder"])
            .arg(dir.join("image"))
            .arg(&image))
        .unwrap();
        let app = folder.join("Stacks.app");
        let staged = system::stage(&image, &work, &system::room(&app).unwrap()).unwrap();
        assert_eq!(says(&folder), "old one", "nothing changes before the app quits");
        Ready::of("0.2.0", &staged, &app).install(false).unwrap();
        assert_eq!(says(&folder), "new one");
        assert_eq!(left(&folder), ["Stacks.app"]);
    }

    #[test]
    fn a_damaged_image_leaves_the_app_alone() {
        let dir = TempDir::new("update-damaged");
        let (folder, work) = (dir.join("Applications"), dir.join("work"));
        fs::create_dir(&work).unwrap();
        write(&folder, "old one");
        fs::write(dir.join("bad.dmg"), "not a disk").unwrap();
        let staged = system::room(&folder.join("Stacks.app")).unwrap();
        assert!(system::stage(&dir.join("bad.dmg"), &work, &staged).is_err());
        system::discard(&staged);
        assert_eq!((says(&folder), left(&folder)), ("old one".into(), vec!["Stacks.app".into()]));
    }

    #[test]
    fn what_an_interrupted_update_left_is_cleared() {
        let dir = TempDir::new("update-left");
        write(&dir, "old one");
        write(&dir.join(".Stacks.app.part"), "half");
        write(&dir.join(".Stacks.app.new"), "older");
        let staged = system::room(&dir.join("Stacks.app")).unwrap();
        assert!(!staged.exists());
        system::discard(&staged);
        assert_eq!(left(&dir), ["Stacks.app"]);
    }

    #[test]
    fn a_folder_that_cannot_be_written_is_told() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TempDir::new("update-locked");
        write(&dir, "old one");
        let allow = |mode| fs::set_permissions(&*dir, fs::Permissions::from_mode(mode)).unwrap();
        allow(0o500);
        let refused = system::room(&dir.join("Stacks.app"));
        allow(0o700);
        assert!(refused.unwrap_err().contains("cannot write in"));
        assert_eq!(says(&dir), "old one");
    }

    #[test]
    fn an_app_that_moved_is_not_replaced() {
        let dir = TempDir::new("update-moved");
        let staged = dir.join(".Stacks.app.new");
        fs::create_dir(&staged).unwrap();
        assert!(Ready::of("0.2.0", &staged, &dir.join("Stacks.app")).install(false).is_err());
        assert!(staged.exists());
    }
}
