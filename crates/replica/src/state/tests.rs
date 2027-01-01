use std::{
    io::{BufRead, BufReader},
    process::{Command, Stdio},
    time::Instant,
};

use platform::scratch::TempDir;
use sync::{
    Hash, Head, Member, ObjectName, Piece, Roster, Version,
    model::{Claim, Local, Look, Remote, Row},
};

use super::*;

fn path(s: &str) -> VaultPath {
    VaultPath::new(s).unwrap()
}

fn hash(n: u64) -> Hash {
    let mut bytes = [0; 32];
    bytes[..8].copy_from_slice(&n.to_be_bytes());
    Hash(bytes)
}

fn piece(n: u64) -> Piece {
    Piece { id: hash(n), object: ObjectName([n as u8; 16]), at: n, len: 4096, epoch: 1 }
}

/// A row with everything in it.
fn row(n: u64) -> Row {
    let version = Version { hash: hash(n), size: n, mtime: -5, pieces: vec![piece(n)] };
    let look = Look { size: n, mtime_ns: i64::MIN, inode: u64::MAX };
    Row {
        local: Some(Local { look, hash: hash(n), settled: true }),
        agreed: Some(version.clone()),
        remote: Some(Remote { version: Some(version), was: Some(hash(1)), seq: n, device: hash(2), at: 7 }),
        left_out: true,
        buried: true,
    }
}

fn head(seq: u64) -> Head {
    Head { seq, chain: hash(seq) }
}

fn rows(rows: impl IntoIterator<Item = (VaultPath, Row)>) -> Changes {
    Changes { rows: rows.into_iter().collect(), ..Changes::default() }
}

fn load(file: &Path) -> Saved {
    SavedState::open(file).unwrap().load().unwrap()
}

#[test]
fn what_is_saved_is_loaded_by_the_next_run() {
    let root = TempDir::new("state");
    let file = root.join("new/folder/sync.sqlite");
    let mut state = SavedState::open(&file).unwrap();
    assert_eq!(state.load(), Ok(Saved::default()));
    let member =
        Member { id: hash(3), name: "é\"\n".into(), sign: "s".into(), kem: "k".into(), since: 1, until: None };
    let claim = |seq| Claim { seq, object: hash(seq) };
    let all = Changes {
        head: Some(head(u64::MAX)),
        roster: Some(Roster { epoch: 2, members: vec![member] }),
        rows: vec![(path("a/é.md"), row(1)), (path("b"), row(2)), (path(".git/HEAD"), row(3))],
        claims: Some(vec![claim(4)]),
        sent: vec![piece(2), piece(1)],
        clear_sent: false,
    };
    state.save(&all).unwrap();
    let mut expected = Saved {
        head: all.head.unwrap(),
        roster: all.roster.clone().unwrap(),
        rows: all.rows.iter().cloned().collect(),
        claims: vec![claim(4)],
        sent: vec![piece(2), piece(1)],
    };
    assert_eq!(state.load().as_ref(), Ok(&expected));
    drop(state);
    assert_eq!(load(&file), expected);

    // Only what is named changes; an empty row is forgotten.
    let mut state = SavedState::open(&file).unwrap();
    let some = Changes {
        claims: Some(vec![]),
        sent: vec![piece(3)],
        ..rows([(path("b"), Row::default()), (path("c"), row(5))])
    };
    state.save(&some).unwrap();
    state.save(&Changes { head: Some(head(9)), ..Changes::default() }).unwrap();
    expected.head = head(9);
    expected.claims.clear();
    expected.rows.remove(&path("b"));
    expected.rows.insert(path("c"), row(5));
    expected.sent.push(piece(3));
    assert_eq!(state.load().as_ref(), Ok(&expected));
    state.save(&Changes { clear_sent: true, sent: vec![piece(8)], ..Changes::default() }).unwrap();
    expected.sent = vec![piece(8)];
    drop(state);
    assert_eq!(load(&file), expected);
}

#[test]
fn a_save_that_fails_halfway_writes_nothing() {
    let root = TempDir::new("state-half");
    let file = root.join("sync.sqlite");
    let mut state = SavedState::open(&file).unwrap();
    state.save(&Changes { head: Some(head(1)), sent: vec![piece(1)], ..rows([(path("a"), row(1))]) }).unwrap();
    let before = state.load().unwrap();
    state
        .db
        .execute_batch("CREATE TEMP TRIGGER no BEFORE INSERT ON sent BEGIN SELECT raise(ABORT, 'full'); END")
        .unwrap();
    let all = Changes { head: Some(head(2)), sent: vec![piece(2)], clear_sent: true, ..rows([(path("a"), row(2))]) };
    assert!(state.save(&all).is_err());
    assert_eq!(state.load(), Ok(before));
}

