//! PDFs that are not what they seem, a disk that is full, and a server that never answers.

use std::time::{Duration, Instant};

use library::{
    automatic::Mode,
    merge::{merge, plan_merge},
};

use super::{
    journeys::{crossref, paper},
    *,
};

/// Cut at every place, with bytes changed, locked by a password, or not a PDF at all: filed or left, each is
/// still in the vault, whole.
#[test]
fn a_damaged_or_locked_pdf_is_never_lost() {
    if !made::pdfium() {
        return;
    }
    let good = paper(true);
    let (key, id) = ("00".repeat(32), "11".repeat(16));
    let lock = format!("/Encrypt << /Filter /Standard /V 1 /R 2 /O <{key}> /U <{key}> /P -4 >> /ID [<{id}> <{id}>]");
    let secret = made::PageOf { text: vec![made::text(72., 700., "Secret")], annots: vec![] };
    let mut files = vec![
        made::build_pdf(&[secret], &made::Options { trailer: &lock, ..Default::default() }),
        made::fixture("owner-password.pdf"),
        b"%PDF-1.7\nnothing more".to_vec(),
        b"<html>Please sign in</html>".to_vec(),
        Vec::new(),
        vec![0; 100_000],
    ];
    files.extend((1..8).map(|n| good[..good.len() * n / 8].to_vec()));
    files.extend((1..20).map(|n| {
        let mut bytes = good.clone();
        let at = bytes.len() * n / 20;
        bytes[at..at + 8].copy_from_slice(b"99999999");
        bytes
    }));
    let d = disk(&[]);
    for (n, bytes) in files.iter().enumerate() {
        put(&d.root, &format!("Inbox/f{n}.pdf"), bytes);
    }
    let shelf = d.shelf(&crossref());
    let mut said = Vec::new();
    let mut run = |mode| block_on(shelf.inbox.process_all(mode, |file, done| said.push(format!("{file}: {done:?}"))));
    run(Mode::Automatic).unwrap();
    // They have been there for a while: what is asked for is then filed as it is.
    let old = std::time::SystemTime::now() - Duration::from_secs(3600);
    for file in d.names().iter().filter(|name| name.starts_with("Inbox/")) {
        fs::File::options().write(true).open(d.root.join(file)).unwrap().set_modified(old).unwrap();
    }
    run(Mode::Asked).unwrap();
    let left: Vec<Vec<u8>> = d.visible().into_iter().filter(|(name, _)| name.ends_with(".pdf")).map(|f| f.1).collect();
    for (n, bytes) in files.iter().enumerate() {
        assert!(left.contains(bytes), "f{n}.pdf is lost\n{}", said.join("\n"));
    }
    assert_eq!(library::health::problem_count(&library::maintenance::check(&shelf.library).unwrap()), 0);
}

/// Four silent servers hold every place: the next request is told in its own time, not in theirs.
#[test]
fn servers_that_never_answer_do_not_hold_the_others_up() {
    let silent = server::serve(|_| None);
    let web = host::Web::new();
    let ask = |ms| library::traits::Request { url: silent.address.clone(), headers: vec![], timeout_ms: ms };
    use library::traits::Http;
    let held: Vec<_> = (0..4).map(|_| web.send(ask(19_000))).collect();
    let start = Instant::now();
    assert!(block_on(web.send(ask(300))).is_err());
    // Far more than it takes, even on a busy machine, and far less than the others last.
    assert!(start.elapsed() < Duration::from_secs(12), "{:?}", start.elapsed());
    drop(held);
}

const FULL: &str = "STACKS_HOST_FULL";

/// No file may grow over a megabyte, which a write learns half way, as on a full disk.
#[cfg(unix)]
#[test]
fn a_write_the_disk_has_no_room_for_changes_nothing() {
    let (one, two) = ("One. ".repeat(150_000), "Two. ".repeat(150_000));
    let note = |text: &str| format!("---\ncitekey: k\ndoi: 10.1000/k\n---\n{text}\n");
    let Some(root) = std::env::var_os(FULL) else {
        let root = TempDir::new("full");
        put(&root, "References/k.md", note(&one));
        put(&root, "References/l.md", note(&two));
        put(&root, "a.md", "small");
        let before = all_files(&root);
        let test = "hostile::a_write_the_disk_has_no_room_for_changes_nothing";
        // `ulimit -f` counts blocks of 512 bytes, and of 1024 in the old bash that is the `sh` of a Mac.
        let blocks = if cfg!(target_os = "macos") { 1024 } else { 2048 };
        let script = format!("trap '' XFSZ; ulimit -f {blocks}; exec \"$0\" --exact \"$1\" --nocapture");
        let mut command = std::process::Command::new("sh");
        command.args(["-c", &script]).arg(std::env::current_exe().unwrap()).arg(test);
        let done = command.env(FULL, &*root).output().unwrap();
        let said = String::from_utf8_lossy(&done.stdout).into_owned() + &String::from_utf8_lossy(&done.stderr);
        assert!(done.status.success() && said.contains("1 passed"), "{said}");
        let mut after = all_files(&root);
        after.retain(|name, _| !name.starts_with(".stacks/"));
        assert!(after == before, "{:?}", after.keys());
        return;
    };
    let (root, cache) = (Path::new(&root), TempDir::new("full-cache"));
    let index = Arc::new(VaultIndex::open_in(root, &cache).unwrap());
    // The index may have no room either: it is then behind, and nothing else.
    println!("{:?}", index.catch_up());
    let shelf = Shelf::with_network(index, server::empty().network()).unwrap();
    let vault = shelf.library.vault();
    assert!(vault.replace(&path("a.md"), b"small", &vec![b'x'; 2 << 20]).is_err());
    assert!(vault.create(&path("new/b.pdf"), &vec![b'x'; 2 << 20]).is_err());
    let plan = plan_merge(&shelf.library, &path("References/k.md"), &path("References/l.md"));
    let merged = plan.map(|plan| block_on(async { merge(&shelf.library.exclusive().await.unwrap(), &[plan]) }));
    println!("{merged:?}");
}
