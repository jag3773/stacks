//! Reading on a tablet: a source's PDF sent to the folder of the settings, what comes back from it, and the question
//! when both copies changed.

use std::sync::Mutex;

use ::library::{
    roundtrip::{ConflictChoice, ConflictInfo, RoundTripUi},
    traits::LibraryError,
};
use futures::{
    FutureExt, StreamExt,
    channel::{mpsc, oneshot},
    future::BoxFuture,
};
use store::VaultPath;

use super::*;
use crate::views::library::{conflict::Conflict, report::Report};
use indexing::lock;
use library_auto::LINES;
use library_jobs::Finished;

/// A message, and what it offers.
type Told = (Tone, String, Option<Offer>);
type Asked = (ConflictInfo, oneshot::Sender<ConflictChoice>);

/// What a round trip says, kept until it ends. A question goes to the window if there is somebody to answer it; else
/// both copies stay as they are, and a message says so.
#[derive(Default)]
pub(super) struct Listener {
    said: Mutex<Vec<String>>,
    left: Mutex<Vec<String>>,
    ask: Option<mpsc::UnboundedSender<Asked>>,
}

impl Listener {
    /// What there is to tell. Of two copies that changed, only that there is a question.
    pub(super) fn told(self) -> Vec<Told> {
        let both = tr("Both copies of this PDF changed:", "Les deux copies de ce PDF ont changé :");
        let said = std::mem::take(&mut *lock(&self.said)).into_iter().map(|said| (Tone::Info, said, None));
        let left = std::mem::take(&mut *lock(&self.left)).into_iter();
        said.chain(left.map(|name| (Tone::Failed, format!("{both} {name}"), Some(Offer::CheckTablet)))).collect()
    }
}

impl RoundTripUi for Listener {
    fn notice(&self, message: &str) {
        lock(&self.said).push(message.to_string());
    }

    fn conflict(&self, info: ConflictInfo) -> BoxFuture<'_, ConflictChoice> {
        let name = info.attachment.name().to_string();
        let (send, answer) = oneshot::channel();
        let asked = self.ask.as_ref().is_some_and(|ask| ask.unbounded_send((info, send)).is_ok());
        async move {
            // Without an answer (another dialog, another vault) both copies stay.
            let choice = if asked { answer.await.ok() } else { None };
            if choice.is_none() {
                lock(&self.left).push(name);
            }
            choice.unwrap_or(ConflictChoice::Later)
        }
        .boxed()
    }
}

fn day(iso: &str) -> &str {
    iso.get(..10).unwrap_or(iso)
}

