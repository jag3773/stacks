//! Two versions of one file. A text is merged line by line, as git does; where that cannot be done, both are kept, and
//! nothing is ever chosen for the user.

use logic::{
    lang::tr,
    merge,
    path::VaultPath,
    sync::{conflict, filter::Verdict},
};

use super::{Engine, Report, looking::read};
use crate::{
    crypto::seal::sha256,
    doors::Expect,
    error::{FolderError, SyncError},
    model::{DeviceId, Hash, Local, Row, Version},
};

/// A text larger than this is not merged: no one wrote it by hand.
const MOST_TEXT: u64 = 4 << 20;
/// Names tried for a conflict copy before giving up.
const NAMES: u32 = 100;

impl Engine {
    /// Both sides changed since they agreed. What the log says is brought in, and what the user wrote keeps the name.
    pub(super) async fn merge(&mut self, path: &VaultPath, report: &mut Report) -> Result<(), SyncError> {
        let row = self.row(path);
        let (Some(local), Some(base), Some(remote)) = (row.local, row.agreed.clone(), row.remote.clone()) else {
            return Ok(());
        };
        let Some(version) = remote.version.clone() else { return Ok(()) };
        if let Some(all) = self.merged(path, &local, &base, &version).await? {
            let (hash, now) = (sha256(all.as_bytes()), self.doors.clock.now_ms());
            if hash != local.hash {
                let mut staged = self.doors.folder.stage(path)?;
                let io = |e: std::io::Error| FolderError::Io(path.clone(), e.to_string());
                std::io::Write::write_all(&mut staged, all.as_bytes()).map_err(io)?;
                let look = staged.place(Expect::Holds(local.hash), now)?;
                let local = Some(Local::new(look, hash, now));
                report.merged += 1;
                // The folder is ahead of the log now, and starts from it: it is sent next.
                return self.commit_row(path, Row { local, agreed: Some(version), ..row });
            }
            return self.commit_row(path, Row { agreed: Some(version), ..row });
        }
        let name = self.device_name(&remote.device);
        let day = self.doors.clock.day(remote.at);
        let why = tr("changed on two devices", "modifié sur deux appareils");
        self.synced_name(path, (version.hash, version.size), &day, &name, why)?;
        let Some(copy) = self.fetch_to(path, &version, &day, &name).await? else { return Ok(()) };
        report.conflicts.push(copy);
        self.commit_row(path, Row { agreed: Some(version), ..row })
    }

    /// The three versions as one text, when all three are text and no line changed twice.
    async fn merged(
        &self,
        path: &VaultPath,
        local: &Local,
        base: &Version,
        theirs: &Version,
    ) -> Result<Option<String>, SyncError> {
        let text = path.is_note() || matches!(path.extension().as_str(), "txt" | "markdown");
        if !text || [local.look.size, base.size, theirs.size].iter().any(|size| *size > MOST_TEXT) {
            return Ok(None);
        }
        let pieces = self.gather(base.pieces.iter().chain(&theirs.pieces)).await?;
        let Some(theirs) = super::contents::whole(theirs, &pieces) else { return Err(super::contents::damaged()) };
        // Without its base, a merge would be a guess.
        let Some(base) = super::contents::whole(base, &pieces) else { return Ok(None) };
        let ours = self.held(path, local)?;
        let (Ok(base), Ok(ours), Ok(theirs)) =
            (String::from_utf8(base), String::from_utf8(ours), String::from_utf8(theirs))
        else {
            return Ok(None);
        };
        let Some(edits) = merge::onto(&base, &ours, &theirs) else { return Ok(None) };
        let mut all = ours;
        for (range, with) in edits.into_iter().rev() {
            all.replace_range(range, &with);
        }
        Ok(Some(all))
    }

    /// What the file holds, if it is what was last read.
    fn held(&self, path: &VaultPath, local: &Local) -> Result<Vec<u8>, SyncError> {
        let mut all = Vec::new();
        let mut file = self.doors.folder.open(path)?;
        file.read_to_end(&mut all).map_err(|e| FolderError::Io(path.clone(), e.to_string()))?;
        if sha256(&all) == local.hash { Ok(all) } else { Err(FolderError::Changed(path.clone()).into()) }
    }

