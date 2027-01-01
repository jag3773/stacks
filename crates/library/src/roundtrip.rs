mod back;
mod command;
mod find;
mod host;
mod replace;

use futures::lock::Mutex;
use logic::{dates::day_of, lang::tr, path::VaultPath};
use sha2::{Digest, Sha256};

pub use command::run_pre_extraction;
pub use host::{ConflictChoice, ConflictInfo, CopyInfo, Extraction, FileStat, RoundTripUi, TabletHost};

use crate::{
    js::trim,
    library::Library,
    pdf::PdfReader,
    settings::{SentRecord, Settings},
    traits::LibraryError,
};
use back::Looked;
use find::Target;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReturnState {
    Unchanged,
    Returned,
    Conflict,
}

pub fn classify_return(rec: &SentRecord, external_hash: &str, vault_hash: &str) -> ReturnState {
    if external_hash == rec.external_hash || external_hash == vault_hash {
        ReturnState::Unchanged
    } else if vault_hash == rec.vault_hash {
        ReturnState::Returned
    } else {
        ReturnState::Conflict
    }
}

pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Event {
    Sent,
    Returned,
    Checked,
}

struct Synced {
    vault_hash: String,
    external_hash: String,
    stat: FileStat,
}

pub struct RoundTrip<'a> {
    pub library: &'a Library,
    pub host: &'a dyn TabletHost,
    pub reader: &'a dyn PdfReader,
    pub extraction: &'a dyn Extraction,
    pub ui: &'a dyn RoundTripUi,
    turn: &'a Mutex<()>,
}