impl Shell {
    /// The PDF of the source shown goes to the tablet folder.
    pub(super) fn send_to_tablet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(note) = self.source_or_say(cx) {
            self.send_note(note, window, cx);
        }
    }

    pub(super) fn send_note(&mut self, note: VaultPath, window: &mut Window, cx: &mut Context<Self>) {
        self.start_whole_job(
            tr("Sending to the tablet", "Envoi sur la tablette"),
            window,
            cx,
            move |shelf| Box::pin(async move { shelf.round_trip(&Listener::default()).send(&note).await }),
            |_, sent, _, _| match sent {
                Ok(said) => Some(Finished::said(Tone::Done, said)),
                Err(LibraryError::Cancelled) => None,
                Err(why) => Some(Finished::said(Tone::Failed, why.to_string())),
            },
        );
    }

    /// Looks for PDFs that changed in the tablet folder, and asks about those that changed here too.
    pub(super) fn check_tablet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.with_command(window, cx, |this, window, cx| this.check_tablet_now(window, cx));
    }

    fn check_tablet_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.ready_for_library(None, cx) {
            return;
        }
        let (ask, mut asked) = mpsc::unbounded::<Asked>();
        cx.spawn_in(window, async move |this, cx| {
            while let Some((info, answer)) = asked.next().await {
                if this.update_in(cx, |this, window, cx| this.ask_conflict(info, answer, window, cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
        self.start_whole_job(
            tr("Checking the tablet folder", "Vérification du dossier de la tablette"),
            window,
            cx,
            move |shelf| {
                Box::pin(async move {
                    let ui = Listener { ask: Some(ask), ..Listener::default() };
                    shelf.round_trip(&ui).check_all(true).await?;
                    Ok(ui.told())
                })
            },
            |this, told, window, cx| {
                let told = match told {
                    Ok(told) => told,
                    Err(LibraryError::Cancelled) => return None,
                    Err(why) => return Some(Finished::said(Tone::Failed, why.to_string())),
                };
                this.tablet_checked(told, window, cx);
                None
            },
        );
    }

    /// What the check came to. It was asked for: what does not fit in messages is shown at once, unless another dialog
    /// is there by now.
    pub(super) fn tablet_checked(&mut self, told: Vec<Told>, window: &mut Window, cx: &mut Context<Self>) {
        if told.len() <= LINES || self.dialog.is_some() {
            return self.say_these(told, cx);
        }
        let left = told.iter().any(|(_, _, offer)| *offer == Some(Offer::CheckTablet));
        let lines = told.into_iter().map(|(_, line, _)| line).collect();
        let sections = vec![(tr("PDFs", "PDF").into(), lines)];
        let title = tr("Tablet folder", "Dossier de la tablette").into();
        self.show_report(Report { title, line: String::new(), sections }, window, cx);
        if left {
            let both = tr("Some PDFs changed in both places", "Des PDF ont changé aux deux endroits");
            self.say_offering(Tone::Failed, both, Offer::CheckTablet, cx);
        }
    }

    /// The question about one PDF. Any other dialog is left alone: both copies then stay, and a message says so.
    fn ask_conflict(
        &mut self,
        info: ConflictInfo,
        answer: oneshot::Sender<ConflictChoice>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog.is_some() {
            return;
        }
        let theme = self.theme;
        let view = cx.new(|cx| Conflict::new(info, theme, cx));
        let mut answer = Some(answer);
        cx.subscribe_in(&view, window, move |this, _, choice: &ConflictChoice, window, cx| {
            if let Some(answer) = answer.take() {
                answer.send(*choice).ok();
            }
            this.close_dialog(window, cx);
        })
        .detach();
        self.show_dialog(&view, window, cx);
    }

    /// What was sent, and what came back.
    pub(super) fn show_tablet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        let settings = shelf.library.settings();
        let (mut there, mut back) = (Vec::new(), Vec::new());
        for sent in settings.tablet_sent.values() {
            let source = VaultPath::new(&sent.note).map_or(sent.note.clone(), |note| note.stem().to_string());
            match &sent.returned_at {
                Some(at) => back.push(format!("{} · {source} · {}", sent.file, day(at))),
                None => there.push(format!("{} · {source} · {}", sent.file, day(&sent.sent_at))),
            }
        }
        let line = if settings.tablet_folder.trim().is_empty() {
            let none = tr(
                "No tablet folder is set. Choose one in the library's settings, under Tablet.",
                "Aucun dossier de tablette n'est choisi. Il se choisit dans les réglages de la bibliothèque, sous Tablette.",
            );
            none.to_string()
        } else {
            format!("{} {}", tr("Folder:", "Dossier :"), settings.tablet_folder.trim())
        };
        let mut sections = vec![
            (tr("Sent, not come back yet", "Envoyés, pas encore revenus").to_string(), there),
            (tr("Came back", "Revenus").to_string(), back),
        ];
        sections.retain(|(_, lines)| !lines.is_empty());
        self.show_report(Report { title: tr("On the tablet", "Sur la tablette").into(), line, sections }, window, cx);
    }

    /// A file or a folder has another name: what is known of the tablet's copies follows.
    pub(super) fn tablet_follows(&mut self, from: &Path, to: &Path, cx: &mut Context<Self>) {
        let Some(shelf) = self.library.shelf.clone() else { return };
        let vault = shelf.index().vault();
        let (Some(from), Some(to)) = (vault.relative(from), vault.relative(to)) else { return };
        self.library.auto.moved(from.clone(), to.clone());
        if shelf.library.settings().tablet_sent.is_empty() {
            return;
        }
        cx.background_executor()
            .spawn(async move {
                // Refused, the next check finds the file by what it holds.
                shelf.round_trip(&Listener::default()).on_vault_rename(&from, &to).await.ok();
            })
            .detach();
    }
}
