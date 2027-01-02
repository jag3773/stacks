use std::io::Write;
use std::path::Path;
use std::{env, fs};

use logic::release::{Statement, from_hex, public_key, to_hex};
use sha2::{Digest, Sha256};

const SECRET: &str = "STACKS_UPDATE_KEY";
const KEYS: &str = include_str!("../../packaging/update-keys.txt");

pub fn new_key(to: &Path) -> Result<(), String> {
    let mut secret = [0; 32];
    getrandom::fill(&mut secret).map_err(|e| e.to_string())?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(to).map_err(|e| format!("{}: {e}", to.display()))?;
    writeln!(file, "{}", to_hex(&secret)).and_then(|()| file.sync_all()).map_err(|e| e.to_string())?;
    println!("{}", public_key(&secret));
    Ok(())
}

pub fn sign(file: &Path, version: &str) -> Result<(), String> {
    let secret = env::var(SECRET).ok().and_then(|text| from_hex(text.trim())).ok_or(format!("no key in {SECRET}"))?;
    let bytes = fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let name = file.file_name().and_then(|name| name.to_str()).ok_or("no file name")?;
    let signed = signed(&bytes, name, version, &secret, KEYS)?;
    let to = file.with_file_name(format!("{name}.sig"));
    fs::write(&to, signed).map_err(|e| format!("{}: {e}", to.display()))?;
    println!("signed {}", to.display());
    Ok(())
}

fn signed(bytes: &[u8], name: &str, version: &str, secret: &[u8; 32], keys: &str) -> Result<String, String> {
    let statement = Statement { version: version.into(), file: name.into(), sha256: to_hex(&Sha256::digest(bytes)) };
    let text = statement.sign(secret);
    match Statement::read(&text, keys) {
        Some(read) if read == statement => Ok(text),
        _ => Err(format!("the key in {SECRET} is not one of packaging/update-keys.txt: the app would refuse it")),
    }
}

#[test]
fn signs_only_with_a_key_that_the_app_knows() {
    let (ours, theirs) = ([7; 32], [8; 32]);
    let keys = public_key(&ours);
    let text = signed(b"image", "stacks-macos.dmg", "0.2.0", &ours, &keys).unwrap();
    assert_eq!(Statement::read(&text, &keys).unwrap().file, "stacks-macos.dmg");
    assert!(signed(b"image", "stacks-macos.dmg", "0.2.0", &theirs, &keys).is_err());
    assert!(signed(b"image", "stacks-macos.dmg", "0.2\nfile=x", &ours, &keys).is_err());
}

#[cfg(unix)]
#[test]
fn a_new_key_is_private_and_never_replaces_one() {
    use std::os::unix::fs::PermissionsExt;
    let to = env::temp_dir().join(format!("stacks-key-{}", std::process::id()));
    let _ = fs::remove_file(&to);
    new_key(&to).unwrap();
    assert_eq!(fs::metadata(&to).unwrap().permissions().mode() & 0o777, 0o600);
    let first = fs::read_to_string(&to).unwrap();
    assert!(from_hex::<32>(first.trim()).is_some());
    assert!(new_key(&to).is_err());
    assert_eq!(fs::read_to_string(&to).unwrap(), first);
    fs::remove_file(&to).unwrap();
}
