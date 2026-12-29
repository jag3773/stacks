//! One thing the app does with the library by itself, and what it came to.

use ::library::{
    automatic::{Due, Mode},
    export::Outcome,
    settings::Settings,
};
use host::Shelf;
use store::VaultPath;

use super::*;
use library_tablet::Listener;

/// One thing to do.
#[derive(Clone, Debug)]
pub(super) enum Work {
    /// An item of the inbox.
    File(Due),
    /// A source without a citekey.
    Complete(Due),
    /// The annotations of a PDF that was saved.
    Extract(Due),
    /// The PDF of a source goes to the tablet.
    Send(VaultPath),
    /// The whole tablet folder, or one file of it.
    CheckAll,
    Check(Due),
    /// The bibliography file of the settings.
    Export,
}

/// How it ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Ended {
    Done,
    /// The network did not answer.
    Retry,
    /// It did not begin: the note is being typed in.
    Typing,
}

/// What a work came to.
#[derive(Default)]
pub(super) struct Ran {
    pub(super) retry: bool,
    pub(super) filed: Option<String>,
    pub(super) said: Vec<(Tone, String, Option<Offer>)>,
    /// An item of the inbox, and why it is still there.
    pub(super) stayed: Option<(VaultPath, Option<String>)>,
}

/// The settings still ask for it: it may have waited behind a long job of the user.
fn is_wanted(work: &Work, settings: &Settings) -> bool {
    settings.app.automations
        && match work {
            // The library looks at their own settings, again right before it writes.
            Work::File(_) | Work::Complete(_) => true,
            Work::Extract(_) => settings.extract_on_pdf_save,
            Work::Send(_) => !settings.send_status.trim().is_empty(),
            Work::CheckAll | Work::Check(_) => !settings.tablet_folder.trim().is_empty(),
            Work::Export => settings.auto_export,
        }
}

/// Does it, off the UI thread, and gives what there is to tell.
pub(super) async fn carry_out(shelf: Arc<Shelf>, work: Work) -> Ran {
    let mut ran = Ran::default();
    if !is_wanted(&work, &shelf.library.settings()) {
        return ran;
    }
    let failed = |name: &str, why: String| (Tone::Failed, logic::lang::colon(name, why), None);
    match work {
        Work::File(Due { path, tries }) => {
            let why = match shelf.inbox.process(&path, Mode::Automatic).await {
                Ok(outcome) => {
                    ran.retry = outcome.is_worth_retrying();
                    let said = outcome.message(&path);
                    if outcome.note().is_some() {
                        ran.filed = said;
                        None
                    } else {
                        // Tried again in silence: it was told the first time.
                        let told = said.clone().filter(|_| tries == 0);
                        let offer = library_inbox::next_for(&outcome, &path);
                        ran.said.extend(told.map(|said| (Tone::Info, said, Some(offer))));
                        said
                    }
                }
                Err(e) => {
                    ran.said.push(failed(path.name(), e.to_string()));
                    Some(e.to_string())
                }
            };
            ran.stayed = Some((path, why));
        }
        Work::Complete(Due { path, tries }) => match shelf.completer.complete(&path, Mode::Automatic).await {
            Ok(done) => {
                ran.retry = done.is_worth_retrying();
                let said = done.message(&shelf.library.settings()).filter(|_| tries == 0 || !ran.retry);
                let tone = if done.into_changed().is_ok() { Tone::Done } else { Tone::Info };
                ran.said.extend(said.map(|said| (tone, said, None)));
            }
            Err(e) => ran.said.push(failed(path.stem(), e.to_string())),
        },
        Work::Extract(Due { path, .. }) => ran.said = library_pdf::extract_saved(&shelf, &path).await,
        Work::Send(note) => {
            let ui = Listener::default();
            ran.said.push(match shelf.round_trip(&ui).send(&note).await {
                Ok(said) => (Tone::Done, said, None),
                Err(e) => failed(tr("Not sent to the tablet", "Pas envoyé sur la tablette"), e.to_string()),
            });
        }
        Work::CheckAll => {
            let ui = Listener::default();
            if let Err(e) = shelf.round_trip(&ui).check_all(false).await {
                ran.said.push((Tone::Failed, e.to_string(), None));
            }
            ran.said.extend(ui.told());
        }
        // In silence, as nobody asked: only a failure is told, or a file that is not replaced without a yes.
        Work::Export => {
            let what = tr("Bibliography not exported", "Bibliographie non exportée");
            match library_export::write_out(&shelf, None).await.map(|done| done.outcome) {
                Ok(Outcome::Foreign(found)) => {
                    ran.said.push((Tone::Failed, library_export::not_exported(&found), Some(Offer::ExportOver)));
                }
                Ok(_) => {}
                Err(why) => ran.said.push(failed(what, why.to_string())),
            }
        }
        Work::Check(Due { path, .. }) => {
            let ui = Listener::default();
            // Only a stop is an error, and then nobody is there to be told.
            shelf.round_trip(&ui).check_one(path.name()).await.ok();
            ran.said.extend(ui.told());
        }
    }
    ran
}
