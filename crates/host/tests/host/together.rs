//! Several threads of one program on one index: nobody waits for nothing, and nobody is told less than another.

use std::{
    sync::{Barrier, mpsc},
    thread,
    time::Duration,
};

use library::{library::LinkResolver, traits::VaultAccess};

use super::*;
use host::IndexLinks;

/// Another program wrote a note, and two threads ask for it at once: one looks at the vault, the other waits for
/// its turn. Both are told.
#[test]
fn threads_that_ask_together_all_learn_of_a_new_note() {
    let d = disk(&[("a.md", "[[late]]\n")]);
    put(&d.root, "late.md", "");
    let (links, together) = (IndexLinks::new(d.index.clone()), Barrier::new(3));
    let found: Vec<_> = thread::scope(|threads| {
        let asked: Vec<_> = (0..2)
            .map(|_| {
                threads.spawn(|| {
                    together.wait();
                    links.resolve("late", &path("a.md"))
                })
            })
            .collect();
        // The look of the first waits here until the second asked too.
        d.index.write(|_| {
            together.wait();
            thread::sleep(Duration::from_millis(300));
        });
        asked.into_iter().map(|thread| thread.join().unwrap()).collect()
    });
    assert_eq!(found, [Some(path("late.md")), Some(path("late.md"))]);
}

/// While another process renames, this one waits to do the same: what is saved meanwhile does not.
#[test]
fn a_save_does_not_wait_for_the_renames_of_another_program() {
    let d = disk(&[("a.md", "[[b]]\n"), ("b.md", "")]);
    let file = d.index.read(|index| index.file().to_path_buf());
    let other = store::relink::renaming_alone(&file).unwrap();
    let (told, saved) = mpsc::channel();
    thread::scope(|threads| {
        let vault = d.vault();
        let renaming = threads.spawn(move || vault.rename_and_relink(&path("b.md"), &path("c.md")));
        thread::sleep(Duration::from_millis(200));
        let vault = d.vault();
        threads.spawn(move || told.send(vault.create(&path("new.md"), b"mine")).unwrap());
        // The lock gives way after ten seconds: a save that waited would come after them.
        let done = saved.recv_timeout(Duration::from_secs(8)).expect("the save waits for the rename");
        done.unwrap();
        assert!(!renaming.is_finished(), "the rename waits its turn");
        drop(other);
        renaming.join().unwrap().unwrap();
    });
    assert_eq!(d.text("a.md"), "[[c]]\n");
}
