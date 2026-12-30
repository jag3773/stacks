//! What the app does with the library without being asked, only while the setting says so: one loop that wakes when the
//! index took something in, when a wait is over or when a setting changed, and one quiet job at a time.
//! `library_watch.rs` finds what there is to do.

use std::collections::BTreeSet;

use ::library::automatic::Due;
use host::Shelf;
use platform::signal::Signal;
use store::VaultPath;

use super::*;
use crate::views::library::report::Report;
use indexing::Look;
use library_watch::{News, Round, Watch};
use library_work::{Ended, Ran, Work, carry_out};

/// Nothing is expected: only a signal wakes the loop.
const IDLE: Duration = Duration::from_secs(3600);
/// Another copy of the app has the place: it is asked for again.
const NEXT: Duration = Duration::from_secs(30);
/// What ends within this time is told at once.
const TOGETHER: Duration = Duration::from_secs(2);
/// Lines told one by one; past that many, they are counted.
pub(super) const LINES: usize = 3;

#[derive(Default)]
pub(super) struct Automation {
    signal: Arc<Signal>,
    task: Option<Task<()>>,
    seen: Look,
    moved: Vec<(VaultPath, VaultPath)>,
    ended: Vec<(Work, Ended)>,
    pub(super) busy: bool,
    began: Option<Instant>,
    told: Told,
    /// The last messages that were too many to show.
    said: Vec<String>,
    /// The command the user was told of: once.
    command: Option<String>,
}

impl Automation {
    /// Something changed that the loop follows.
    pub(super) fn wake(&self) {
        self.signal.raise();
    }

    pub(super) fn moved(&mut self, from: VaultPath, to: VaultPath) {
        self.moved.push((from, to));
    }
}

/// What was done and not told yet.
#[derive(Default)]
struct Told {
    filed: Vec<String>,
    others: Vec<(Tone, String, Option<Offer>)>,
    task: Option<Task<()>>,
}

impl Shell {
    /// The index took these in.
    pub(super) fn automation_saw(&mut self, look: Look) {
        self.library.auto.seen.join(look);
        self.library.auto.wake();
    }

    /// The loop of the open vault: it begins once its library is there, and ends with it.
    pub(super) fn start_automation(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.library.shelf.is_none() || self.library.auto.task.is_some() {
            return;
        }
        let signal = self.library.auto.signal.clone();
        self.library.auto.task = Some(cx.spawn_in(window, async move |this, cx| {
            let mut watch: Option<Watch> = None;
            loop {
                let Ok(news) = this.update(cx, |this, cx| this.automation_news(cx)) else { return };
                let mut wait = IDLE;
                match news {
                    // Off: another copy of the app may have the place.
                    None => watch = None,
                    Some((shelf, news)) => {
                        let held = watch.take();
                        let looked = cx.background_executor().spawn(async move {
                            let mut watch = held.or_else(|| Watch::new(&shelf));
                            let round = watch.as_mut().map(|watch| watch.round(&shelf, news));
                            (watch, round)
                        });
                        let (kept, round) = looked.await;
                        watch = kept;
                        wait = round.as_ref().map_or(NEXT, |round| round.wait.unwrap_or(IDLE));
                        let done = this.update_in(cx, |this, window, cx| {
                            this.automation_does(round.unwrap_or_default(), window, cx);
                        });
                        if done.is_err() {
                            return;
                        }
                    }
                }
                signal.wait(cx.background_executor().timer(wait)).await;
            }
        }));
    }

    fn automation_news(&mut self, cx: &mut Context<Self>) -> Option<(Arc<Shelf>, News)> {
        let on = self.may_automate();
        let auto = &mut self.library.auto;
        let (seen, moved) = (std::mem::take(&mut auto.seen), std::mem::take(&mut auto.moved));
        let ended = std::mem::take(&mut auto.ended);
        let clock = cx.background_executor().now();
        let began = *auto.began.get_or_insert(clock);
        let now = clock.saturating_duration_since(began).as_millis() as u64;
        let news = News { seen, ended, moved, busy: auto.busy, now };
        self.library.shelf.clone().filter(|_| on).map(|shelf| (shelf, news))
    }

    fn automation_does(&mut self, round: Round, window: &mut Window, cx: &mut Context<Self>) {
        if round.command {
            self.offer_command(cx);
        }
        let Some(work) = round.work else { return };
        if let Work::File(Due { path, .. }) | Work::Complete(Due { path, .. }) = &work
            && self.is_typed_in(path, window, cx)
        {
            self.library.auto.ended.push((work, Ended::Typing));
            return self.library.auto.wake();
        }
        self.library.auto.busy = true;
        let own = work.clone();
        self.start_quiet(
            window,
            cx,
            move |shelf, _| Box::pin(async move { Ok(carry_out(shelf, own).await) }),
            move |this, ran, _, cx| {
                let ran = ran.unwrap_or_default();
                let auto = &mut this.library.auto;
                auto.busy = false;
                auto.ended.push((work, if ran.retry { Ended::Retry } else { Ended::Done }));
                auto.wake();
                this.automation_ran(ran, cx);
                None
            },
        );
    }

