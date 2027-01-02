use logic::{lang::tr, path::VaultPath};

use super::{
    Event, RoundTrip, Synced,
    back::{Looked, Theirs},
    command::run_pre_extraction,
    find::Target,
    sha256,
};
use crate::{js::trim, library::Exclusive, properties::PropertyKey, traits::LibraryError};

impl RoundTrip<'_> {
    pub(super) fn keep_copy(
        &self,
        turn: &Exclusive,
        target: &Target,
        bytes: &[u8],
        which: &str,
    ) -> Result<VaultPath, LibraryError> {
        let copy = self.save_beside(turn, &target.pdf, bytes, which)?;
        if let Err(e) = turn.link_attachment(&target.note, &copy, false) {
            turn.vault().trash(&copy)?;
            return Err(e);
        }
        Ok(copy)
    }

    fn save_beside(
        &self,
        turn: &Exclusive,
        pdf: &VaultPath,
        bytes: &[u8],
        which: &str,
    ) -> Result<VaultPath, LibraryError> {
        let name = format!("{} ({which} copy {})", pdf.stem(), turn.clock().today());
        loop {
            let path = turn.free_path(&pdf.parent(), &name, "pdf", None)?;
            turn.assert_active()?;
            match turn.vault().create(&path, bytes) {
                Err(LibraryError::NameTaken(_)) if turn.vault().exists(&path) => {}
                done => return done.map(|()| path),
            }
        }
    }

    pub(super) async fn bring_back(
        &self,
        target: &Target,
        theirs: &Theirs,
        ours: &[u8],
        to_trash: Option<&str>,
    ) -> Result<Looked, LibraryError> {
        let processed = self.processed(target, theirs).await;
        let bytes = processed.as_deref().unwrap_or(&theirs.bytes);
        let name = target.pdf.name();
        {
            let turn = self.library.exclusive().await?;
            if !self.vault_still(&target.pdf, &sha256(ours))? {
                let why = tr(
                    "changed in the vault while it was being brought back; nothing was replaced, and it will be checked again.",
                    "a changé dans le coffre pendant son retour ; rien n'a été remplacé, et il sera vérifié de nouveau.",
                );
                self.ui.notice(&format!("{name} {why}"));
                return Ok(Looked::Told);
            }
            if let Some(why) = to_trash {
                let copy = self.save_beside(&turn, &target.pdf, ours, "vault")?;
                turn.vault().trash(&copy)?;
                self.ui.notice(&format!("{name} {why} {}", copy.name()));
            }
            turn.assert_active()?;
            turn.vault().replace(&target.pdf, ours, bytes)?;
        }
        let hash = sha256(bytes);
        let before = self.library.settings().tablet_sent.get(&theirs.name).map(|rec| rec.external_hash.clone());
        let begun = Synced {
            vault_hash: hash.clone(),
            external_hash: before.unwrap_or_default(),
            stat: super::FileStat::default(),
        };
        if let Err(LibraryError::Cancelled) = self.record(&theirs.name, target, begun, Event::Checked).await {
            return Err(LibraryError::Cancelled);
        }
        self.after_return(target, bytes).await?;
        let synced = Synced { vault_hash: hash, external_hash: theirs.hash.clone(), stat: theirs.stat };
        self.record(&theirs.name, target, synced, Event::Returned).await?;
        Ok(Looked::Back)
    }

    async fn processed(&self, target: &Target, theirs: &Theirs) -> Option<Vec<u8>> {
        let settings = self.library.settings();
        let command = trim(&settings.pre_extraction_command);
        if command.is_empty() {
            return None;
        }
        let name = target.pdf.name();
        let result = run_pre_extraction(self.host, command, &theirs.bytes, name).await;
        match result.and_then(|bytes| self.readable(&bytes, name).map(|_| bytes)) {
            Ok(bytes) => Some(bytes),
            Err(e) => {
                let instead = tr("Using the PDF as it came back.", "Le PDF est pris tel qu'il est revenu.");
                self.ui.notice(&format!("{e}. {instead}"));
                None
            }
        }
    }

    pub(super) async fn after_return(&self, target: &Target, bytes: &[u8]) -> Result<(), LibraryError> {
        let settings = self.library.settings();
        let (name, status) = (target.pdf.name(), trim(&settings.return_status));
        if !status.is_empty() {
            let set = self.library.edit_properties(&target.note, |p| {
                p.set(settings.prop(PropertyKey::Status), status.into());
                Ok(())
            });
            self.told(
                set,
                name,
                tr("came back, but its status was not set", "est revenu, mais sans changer de statut"),
            )?;
        }
        let coming = tr(
            "came back from the tablet; extracting annotations…",
            "est revenu de la tablette ; extraction des annotations…",
        );
        self.ui.notice(&format!("{name} {coming}"));
        let done = self.extraction.extract(&target.note, &target.pdf, bytes).await;
        let failed = tr("came back, but extraction failed", "est revenu, mais l'extraction a échoué");
        if let Some(summary) = self.told(done, name, failed)? {
            self.ui.notice(&summary);
        }
        Ok(())
    }

    fn told<T>(&self, result: Result<T, LibraryError>, name: &str, what: &str) -> Result<Option<T>, LibraryError> {
        match result {
            Ok(value) => Ok(Some(value)),
            Err(LibraryError::Cancelled) => Err(LibraryError::Cancelled),
            Err(e) => {
                self.ui.notice(&format!("{name} {what}: {e}"));
                Ok(None)
            }
        }
    }
}
