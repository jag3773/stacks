//! Deciding what a PDF of the tablet folder is: nothing new, one that comes back, or a conflict.

use logic::{lang::tr, path::VaultPath};

use super::{
    ConflictChoice, ConflictInfo, CopyInfo, Event, FileStat, ReturnState, RoundTrip, Synced, classify_return,
    command::is_pdf, find::Target, invalid, sha256,
};
use crate::{
    annotations::{Annotation, collect_annotations},
    settings::SentRecord,
    traits::LibraryError,
};

const SETTLE_MS: u64 = 1500;
const SETTLE_TRIES: usize = 20;

/// What became of one file of the tablet folder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Looked {
    /// The vault has it now.
    Back,
    /// Nothing new in it, or not a file of ours.
    Unchanged,
    /// It changed and stays where it is, which was told.
    Told,
    /// It changed, and the user chose to decide later.
    Waiting,
    /// It was still being written.
    Moving,
}

/// The tablet's copy.
pub(super) struct Theirs {
    /// As the records name it.
    pub name: String,
    pub bytes: Vec<u8>,
    pub hash: String,
    pub stat: FileStat,
}

/// What a PDF holds, to tell whether another one has as much.
pub(super) struct Contents {
    pages: usize,
    annotations: Vec<Annotation>,
    /// Drawings, stamps and the like, which only count.
    others: usize,
}

impl Contents {
    /// This one has the pages of `old` and every one of its annotations, so nothing goes with `old`.
    fn has_all_of(&self, old: &Contents) -> bool {
        let same = |a: &Annotation, b: &Annotation| a.id == b.id && b.comments.iter().all(|c| a.comments.contains(c));
        self.pages == old.pages
            && self.others >= old.others
            && old.annotations.iter().all(|a| self.annotations.iter().any(|b| same(b, a)))
    }
}

