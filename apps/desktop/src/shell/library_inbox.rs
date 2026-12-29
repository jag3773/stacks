//! The inbox page: what waits, why it is still there, and filing it now, one item, all of them, or by hand.

use ::library::{
    automatic::Mode,
    inbox::{Outcome, Tally},
    traits::LibraryError,
};
use store::VaultPath;

use super::*;
use crate::views::library::{
    dialog::Step,
    inbox::{InboxEvent, InboxList},
    new_reference::Known,
};
use library_jobs::Finished;

/// What filing came to: each item with its outcome.
type Filed = Vec<(VaultPath, Result<Outcome, LibraryError>)>;

/// What the message about an item that stayed offers.
pub(super) fn next_for(outcome: &Outcome, item: &VaultPath) -> Offer {
    match outcome {
        Outcome::NoUrl => Offer::AddAddress(item.clone()),
        _ => Offer::ShowInbox,
    }
}

impl Shell {
    pub(super) fn show_inbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        let (theme, folder) = (self.theme, shelf.library.inbox_folder());
        let view = cx.new(|cx| InboxList::new(folder, theme, cx));
        cx.subscribe_in(&view, window, |this, _, event, window, cx| match event {
            InboxEvent::File(items) => this.file_items(items.clone(), window, cx),
            InboxEvent::ByHand(item) => this.file_by_hand(item, window, cx),
            InboxEvent::Open(item) => {
                this.close_dialog(window, cx);
                // One that was tried and stayed is opened to put right what it lacks.
                if item.is_note() && this.library.stayed.contains_key(item) {
                    return this.add_address(item, window, cx);
                }
                if let Some(shelf) = this.library.shelf.clone() {
                    this.open(&shelf.index().vault().absolute(item), window, cx);
                }
            }
            InboxEvent::ChooseFolder => {
                this.close_dialog(window, cx);
                this.show_library_setting("inbox-folder", window, cx);
            }
            InboxEvent::Cancel => this.close_dialog(window, cx),
        })
        .detach();
        self.show_dialog(&view, window, cx);
        self.reread_inbox(cx);
    }

    /// The page, if it is shown, lists the folder again.
    pub(super) fn reread_inbox(&mut self, cx: &mut Context<Self>) {
        let (Some(shelf), Some(view)) = (self.library.shelf.clone(), self.dialog_of::<InboxList>()) else { return };
        if view.read(cx).folder.is_none() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let own = shelf.clone();
            let items = cx.background_executor().spawn(async move { own.inbox.items() }).await;
            this.update(cx, |this, cx| {
                if !this.is_library(&shelf) {
                    return;
                }
                if let Ok(items) = &items {
                    this.library.stayed.retain(|item, _| items.contains(item));
                }
                let stayed = &this.library.stayed;
                view.update(cx, |list, cx| match items {
                    Ok(items) => {
                        let why = |item: VaultPath| (stayed.get(&item).cloned(), item);
                        list.set_items(items.into_iter().map(why).map(|(why, item)| (item, why)).collect(), cx);
                    }
                    Err(why) => {
                        list.step = Step::Failed(why.to_string());
                        cx.notify();
                    }
                });
            })
            .ok();
        })
        .detach();
    }

    /// Opens a clip, its web address to type if it has none.
    pub(super) fn add_address(&mut self, clip: &VaultPath, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        if self.dialog_of::<InboxList>().is_some() {
            self.close_dialog(window, cx);
        }
        let path = shelf.index().vault().absolute(clip);
        self.open(&path, window, cx);
        let lacks = shelf.inbox.address_property(clip);
        // The note may be gone, or what was open refuse to be left.
        if let Some(name) = lacks.filter(|_| self.pane().path.as_ref() == Some(&path)) {
            self.pane().editor.update(cx, |editor, cx| editor.ask_property(name, cx));
        }
    }

    /// What became of an item, for the page.
    pub(super) fn inbox_tried(&mut self, item: &VaultPath, why: Option<String>, cx: &mut Context<Self>) {
        match why {
            Some(why) => _ = self.library.stayed.insert(item.clone(), why),
            None => _ = self.library.stayed.remove(item),
        }
        self.reread_inbox(cx);
    }

    /// « Process inbox now »: everything, without the page.
    pub(super) fn process_inbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        if shelf.library.inbox_folder().is_none() {
            return self.show_inbox(window, cx);
        }
        self.file_items(None, window, cx);
    }

    /// Files these items, or all there are.
    fn file_items(&mut self, items: Option<Vec<VaultPath>>, window: &mut Window, cx: &mut Context<Self>) {
        // A clip may be open with something typed in it.
        if !self.ready_for_library(None, cx) {
            return;
        }
        let label = tr("Filing the inbox", "Rangement de la boîte de réception");
        let one = items.as_ref().is_some_and(|items| items.len() == 1);
        let began = self.start_job(
            label,
            window,
            cx,
            move |shelf, ticker| {
                Box::pin(async move {
                    let items = match items {
                        Some(items) => items,
                        None => shelf.inbox.items()?,
                    };
                    let (total, mut filed) = (items.len(), Filed::new());
                    for item in items {
                        if ticker.stopped() {
                            break;
                        }
                        ticker.at(filed.len(), total);
                        let done = shelf.inbox.process(&item, Mode::Asked).await;
                        filed.push((item, done));
                    }
                    Ok((filed, total))
                })
            },
            move |this, filed, _, cx| {
                if let Some(list) = this.dialog_of::<InboxList>() {
                    list.update(cx, |list, _| list.step = Step::Ready);
                }
                let (filed, total) = match filed {
                    Ok(filed) => filed,
                    Err(LibraryError::Cancelled) => return None,
                    Err(why) => return Some(Finished::said(Tone::Failed, why.to_string())),
                };
                Some(this.items_filed(filed, total, one, cx))
            },
        );
        if let Some(list) = self.dialog_of::<InboxList>().filter(|_| began) {
            list.update(cx, |list, cx| {
                list.step = Step::Running(label.into());
                cx.notify();
            });
        }
    }

    fn items_filed(&mut self, filed: Filed, total: usize, one: bool, cx: &mut Context<Self>) -> Finished {
        let mut tally = Tally { done: 0, total };
        let (mut last, mut offer) = (None, None);
        for (item, done) in filed {
            // The inbox is in sight, or was asked for: only what is done elsewhere is offered.
            offer = done.as_ref().ok().map(|done| next_for(done, &item)).filter(|next| *next != Offer::ShowInbox);
            let (went, said) = match done {
                Ok(done) => (done.note().is_some(), done.message(&item)),
                Err(why) => (false, Some(why.to_string())),
            };
            tally.done += usize::from(went);
            self.library.stayed.remove(&item);
            if let Some(why) = said.clone().filter(|_| !went) {
                self.library.stayed.insert(item, why);
            }
            last = said;
        }
        self.reread_inbox(cx);
        let tone = if tally.done == total { Tone::Done } else { Tone::Info };
        let text = last.filter(|_| one).unwrap_or_else(|| tally.message());
        Finished { offer: offer.filter(|_| one), ..Finished::said(tone, text) }
    }

    /// A file no service knows: the source is described by hand, and the file goes with it.
    fn file_by_hand(&mut self, item: &VaultPath, window: &mut Window, cx: &mut Context<Self>) {
        let known = Known { title: item.stem().into(), ..Known::default() };
        self.describe_source(&known, Some(item.clone()), window, cx);
    }
}
