use futures::executor::block_on;
use platform::scratch::TempDir;

use super::*;

#[test]
fn an_object_is_written_once_and_read_back_whole_or_in_part() {
    let root = TempDir::new("bucket");
    let bucket = FolderBucket::open(&root).unwrap();
    let create = |key: &str, text: &str| block_on(bucket.create(key, text.as_bytes().to_vec()));
    let read = |key: &str, part, max| block_on(bucket.read(key, part, max));
    assert_eq!(create("v/log/01", "0123456789"), Ok(Created::New));
    assert_eq!(create("v/log/01", "other"), Ok(Created::Taken));
    assert_eq!(read("v/log/01", None, 10), Ok(Some(b"0123456789".to_vec())));
    assert_eq!(read("v/log/01", Some((3, 4)), 4), Ok(Some(b"3456".to_vec())));
    // Cut short by the end, as a server cuts it: the caller asked for what is not there.
    assert_eq!(read("v/log/01", Some((8, 4)), 4), Ok(Some(b"89".to_vec())));
    assert_eq!(read("v/log/01", Some((50, 4)), 4), Ok(Some(Vec::new())));
    assert_eq!(read("v/log/01", None, 9), Err(BucketError::TooLarge));
    assert_eq!(read("v/log/01", Some((0, u64::MAX)), 9), Err(BucketError::TooLarge));
    assert_eq!(read("v/log/02", None, 9), Ok(None));
    assert_eq!(block_on(bucket.delete("v/log/01")), Ok(()));
    assert_eq!(block_on(bucket.delete("v/log/01")), Ok(()));
    assert_eq!(read("v/log/01", None, 10), Ok(None));
    assert_eq!(fs::read_dir(root.join("v/log")).unwrap().count(), 0, "nothing staged is left");
}

#[test]
fn names_are_listed_in_the_order_of_their_text() {
    let root = TempDir::new("bucket-list");
    let bucket = FolderBucket::open(&root).unwrap();
    let mut keys = vec!["v/a/1", "v/a/2", "v/a-b", "v/a0", "v/b", "v/log/0000000009", "v/log/0000000010", "w/x"];
    for key in &keys {
        block_on(bucket.create(key, vec![1])).unwrap();
    }
    // Not objects: what a system or a killed write leaves.
    fs::write(root.join("v/.DS_Store"), "x").unwrap();
    fs::write(root.join("v/.stacks-1-1.tmp"), "x").unwrap();
    keys.sort();
    let list = |prefix: &str, max| block_on(bucket.list(prefix, max)).unwrap();
    assert_eq!(list("", 99), keys);
    assert_eq!(list("v/a", 99), ["v/a-b", "v/a/1", "v/a/2", "v/a0"]);
    assert_eq!(list("v/a", 2), ["v/a-b", "v/a/1"]);
    assert_eq!(list("v/log/", 99), ["v/log/0000000009", "v/log/0000000010"]);
    assert_eq!(list("v/log/00000000", 1), ["v/log/0000000009"]);
    assert!(list("none/", 9).is_empty() && list("v/b/", 9).is_empty() && list("v/", 0).is_empty());
}

#[test]
fn no_key_leads_out_of_the_folder() {
    let root = TempDir::new("bucket-keys");
    fs::create_dir(root.join("in")).unwrap();
    fs::write(root.join("secret"), "x").unwrap();
    let bucket = FolderBucket::open(&root.join("in")).unwrap();
    for key in ["../secret", "/etc/passwd", "a/../../secret", "a//b", "", "a/", "a b", "é", "C:/x", "a\\b", ".", "a\0"]
    {
        assert!(matches!(block_on(bucket.create(key, vec![1])), Err(BucketError::Other(_))), "{key:?}");
        assert!(block_on(bucket.read(key, None, 9)).is_err(), "{key:?}");
        assert!(block_on(bucket.delete(key)).is_err(), "{key:?}");
    }
    assert!(block_on(bucket.list("../", 9)).is_err() && block_on(bucket.list("../s", 9)).is_err());
    assert_eq!(fs::read_dir(root.join("in")).unwrap().count(), 0);
    assert!(root.join("secret").exists());
}

#[test]
fn a_disk_unplugged_is_neither_an_empty_bucket_nor_made_again() {
    let root = TempDir::new("bucket-gone");
    let disk = root.join("usb");
    assert_eq!(FolderBucket::open(&disk).err(), Some(BucketError::NoBucket));
    fs::create_dir(&disk).unwrap();
    let bucket = FolderBucket::open(&disk).unwrap();
    block_on(bucket.create("a/b", vec![1])).unwrap();
    let away = root.join("away");
    fs::rename(&disk, &away).unwrap();
    let gone = |e: BucketError| assert!(e.passes(), "{e:?}");
    let all_gone = || {
        gone(block_on(bucket.create("a/b", vec![1])).unwrap_err());
        gone(block_on(bucket.read("a/b", None, 9)).unwrap_err());
        gone(block_on(bucket.list("a/", 9)).unwrap_err());
        gone(block_on(bucket.delete("a/b")).unwrap_err());
    };
    all_gone();
    assert!(!disk.exists());
    // What is left where a disk was mounted.
    fs::create_dir(&disk).unwrap();
    all_gone();
    fs::remove_dir(&disk).unwrap();
    fs::rename(&away, &disk).unwrap();
    assert_eq!(block_on(bucket.read("a/b", None, 9)), Ok(Some(vec![1])));
}

/// A process that no longer runs staged it an hour ago.
#[test]
fn what_a_killed_write_left_is_removed_when_the_bucket_opens() {
    let root = TempDir::new("bucket-killed");
    fs::create_dir_all(root.join("v/data")).unwrap();
    let left = root.join(format!("v/data/.stacks-{}-1.tmp", i32::MAX - 7));
    fs::write(&left, "half").unwrap();
    let hour = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    fs::File::options().write(true).open(&left).unwrap().set_modified(hour).unwrap();
    FolderBucket::open(&root).unwrap();
    assert!(!left.exists());
}
