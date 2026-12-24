//! Putting a returned PDF in place of the one in the vault, and keeping the copy that is not chosen.

use logic::{lang::tr, path::VaultPath};

use super::{Event, RoundTrip, Synced, back::Theirs, command::run_pre_extraction, find::Target, sha256};
use crate::{js::trim, library::Exclusive, properties::PropertyKey, traits::LibraryError};

impl RoundTrip<'_> {
    /// Saves the other version of a PDF beside it, linked from the note after its own.
    pub(super) fn keep_copy(
        &self,
        turn: &Exclusive,
        target: &Target,
        bytes: &[u8],
        which: &str,
    ) -> Result<VaultPath, LibraryError> {
        let copy = self.save_beside(turn, &target.pdf, bytes, which)?;
        if let Err(e) = turn.link_attachment(&target.note, &copy, false) {
            // Nothing half made: the question comes back.
            turn.vault().trash(&copy)?;
            return Err(e);
        }
        Ok(copy)
    }

    /// `smith2020 (vault copy 2026-01-31).pdf`, or with a number.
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

    /// Puts the returned copy in place of the PDF, then writes the status and the annotations. `ours` is what
    /// it replaces; if that changed meanwhile, for a command can take minutes, nothing is replaced. With
    /// `to_trash`, `ours` holds something the new copy has not, and a copy of it goes to the trash.
    pub(super) async fn bring_back(
        &self,
        target: &Target,
        theirs: &Theirs,
        ours: &[u8],
        to_trash: bool,
    ) -> Result<bool, LibraryError> {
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
                return Ok(false);
            }
            if to_trash {
                let copy = self.save_beside(&turn, &target.pdf, ours, "vault")?;
                turn.vault().trash(&copy)?;
                let why = tr(
                    "came back without some of its annotations; the copy that had them is in the trash:",
                    "est revenu sans certaines de ses annotations ; la copie qui les avait est dans la corbeille :",
                );
                self.ui.notice(&format!("{name} {why} {}", copy.name()));
            }
            turn.assert_active()?;
            turn.vault().write_bytes(&target.pdf, bytes)?;
        }
        self.after_return(target, bytes).await?;
        // Last, so that a return cut short is taken up again at the next check.
        let synced = Synced { vault_hash: sha256(bytes), external_hash: theirs.hash.clone(), stat: theirs.stat };
        self.record(&theirs.name, target, synced, Event::Returned).await?;
        Ok(true)
    }

    /// The PDF as the user's command makes it; `None` without one, or when it fails, which is told.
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

    /// The status and the annotations of a note whose PDF came back. What fails is told: the PDF is home.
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
        let done = self.extraction.extract(&target.note, bytes).await;
        let failed = tr("came back, but extraction failed", "est revenu, mais l'extraction a échoué");
        if let Some(summary) = self.told(done, name, failed)? {
            self.ui.notice(&summary);
        }
        Ok(())
    }

    /// Tells an error and goes on; a stop stops.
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