    /// A pane shows this note with text that is not saved, or with its properties being typed.
    fn is_typed_in(&self, note: &VaultPath, window: &Window, cx: &App) -> bool {
        let Some(path) = self.library.shelf.as_ref().map(|shelf| shelf.index().vault().absolute(note)) else {
            return false;
        };
        let mut open = self.panes.iter().filter(|pane| pane.path.as_ref() == Some(&path));
        open.any(|pane| pane.dirty || pane.editor.read(cx).types_properties(window, cx))
    }

    fn offer_command(&mut self, cx: &mut Context<Self>) {
        let Some(shelf) = &self.library.shelf else { return };
        let command = Some(shelf.library.settings().pre_extraction_command.trim().to_string());
        if self.library.auto.command != command {
            self.library.auto.command = command;
            let said = tr(
                "PDFs are not brought back yet: this vault's settings run a command on them",
                "Les PDF ne sont pas encore rapportés : les réglages de ce coffre lancent une commande sur eux",
            );
            self.say_offering(Tone::Failed, said, Offer::ReviewCommand, cx);
        }
    }

    fn automation_ran(&mut self, ran: Ran, cx: &mut Context<Self>) {
        if let Some((item, why)) = ran.stayed {
            self.inbox_tried(&item, why, cx);
        }
        let told = &mut self.library.auto.told;
        told.filed.extend(ran.filed);
        told.others.extend(ran.said);
        if told.task.is_some() || (told.filed.is_empty() && told.others.is_empty()) {
            return;
        }
        told.task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOGETHER).await;
            this.update(cx, |this, cx| this.tell(cx)).ok();
        }));
    }

    /// Everything that ended lately, in few messages.
    fn tell(&mut self, cx: &mut Context<Self>) {
        let Told { filed, others, .. } = std::mem::take(&mut self.library.auto.told);
        match filed.as_slice() {
            [] => {}
            [one] => self.say(Tone::Done, one, cx),
            many => {
                let said = format!("{} {}", logic::lang::number(many.len()), tr("items filed", "éléments rangés"));
                self.say(Tone::Done, said, cx);
            }
        }
        let (stayed, others): (Vec<_>, Vec<_>) = others
            .into_iter()
            .partition(|(_, _, offer)| matches!(offer, Some(Offer::ShowInbox | Offer::AddAddress(_))));
        if stayed.len() > 1 {
            let what = tr("items stay in the inbox", "éléments restent dans la boîte de réception");
            let said = format!("{} {what}", logic::lang::number(stayed.len()));
            self.say_offering(Tone::Info, said, Offer::ShowInbox, cx);
        } else {
            stayed.into_iter().for_each(|(tone, said, offer)| self.say_all(tone, said, None, offer, cx));
        }
        self.say_these(others, cx);
    }

    /// One by one, or how many there are and a button that shows them.
    pub(super) fn say_these(&mut self, mut said: Vec<(Tone, String, Option<Offer>)>, cx: &mut Context<Self>) {
        // A file looked at twice says the same thing twice.
        let mut told: BTreeSet<String> = self.toasts.iter().map(|toast| toast.text.clone()).collect();
        said.retain(|(_, line, _)| told.insert(line.clone()));
        if said.len() > LINES {
            let what = tr("messages about your sources", "messages sur vos sources");
            let count = format!("{} {what}", logic::lang::number(said.len()));
            let tone = if said.iter().any(|(tone, ..)| *tone == Tone::Failed) { Tone::Failed } else { Tone::Info };
            self.library.auto.said = said.into_iter().map(|(_, said, _)| said).collect();
            return self.say_offering(tone, count, Offer::ShowMessages, cx);
        }
        for (tone, line, offer) in said {
            match offer {
                Some(offer) => self.say_offering(tone, line, offer, cx),
                None => self.say(tone, line, cx),
            }
        }
    }

    /// The messages that were too many to show.
    pub(super) fn show_messages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let lines = std::mem::take(&mut self.library.auto.said);
        let title = tr("Done by itself", "Fait sans demander").to_string();
        let report = Report { title, line: String::new(), sections: vec![(tr("Sources", "Sources").into(), lines)] };
        self.show_report(report, window, cx);
    }
}