#[test]
fn a_damaged_file_is_put_aside_and_the_state_starts_empty() {
    let root = TempDir::new("state-damaged");
    type Damage<'a> = (&'a str, &'a dyn Fn(&Path));
    let damages: [Damage; 7] = [
        ("noise", &|file| fs::write(file, [7; 5000]).unwrap()),
        ("cut", &|file| fs::File::options().write(true).open(file).unwrap().set_len(5000).unwrap()),
        ("middle", &|file| {
            let mut bytes = fs::read(file).unwrap();
            bytes[4096..].fill(0xff);
            fs::write(file, bytes).unwrap();
        }),
        ("row", &|file| sql(file, "UPDATE paths SET row = '{\"agreed\":1}'")),
        ("path", &|file| sql(file, "UPDATE paths SET path = '../' || path")),
        ("table", &|file| sql(file, "DROP TABLE sent")),
        ("later", &|file| sql(file, "PRAGMA user_version = 99")),
    ];
    for (name, damage) in damages {
        let file = root.join(name).join("sync.sqlite");
        let many = (0..200).map(|n| (path(&format!("note {n}.md")), row(n)));
        SavedState::open(&file).unwrap().save(&rows(many)).unwrap();
        damage(&file);
        let mut state = SavedState::open(&file).unwrap();
        assert_eq!(state.load(), Ok(Saved::default()), "{name}");
        // It works again at once, and the next time.
        state.save(&rows([(path("a"), row(1))])).unwrap();
        drop(state);
        assert_eq!(load(&file).rows.len(), 1, "{name}");
        assert!(file.with_file_name("sync.sqlite.damaged").is_file(), "{name}");
        SavedState::forget(&file).unwrap();
        assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 0, "{name}");
        assert_eq!(load(&file), Saved::default(), "{name}");
        SavedState::forget(&root.join("none/sync.sqlite")).unwrap();
    }
}

fn sql(file: &Path, what: &str) {
    Connection::open(file).unwrap().execute_batch(what).unwrap();
}

/// Only what is surely damaged is put aside.
#[test]
fn a_file_that_cannot_be_opened_is_an_error_and_stays() {
    let root = TempDir::new("state-closed");
    let file = root.join("sync.sqlite");
    fs::create_dir(&file).unwrap();
    assert!(SavedState::open(&file).is_err());
    assert!(file.is_dir());
}

/// `stacks-sync status`, while the service runs.
#[test]
fn it_can_be_read_while_a_program_syncs() {
    let root = TempDir::new("state-two");
    let file = root.join("sync.sqlite");
    assert_eq!(SavedState::peek(&file), Ok(None));
    assert!(!file.exists());
    let mut first = SavedState::open(&file).unwrap();
    first.save(&rows([(path("a"), row(1))])).unwrap();
    assert_eq!(SavedState::peek(&file).unwrap().unwrap().rows.len(), 1);
    first.save(&rows([(path("b"), row(1))])).unwrap();
    assert_eq!(SavedState::peek(&file).unwrap().unwrap().rows.len(), 2);
    drop(first);
    assert_eq!(SavedState::peek(&file).unwrap().unwrap().rows.len(), 2);
    fs::write(&file, "not a database, and left as it is").unwrap();
    assert!(SavedState::peek(&file).is_err());
    assert!(fs::read(&file).unwrap().starts_with(b"not a database"));
}

#[test]
fn the_state_is_beside_the_index_and_never_in_the_vault() {
    let root = TempDir::new("state-place");
    let _guard = config::isolate(&root);
    let vault = root.join("vault");
    fs::create_dir(&vault).unwrap();
    let place = SavedState::place(&vault).unwrap();
    assert!(place.starts_with(config::cache_dir()));
    // `store` names the folder by the same rule.
    store::index::Index::open(&store::Vault::open(&vault).unwrap(), &config::cache_dir()).unwrap();
    assert!(place.with_file_name("index.sqlite").is_file(), "{place:?}");
    assert!(SavedState::place(&root).is_err(), "this vault holds the cache");
}

/// The size of the reference vault, several times over.
#[test]
fn twenty_five_thousand_files_load_quickly() {
    let root = TempDir::new("state-many");
    let file = root.join("sync.sqlite");
    let many = (0..25_000).map(|n| (path(&format!("Folder {}/A note of some length {n}.md", n % 100)), row(n)));
    let start = Instant::now();
    SavedState::open(&file).unwrap().save(&rows(many)).unwrap();
    let saved = start.elapsed();
    let start = Instant::now();
    assert_eq!(load(&file).rows.len(), 25_000);
    eprintln!("saved in {saved:?}, loaded in {:?}", start.elapsed());
    assert!(start.elapsed() < Duration::from_secs(10));
}

/// Tells the child which file to write. The child is this very test, run again.
const CHILD: &str = "STACKS_STATE_CHILD";

/// Each save moves the head and one row together, so a mix would show.
#[test]
fn a_kill_loses_nothing_that_was_saved_and_leaves_no_half() {
    if let Some(file) = std::env::var_os(CHILD) {
        let mut state = SavedState::open(Path::new(&file)).unwrap();
        let next = state.load().unwrap().head.seq + 1;
        // Killed long before the end, which is there for a parent that died first.
        for n in next..next + 100_000 {
            state.save(&Changes { head: Some(head(n)), ..rows([(path("a"), row(n))]) }).unwrap();
            println!("\nsaved {n}");
        }
        return;
    }
    let root = TempDir::new("state-kill");
    let file = root.join("sync.sqlite");
    let mut last = 0;
    for round in 1..=12u64 {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "state::tests::a_kill_loses_nothing_that_was_saved_and_leaves_no_half", "--nocapture"])
            .env(CHILD, &file)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok);
        let mut said = |line: String| line.strip_prefix("saved ").and_then(|n| n.parse::<u64>().ok());
        last = lines.by_ref().filter_map(&mut said).nth(round as usize % 5).expect("the child saves");
        std::thread::sleep(Duration::from_micros(round * 137));
        child.kill().unwrap();
        last = lines.filter_map(said).last().unwrap_or(last);
        child.wait().unwrap();
        // The next child, and this, open what the kill left.
        let saved = load(&file);
        assert!(saved.head.seq == last || saved.head.seq == last + 1, "{} after {last}", saved.head.seq);
        assert_eq!(saved.rows[&path("a")], row(saved.head.seq));
    }
    assert!(last > 12);
}
