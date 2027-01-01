//! Letting a device in, and taking one off.

mod common;

use common::{Device, converge, path, place, two};
use futures::executor::block_on;
use sync::{
    SyncError,
    doors::{Bucket, KeyStore},
    log,
    pairing::{GOOD_MS, Invitation, Joining},
    testing::MemoryBucket,
};

fn invitation(host: &Device) -> String {
    host.engine().invite(place(), None).unwrap().to_text().unwrap()
}

/// Review focus 6.
#[test]
fn an_invitation_is_good_once_and_for_ten_minutes() {
    let desk = Device::first(&MemoryBucket::new());
    let held = desk.engine().invite(place(), None).unwrap();
    let text = held.to_text().unwrap();
    let parse = || Invitation::parse(&text, &desk.clock);
    block_on(Joining::ask(parse().unwrap(), "lap", &desk.bucket, &desk.chance)).unwrap();
    let again = block_on(Joining::ask(parse().unwrap(), "thief", &desk.bucket, &desk.chance));
    assert!(matches!(again, Err(SyncError::Pairing(_))));
    let guest = block_on(desk.engine().asked(&held)).unwrap().unwrap();
    desk.clock.advance(GOOD_MS + 1);
    assert!(matches!(block_on(desk.engine().admit(&held, &guest)), Err(SyncError::Pairing(_))));
    desk.clock.advance(GOOD_MS);
    assert!(matches!(parse(), Err(SyncError::Pairing(_))));
}

#[test]
fn an_invitation_holds_no_vault_key_and_survives_a_cut_line() {
    let desk = Device::first(&MemoryBucket::new());
    let text = invitation(&desk);
    assert!(text.len() < 900, "{}: too long for a picture", text.len());
    let (a, b) = text.split_at(100);
    assert!(Invitation::parse(&format!(" {a}\r\n  {b}\n"), &desk.clock).is_ok());
    for bad in ["", "stacks1:", "hello", &text[..200], &text.replace("stacks1", "stacks2")] {
        assert!(matches!(Invitation::parse(bad, &desk.clock), Err(SyncError::Pairing(_))));
    }
    let json = base64::Engine::decode(&base64::prelude::BASE64_URL_SAFE_NO_PAD, &text[8..]).unwrap();
    let key = serde_json::to_vec(&desk.secrets().keys[0].1).unwrap();
    assert!(!json.windows(key.len()).any(|w| w == key));
}

/// The number differs as soon as another device answered: that is what the user compares. Nothing that gives it is told
/// before the one device that can be let in is chosen.
#[test]
fn another_device_shows_another_number() {
    let desk = Device::first(&MemoryBucket::new());
    let made = desk.engine().invite(place(), None).unwrap();
    let text = made.to_text().unwrap();
    let parse = || Invitation::parse(&text, &desk.clock).unwrap();
    let thief = block_on(Joining::ask(parse(), "lap", &desk.bucket, &desk.chance)).unwrap();
    let find = |end: &str| desk.bucket.keys().into_iter().find(|name| name.ends_with(end));
    assert_eq!(find("/nonce"), None);
    let number = |joining: &Joining| block_on(joining.number(&desk.bucket, &desk.clock));
    let guest = block_on(desk.engine().asked(&made)).unwrap().unwrap();
    assert_eq!(number(&thief), Ok(Some(guest.number.clone())));
    // Another that takes its place once the nonce is known changes nothing: the first was chosen.
    desk.bucket.remove(&find("/ask").unwrap());
    let mine = block_on(Joining::ask(parse(), "lap", &desk.bucket, &desk.chance)).unwrap();
    assert_ne!(number(&mine), number(&thief));
    assert_eq!(block_on(desk.engine().asked(&made)), Ok(Some(guest)));
    // A nonce made to fit a number is not the one the code names.
    desk.bucket.put(&find("/nonce").unwrap(), &[7; 32]);
    assert!(matches!(number(&mine), Err(SyncError::Damaged(_))));
    // And only the device that made the code can choose.
    assert!(matches!(block_on(desk.engine().asked(&parse())), Err(SyncError::Pairing(_))));
}