impl<'a> RoundTrip<'a> {
    pub fn new(
        library: &'a Library,
        host: &'a dyn TabletHost,
        reader: &'a dyn PdfReader,
        extraction: &'a dyn Extraction,
        ui: &'a dyn RoundTripUi,
        turn: &'a Mutex<()>,
    ) -> RoundTrip<'a> {
        RoundTrip { library, host, reader, extraction, ui, turn }
    }

    fn folder(&self) -> Result<String, LibraryError> {
        let folder = trim(&self.library.settings().tablet_folder).to_string();
        if folder.is_empty() {
            let why = tr("set a tablet folder in the settings first.", "indiquez d'abord un dossier de tablette.");
            return Err(invalid(why));
        }
        if !self.host.is_directory(&folder) {
            let (the, why) = (
                tr("the tablet folder", "le dossier de la tablette"),
                tr("doesn't exist or isn't reachable.", "n'existe pas ou n'est pas accessible."),
            );
            return Err(invalid(format!("{the} {folder} {why}")));
        }
        Ok(folder)
    }

    pub async fn send(&self, note: &VaultPath) -> Result<String, LibraryError> {
        let _turn = self.turn.lock().await;
        self.library.assert_active()?;
        let folder = self.folder()?;
        let Some(pdf) = self.library.pdf_of(note) else {
            return Err(invalid(format!("{} {}", note.stem(), tr("has no PDF to send.", "n'a pas de PDF à envoyer."))));
        };
        let settings = self.library.settings();
        let known = settings.tablet_sent.iter().find(|(_, rec)| rec.attachment == pdf.as_str());
        let name = known.map_or(pdf.name(), |(name, _)| name).to_string();
        let rec = settings.tablet_sent.get(&name);
        if let Some(other) = rec.filter(|rec| rec.attachment != pdf.as_str())
            && let Some(other) = self.target_of(other)?.map(|target| target.pdf).filter(|other| *other != pdf)
        {
            let holds = tr("the tablet folder already holds", "le dossier de la tablette contient déjà");
            return Err(invalid(format!("{holds} {name} ({other}).")));
        }
        let bytes = self.library.vault().read_bytes(&pdf)?;
        let (hash, path) = (sha256(&bytes), self.host.join(&folder, &name));
        let target = Target { pdf, note: note.clone() };
        let there = self.host.stat(&path);
        if let Some(stat) = there {
            let theirs = sha256(&self.host.read_file(&path)?);
            if theirs == hash {
                let synced = Synced { vault_hash: hash, external_hash: theirs, stat };
                self.record(&name, &target, synced, Event::Sent).await?;
                return Ok(format!("{name} {}", tr("is already in the tablet folder.", "est déjà sur la tablette.")));
            }
            if rec.is_none_or(|rec| theirs != rec.external_hash) {
                return Err(unread(&name));
            }
        }
        self.library.assert_active()?;
        if !self.host.write_file(&path, &bytes, there)? {
            return Err(unread(&name));
        }
        let now = FileStat { size: bytes.len() as u64, mtime_ms: self.library.clock().now_ms() };
        let stat = self.host.stat(&path).unwrap_or(now);
        let synced = Synced { vault_hash: hash.clone(), external_hash: hash, stat };
        self.record(&name, &target, synced, Event::Sent).await?;
        Ok(format!("{name} {}", tr("was sent to the tablet folder.", "a été envoyé sur la tablette.")))
    }

    async fn record(&self, name: &str, target: &Target, now: Synced, event: Event) -> Result<(), LibraryError> {
        let time = iso_time(self.library.clock().now_ms());
        self.library.exclusive().await?.change_settings(|settings| {
            let rec = settings.tablet_sent.entry(name.to_string()).or_default();
            rec.file = name.to_string();
            rec.attachment = target.pdf.to_string();
            rec.note = target.note.to_string();
            rec.vault_hash = now.vault_hash.clone();
            rec.external_hash = now.external_hash.clone();
            rec.external_size = now.stat.size as f64;
            rec.external_mtime = now.stat.mtime_ms as f64;
            if event == Event::Sent || rec.sent_at.is_empty() {
                rec.sent_at = time.clone();
            }
            match event {
                Event::Sent => rec.returned_at = None,
                Event::Returned => rec.returned_at = Some(time.clone()),
                Event::Checked => {}
            }
        })
    }

    pub async fn check_all(&self, explicit: bool) -> Result<usize, LibraryError> {
        let _turn = self.turn.lock().await;
        self.library.assert_active()?;
        let folder = self.folder()?;
        let mut looked = Vec::new();
        for name in self.host.list(&folder)? {
            looked.push((self.look_at(&folder, &name).await?, name));
        }
        let count = looked.iter().filter(|(what, _)| *what == Looked::Back).count();
        if explicit {
            if count > 0 {
                let back = tr("PDFs brought back from the tablet folder:", "PDF rapportés de la tablette :");
                self.ui.notice(&format!("{back} {count}"));
            }
            for (what, said) in [
                (Looked::Waiting, tr("Still waiting for your choice:", "En attente de votre choix :")),
                (Looked::Moving, tr("Still being written, check again later:", "En cours d'écriture, à revoir :")),
            ] {
                let names: Vec<&str> = looked.iter().filter(|(is, _)| *is == what).map(|(_, name)| &**name).collect();
                if !names.is_empty() {
                    self.ui.notice(&format!("{said} {}", names.join(", ")));
                }
            }
            if looked.iter().all(|(what, _)| *what == Looked::Unchanged) {
                self.ui.notice(tr("No changed PDFs in the tablet folder.", "Aucun PDF modifié sur la tablette."));
            }
        }
        Ok(count)
    }

    pub async fn check_one(&self, name: &str) -> Result<bool, LibraryError> {
        let _turn = self.turn.lock().await;
        self.library.assert_active()?;
        match self.folder() {
            Ok(folder) => Ok(self.look_at(&folder, name).await? == Looked::Back),
            Err(_) => Ok(false),
        }
    }

    async fn look_at(&self, folder: &str, name: &str) -> Result<Looked, LibraryError> {
        if !name.to_lowercase().ends_with(".pdf") {
            return Ok(Looked::Unchanged);
        }
        match self.handle(folder, name).await {
            Err(LibraryError::Cancelled) => Err(LibraryError::Cancelled),
            Err(e) => {
                let why = tr("couldn't be brought back", "n'a pas pu être rapporté");
                self.ui.notice(&format!("{name} {why}: {e}"));
                Ok(Looked::Told)
            }
            done => done,
        }
    }

    pub async fn on_vault_rename(&self, from: &VaultPath, to: &VaultPath) -> Result<(), LibraryError> {
        let moved = |path: &str| -> Option<String> {
            let path = VaultPath::new(path).ok().filter(|path| path.is_in(from))?;
            to.join(path.as_str()[from.as_str().len()..].trim_start_matches('/')).ok().map(|path| path.to_string())
        };
        let follow = |settings: &mut Settings| {
            let mut moves = false;
            for rec in settings.tablet_sent.values_mut() {
                for path in [&mut rec.attachment, &mut rec.note] {
                    if let Some(new) = moved(path) {
                        *path = new;
                        moves = true;
                    }
                }
            }
            moves
        };
        if !follow(&mut Settings::clone(&self.library.settings())) {
            return Ok(());
        }
        self.library.exclusive().await?.change_settings(|settings| {
            follow(settings);
        })
    }
}

fn invalid(why: impl Into<String>) -> LibraryError {
    LibraryError::Invalid(why.into())
}

fn unread(name: &str) -> LibraryError {
    let (copy, why) = (
        tr("the tablet copy of", "la copie sur la tablette de"),
        tr(
            "has changes that aren't in the vault yet. Check the tablet folder first.",
            "a des changements qui ne sont pas encore dans le coffre. Vérifiez d'abord le dossier de la tablette.",
        ),
    );
    invalid(format!("{copy} {name} {why}"))
}

fn iso_time(ms: u64) -> String {
    let (year, month, day) = day_of((ms / 86_400_000) as i64);
    let (s, rest) = (ms / 1000 % 86_400, ms % 1000);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{rest:03}Z", s / 3600, s / 60 % 60, s % 60)
}