impl RoundTrip<'_> {
    /// Waits until a file stops changing: a sync may still be writing it. `None` when it goes away or never
    /// stops: the watch or the next check looks again.
    async fn settled(&self, path: &str) -> Option<FileStat> {
        let mut before = self.host.stat(path)?;
        for _ in 0..SETTLE_TRIES {
            self.host.wait(SETTLE_MS).await;
            let now = self.host.stat(path)?;
            if now == before {
                return Some(now);
            }
            before = now;
        }
        None
    }

    fn contents(&self, bytes: &[u8], name: &str) -> Result<Contents, LibraryError> {
        let read = self.reader.annotations(bytes).map_err(|e| e.into_library_error(name))?;
        let all = collect_annotations(&read);
        Ok(Contents { pages: read.page_count, annotations: all.annotations, others: all.skipped })
    }

    /// A copy that cannot be opened never replaces one that may be.
    pub(super) fn readable(&self, bytes: &[u8], name: &str) -> Result<Contents, LibraryError> {
        self.contents(bytes, name).map_err(|e| {
            let why = tr("the copy isn't a readable PDF yet", "la copie n'est pas encore un PDF lisible");
            invalid(format!("{why} ({e})"))
        })
    }

    /// The PDF of the vault is still what it was when the decision was made.
    pub(super) fn vault_still(&self, pdf: &VaultPath, hash: &str) -> Result<bool, LibraryError> {
        match self.library.vault().read_bytes(pdf) {
            Err(LibraryError::NotFound(_)) => Ok(false),
            read => Ok(sha256(&read?) == hash),
        }
    }

    /// Brings one file back if it changed. It says what became of it.
    pub(super) async fn handle(&self, folder: &str, name: &str) -> Result<Looked, LibraryError> {
        let path = self.host.join(folder, name);
        let settings = self.library.settings();
        // A disk may spell the accents of a name in another way than the vault.
        let key = VaultPath::new(name).map_or_else(|_| name.to_string(), |name| name.to_string());
        let rec = settings.tablet_sent.get(name).or_else(|| settings.tablet_sent.get(&key));
        let Some(quick) = self.host.stat(&path) else { return Ok(Looked::Unchanged) };
        let seen =
            |rec: &SentRecord| rec.external_size == quick.size as f64 && rec.external_mtime == quick.mtime_ms as f64;
        if rec.is_some_and(seen) {
            return Ok(Looked::Unchanged);
        }
        let Some(stat) = self.settled(&path).await else {
            // It went away, or it never stopped changing.
            return Ok(if self.host.stat(&path).is_some() { Looked::Moving } else { Looked::Unchanged });
        };
        self.library.assert_active()?;
        let target = match rec {
            Some(rec) => self.target_of(rec)?,
            None => match self.sent_unrecorded(&key, &path)? {
                None => self.adopt(&key, stat)?,
                sent => sent,
            },
        };
        let Some(target) = target else {
            if rec.is_some() {
                let gone = tr(
                    "changed in the tablet folder, but its attachment is no longer in the vault.",
                    "a changé sur la tablette, mais sa pièce jointe n'est plus dans le coffre.",
                );
                self.ui.notice(&format!("{name} {gone}"));
                return Ok(Looked::Told);
            }
            return Ok(Looked::Unchanged);
        };
        let bytes = self.host.read_file(&path)?;
        if !is_pdf(&bytes) {
            let why = tr(
                "the tablet copy isn't a complete PDF yet",
                "la copie de la tablette n'est pas encore un PDF entier",
            );
            return Err(invalid(why));
        }
        let name = rec.map_or(key, |rec| if rec.file.is_empty() { name.to_string() } else { rec.file.clone() });
        let theirs = Theirs { name, hash: sha256(&bytes), bytes, stat };
        let ours = self.library.vault().read_bytes(&target.pdf)?;
        self.compare(rec, &target, theirs, &ours).await
    }

    async fn compare(
        &self,
        rec: Option<&SentRecord>,
        target: &Target,
        theirs: Theirs,
        ours: &[u8],
    ) -> Result<Looked, LibraryError> {
        let (our_hash, their_hash) = (sha256(ours), theirs.hash.clone());
        // Without a record, the copy of the vault is what was synced.
        let unknown =
            SentRecord { vault_hash: our_hash.clone(), external_hash: our_hash.clone(), ..SentRecord::default() };
        let synced = |vault: &str, external: &str| Synced {
            vault_hash: vault.to_string(),
            external_hash: external.to_string(),
            stat: theirs.stat,
        };
        let state = classify_return(rec.unwrap_or(&unknown), &their_hash, &our_hash);
        if state == ReturnState::Unchanged {
            if their_hash != our_hash {
                // The copy of the vault was edited and never sent. The baseline stays, so that a later return
                // is seen as a conflict and does not replace that edit.
                let rec = rec.unwrap_or(&unknown);
                let still = synced(&rec.vault_hash, &rec.external_hash);
                self.record(&theirs.name, target, still, Event::Checked).await?;
                return Ok(Looked::Unchanged);
            }
            let same = synced(&our_hash, &their_hash);
            // The same new content on both sides: it was being brought back when the program was killed.
            if rec.is_some_and(|rec| rec.external_hash != their_hash) {
                self.after_return(target, ours).await?;
                self.record(&theirs.name, target, same, Event::Returned).await?;
                return Ok(Looked::Back);
            }
            self.record(&theirs.name, target, same, Event::Checked).await?;
            return Ok(Looked::Unchanged);
        }
        let new = self.readable(&theirs.bytes, &theirs.name)?;
        let old = self.contents(ours, target.pdf.name()).ok();
        let nothing_lost = old.as_ref().is_some_and(|old| new.has_all_of(old));
        // Of a file Stacks did not send, only the name says it is this source: it must also hold as much.
        if state == ReturnState::Returned && (rec.is_some() || nothing_lost) {
            let to_trash = if !nothing_lost {
                Some(tr(
                    "came back without some of its annotations; the copy that had them is in the trash:",
                    "est revenu sans certaines de ses annotations ; la copie qui les avait est dans la corbeille :",
                ))
            } else if rec.is_none() {
                Some(tr(
                    "was replaced by a file of the same name that Stacks did not send; the copy it had is in the trash:",
                    "a été remplacé par un fichier du même nom que Stacks n'a pas envoyé ; sa copie est dans la corbeille :",
                ))
            } else {
                None
            };
            return self.bring_back(target, &theirs, ours, to_trash).await;
        }
        let info = ConflictInfo {
            note: target.note.clone(),
            attachment: target.pdf.clone(),
            vault: CopyInfo {
                stat: FileStat {
                    size: ours.len() as u64,
                    mtime_ms: self.library.vault().modified_ms(&target.pdf).unwrap_or_default(),
                },
                annotations: old.map(|old| old.annotations.len()),
            },
            tablet: CopyInfo { stat: theirs.stat, annotations: Some(new.annotations.len()) },
        };
        let choice = self.ui.conflict(info).await;
        if choice == ConflictChoice::Later {
            return Ok(Looked::Waiting);
        }
        {
            let turn = self.library.exclusive().await?;
            // The question may have stayed open for long.
            if !self.vault_still(&target.pdf, &our_hash)? {
                let why = tr(
                    "changed in the vault while you were deciding; nothing was replaced, and you'll be asked again.",
                    "a changé dans le coffre pendant votre choix ; rien n'a été remplacé, et la question reviendra.",
                );
                self.ui.notice(&format!("{} {why}", target.pdf.name()));
                return Ok(Looked::Told);
            }
            match choice {
                ConflictChoice::Vault => self.keep_copy(&turn, target, &theirs.bytes, "tablet")?,
                _ => self.keep_copy(&turn, target, ours, "vault")?,
            };
        }
        if choice == ConflictChoice::Vault {
            self.record(&theirs.name, target, synced(&our_hash, &their_hash), Event::Returned).await?;
            let kept = tr(
                "stays as it is in the vault; the tablet copy was saved next to it.",
                "reste tel quel dans le coffre ; la copie de la tablette est enregistrée à côté.",
            );
            self.ui.notice(&format!("{} {kept}", target.pdf.name()));
            return Ok(Looked::Told);
        }
        self.bring_back(target, &theirs, ours, None).await
    }
}