/// Someone who has the bucket and the invitation, but is not the device that made it.
#[test]
fn a_grant_of_someone_else_is_refused() {
    let desk = Device::first(&MemoryBucket::new());
    let other = Device::first(&MemoryBucket::new());
    let text = invitation(&desk);
    let parse = || Invitation::parse(&text, &desk.clock).unwrap();
    let joining = block_on(Joining::ask(parse(), "lap", &desk.bucket, &desk.chance)).unwrap();
    assert!(block_on(joining.granted(&desk.bucket, &desk.clock)).unwrap().is_none());
    let grant = desk.bucket.keys().into_iter().find(|k| k.ends_with("/ask")).unwrap().replace("/ask", "/grant");
    block_on(desk.bucket.create(&grant, other.secrets().keys[0].1.to_vec())).unwrap();
    assert!(matches!(block_on(joining.granted(&desk.bucket, &desk.clock)), Err(SyncError::Damaged(_))));
}

/// Review focus 7.
#[test]
fn a_device_taken_off_reads_and_writes_nothing_more() {
    let (desk, lap) = two();
    let tab = Device::join(&desk, "tab", 3);
    desk.write("a.md", "a");
    converge(&[&desk, &lap, &tab]);
    let old = lap.secrets();
    block_on(desk.engine().revoke(lap.engine().me())).unwrap();
    desk.write("b.md", "b");
    converge(&[&desk, &tab]);
    assert_eq!(tab.folder.names(), ["a.md", "b.md"]);

    lap.write("c.md", "from a device taken off");
    assert_eq!(lap.try_pass(), Err(SyncError::Revoked));
    assert_eq!(lap.folder.names(), ["a.md", "c.md"]);
    // What came after is under a key it was not given.
    let keys = desk.secrets().keys.clone();
    assert_eq!(keys.len(), 2);
    assert!(old.keys.iter().all(|(epoch, _)| *epoch == 1));
    let piece = desk.state.saved().rows[&path("b.md")].there().unwrap().pieces[0].clone();
    assert_eq!(piece.epoch, 2);
    // A device that joins later reads what was written under both keys.
    let new = Device::join(&tab, "new", 4);
    converge(&[&desk, &tab, &new]);
}

/// It still has its token and its old keys, and takes the next number with an entry of its own.
#[test]
fn what_a_device_taken_off_puts_in_the_log_changes_nothing() {
    let (desk, lap) = two();
    desk.write("a.md", "a");
    converge(&[&desk, &lap]);
    let (secrets, before) = (lap.secrets(), lap.state.saved());
    block_on(desk.engine().revoke(lap.engine().me())).unwrap();
    let head = desk.state.saved().head;
    let identity = sync::crypto::identity::Identity::of(&secrets.identity);
    let file = log::FileChange { path: path("a.md"), was: None, now: None, more: Default::default() };
    let entry = log::Entry {
        seq: head.seq + 1,
        prev: head.chain,
        epoch: before.roster.epoch,
        device: identity.id,
        at: 0,
        salt: None,
        files: vec![file],
        admit: None,
        revoke: None,
        more: Default::default(),
    };
    let bytes = log::write(&entry, &secrets, &identity, &lap.chance).unwrap();
    desk.bucket.put(&log::key(&secrets.vault, entry.seq), &bytes);
    desk.write("b.md", "b");
    desk.pass();
    assert_eq!(desk.folder.names(), ["a.md", "b.md"]);
    assert_eq!(desk.state.saved().head.seq, head.seq + 2);
}

