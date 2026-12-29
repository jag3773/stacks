//! The tablet folder and the commands, on this computer.

use std::time::{Duration, Instant};

use host::Computer;
use library::roundtrip::TabletHost;

use super::*;

#[test]
fn a_file_is_replaced_only_while_it_is_the_one_known() {
    let dir = TempDir::new("tablet");
    let host = Computer::new(&dir);
    let file = host.join(dir.to_str().unwrap(), "a b.pdf");
    assert_eq!(host.stat(&file), None);
    assert_eq!(host.write_file(&file, b"one", None), Ok(true));
    assert_eq!(host.write_file(&file, b"two", None), Ok(false), "a file came in between");
    let known = host.stat(&file).unwrap();
    assert_eq!(known.size, 3);
    fs::write(&file, "theirs").unwrap();
    assert_eq!(host.write_file(&file, b"two", Some(known)), Ok(false));
    assert_eq!(host.read_file(&file), Ok(b"theirs".to_vec()));
    assert_eq!(host.write_file(&file, b"two", host.stat(&file)), Ok(true));
    assert_eq!(host.read_file(&file), Ok(b"two".to_vec()));
    fs::remove_file(&file).unwrap();
    assert_eq!(host.write_file(&file, b"x", Some(known)), Ok(false), "it left");
    assert!(host.write_file(&host.join(&file, "no/folder.pdf"), b"x", None).is_err());
    assert_eq!(fs::read_dir(&*dir).unwrap().count(), 0, "nothing staged is left");
}

#[test]
fn a_folder_lists_its_files_only() {
    let dir = TempDir::new("tablet-list");
    let host = Computer::new(&dir);
    put(&dir, "b.pdf", "");
    put(&dir, "a.pdf", "");
    put(&dir, "sub/c.pdf", "");
    let folder = dir.to_str().unwrap();
    assert_eq!(host.list(folder), Ok(vec!["a.pdf".to_string(), "b.pdf".to_string()]));
    assert!(host.is_directory(folder) && !host.is_directory(&host.join(folder, "a.pdf")));
    assert_eq!(host.stat(&host.join(folder, "sub")), None);
    assert!(host.list(&host.join(folder, "gone")).is_err());
}

#[test]
fn a_private_folder_comes_and_goes_and_another_is_never_removed() {
    let dir = TempDir::new("tablet-temp");
    let host = Computer::new(&dir);
    let private = host.temp_dir().unwrap();
    fs::write(host.join(&private, "a.pdf"), "x").unwrap();
    host.remove_dir(&private);
    host.remove_dir(dir.to_str().unwrap());
    assert!(!Path::new(&private).exists() && dir.exists());
}

#[cfg(unix)]
#[test]
fn a_command_runs_in_the_vault_with_its_paths_quoted_and_a_limit() {
    let dir = TempDir::new("tablet-run");
    let host = Computer::new(&dir);
    put(&dir, "it's $(touch pwned).pdf", "content");
    let command = format!("cat {}; echo no >&2; exit 2", host.quote("it's $(touch pwned).pdf"));
    assert_eq!(block_on(host.run(&command, 20_000)), Ok((Some(2), "contentno\n".into())));
    assert_eq!(fs::read_dir(&*dir).unwrap().count(), 1);
    let start = Instant::now();
    assert_eq!(block_on(host.run("sleep 30", 200)), Ok((None, String::new())));
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_wait_waits() {
    let start = Instant::now();
    block_on(Computer::new(Path::new(".")).wait(30));
    assert!(start.elapsed() >= Duration::from_millis(30));
}