    /// Nothing says which of the two is newer: this device was away from sync, or has just joined. The vault's version
    /// takes the name, as every other device has it, and this device's goes beside it.
    pub(super) async fn keep_both(&mut self, path: &VaultPath, report: &mut Report) -> Result<(), SyncError> {
        let row = self.row(path);
        let (Some(local), Some(version)) = (row.local, row.there().cloned()) else { return Ok(()) };
        let day = self.doors.clock.day(local.look.mtime_ns / 1_000_000);
        let name = self.device_name(&self.identity.id);
        let copy = self.free_name(path, local.hash, &day, &name)?;
        if self.doors.folder.look(&copy)?.is_none() {
            let mut from = self.doors.folder.open(path)?;
            let mut staged = self.doors.folder.stage(&copy)?;
            let io = |e: std::io::Error| FolderError::Io(copy.clone(), e.to_string());
            std::io::copy(&mut from, &mut staged).map_err(io)?;
            staged.place(Expect::Absent, local.look.mtime_ns / 1_000_000)?;
        }
        self.look_again(&copy)?;
        if self.row(&copy).local.is_none_or(|l| l.hash != local.hash) {
            return Err(FolderError::Changed(path.clone()).into());
        }
        report.conflicts.push(copy);
        // The file is safe under its other name: the vault's version is fetched as any other. The size goes with the
        // content: an empty version has no pieces and is whole, and this one is not.
        let agreed = Version { hash: local.hash, size: local.look.size, pieces: Vec::new(), ..version };
        self.commit_row(path, Row { agreed: Some(agreed), ..row })
    }

    /// Writes the log's version beside ours, or finds it there already if a pass was cut short.
    /// `None`: there is more of it to receive.
    pub(super) async fn fetch_to(
        &mut self,
        path: &VaultPath,
        version: &Version,
        day: &str,
        device: &str,
    ) -> Result<Option<VaultPath>, SyncError> {
        let copy = self.free_name(path, version.hash, day, device)?;
        if self.doors.folder.look(&copy)?.is_none() {
            let Some(staged) = self.download(path, &copy, version).await? else { return Ok(None) };
            staged.place(Expect::Absent, version.mtime)?;
        }
        self.look_again(&copy)?;
        Ok(Some(copy))
    }

    /// The first name of a conflict copy that is free, or that holds this very content: in the folder, and in the log, for
    /// what it has under that name may not have come here yet.
    pub(super) fn free_name(
        &self,
        path: &VaultPath,
        hash: Hash,
        day: &str,
        device: &str,
    ) -> Result<VaultPath, SyncError> {
        let first = conflict::name(path, day, device);
        for n in 1..NAMES {
            let name = if n == 1 { first.clone() } else { conflict::numbered(&first, n) };
            if self.row(&name).there().is_some_and(|version| version.hash != hash) {
                continue;
            }
            match read(&*self.doors.folder, &name, 0)? {
                None if self.doors.folder.is_free(&name)? => return Ok(name),
                Some(local) if local.hash == hash => return Ok(name),
                _ => {}
            }
        }
        Err(crowded())
    }

    /// The name of a conflict copy that is to go to the other devices too. Refused if the rules leave it out here: what is
    /// sent next would take the file from them, and the copy would stay with this device alone.
    pub(super) fn synced_name(
        &self,
        path: &VaultPath,
        (hash, size): (Hash, u64),
        day: &str,
        device: &str,
        why: &str,
    ) -> Result<VaultPath, SyncError> {
        let copy = self.free_name(path, hash, day, device)?;
        if matches!(self.rules.judge(&copy, size), Verdict::LeftOut(_)) {
            let text = tr("its copy is left out by the rules", "sa copie est exclue par les règles");
            return Err(SyncError::Refused(format!("{path}: {why}; {text}")));
        }
        Ok(copy)
    }

    pub(super) fn device_name(&self, id: &DeviceId) -> String {
        self.saved.roster.member(id).map_or_else(String::new, |m| m.name.clone())
    }
}

fn crowded() -> SyncError {
    let text = tr("too many conflict copies of this file", "trop de copies en conflit de ce fichier");
    SyncError::Damaged(text.to_owned())
}