/// Killed anywhere between the yes and the keys, the same yes done again ends the work.
#[test]
fn letting_a_device_in_can_be_done_again() {
    for cut in 0..6 {
        let desk = Device::first(&MemoryBucket::new());
        desk.write("a.md", "a");
        desk.pass();
        let lap = Device::first(&MemoryBucket::new());
        let made = desk.engine().invite(place(), None).unwrap();
        let sent = Invitation::parse(&made.to_text().unwrap(), &desk.clock).unwrap();
        let joining = block_on(Joining::ask(sent, "lap", &desk.bucket.another(), &lap.chance)).unwrap();
        let guest = block_on(desk.engine().asked(&made)).unwrap().unwrap();
        let mut engine = desk.engine();
        desk.power.cut_after(cut);
        let _ = block_on(engine.admit(&made, &guest));
        desk.power.restore();
        block_on(desk.engine().admit(&made, &guest)).unwrap();
        let secrets = block_on(joining.granted(&desk.bucket, &desk.clock)).unwrap().unwrap();
        lap.keys.keep(&secrets).unwrap();
        assert_eq!(desk.state.saved().roster.members.len(), 2, "cut after {cut}");
    }
}

/// It still has its token: it deletes the entry that took it off, and writes on. A device that reads the log from its
/// start holds the newer key, and is not fooled.
#[test]
fn a_device_taken_off_cannot_undo_it_for_one_that_starts_again() {
    let (desk, lap) = two();
    let tab = Device::join(&desk, "tab", 3);
    desk.write("a.md", "a");
    converge(&[&desk, &lap, &tab]);
    let secrets = desk.secrets();
    block_on(desk.engine().revoke(lap.engine().me())).unwrap();
    desk.pass();
    tab.pass();
    let head = desk.state.saved().head.seq;
    assert!(desk.bucket.remove(&log::key(&secrets.vault, head)));
    for name in desk.bucket.keys().into_iter().filter(|name| name.contains("/snap")) {
        desk.bucket.remove(&name);
    }
    lap.write("a.md", "forged");
    lap.pass();
    assert_eq!(tab.try_pass(), Err(SyncError::WentBack));
    tab.state.forget_everything();
    assert_eq!(tab.try_pass(), Err(SyncError::WentBack));
    assert_eq!(tab.folder.text("a.md").unwrap(), "a");
}

/// The same, by writing anything over that entry. What the others wrote since is under a key it brought.
#[test]
fn an_overwritten_removal_is_noticed_by_those_who_missed_it() {
    let (desk, lap) = two();
    let tab = Device::join(&desk, "tab", 3);
    desk.write("a.md", "a");
    converge(&[&desk, &lap, &tab]);
    block_on(desk.engine().revoke(lap.engine().me())).unwrap();
    let head = desk.state.saved().head.seq;
    desk.write("a.md", "written since");
    desk.pass();
    desk.bucket.put(&log::key(&desk.secrets().vault, head), b"anything");
    assert_eq!(tab.try_pass(), Err(SyncError::WentBack));
    assert_eq!(tab.folder.text("a.md").unwrap(), "a");
}

/// The same, but in the place of that entry it puts a removal of its own, which has the same number of key.
#[test]
fn a_device_taken_off_cannot_take_off_the_one_that_did_it() {
    let (desk, lap) = two();
    let tab = Device::join(&desk, "tab", 3);
    desk.write("a.md", "a");
    converge(&[&desk, &lap, &tab]);
    let secrets = desk.secrets();
    block_on(desk.engine().revoke(lap.engine().me())).unwrap();
    desk.pass();
    tab.pass();
    let head = desk.state.saved().head.seq;
    assert!(desk.bucket.remove(&log::key(&secrets.vault, head)));
    for name in desk.bucket.keys().into_iter().filter(|name| name.contains("/snap")) {
        desk.bucket.remove(&name);
    }
    lap.write("a.md", "forged");
    lap.pass();
    block_on(lap.engine().revoke(desk.engine().me())).unwrap();
    tab.state.forget_everything();
    assert_eq!(tab.try_pass(), Err(SyncError::WentBack));
    assert_eq!(tab.folder.text("a.md").unwrap(), "a");
}
