use std::collections::{BTreeMap, HashMap, VecDeque};

use ::library::{
    automatic::{Event, Settling},
    export::AutoExport,
    properties::PropertyKey,
    roundtrip::FileStat,
    settings::{Settings, setting_path},
    text::as_text,
};
use host::{Automating, Shelf};
use store::{VaultPath, index::Version};

use super::*;
use indexing::Look;
use library_work::{Ended, Work};

const POLL_MS: u64 = 5000;

pub(super) struct News {
    pub(super) seen: Look,
    pub(super) ended: Vec<(Work, Ended)>,
    pub(super) moved: Vec<(VaultPath, VaultPath)>,
    pub(super) busy: bool,
    pub(super) now: u64,
}

#[derive(Default)]
pub(super) struct Round {
    pub(super) work: Option<Work>,
    pub(super) wait: Option<Duration>,
    pub(super) command: bool,
}

type Stamp = (u64, i64);

struct Tablet {
    folder: String,
    files: Option<BTreeMap<String, FileStat>>,
    next: u64,
}

pub(super) struct Watch {
    _place: Automating,
    inbox: Settling,
    sources: Settling,
    pdfs: Settling,
    copies: Settling,
    export: AutoExport,
    inbox_of: Option<Option<VaultPath>>,
    known: HashMap<VaultPath, Stamp>,
    version: Option<Version>,
    statuses: HashMap<VaultPath, String>,
    sends: Option<String>,
    tablet: Option<Tablet>,
    todo: VecDeque<Work>,
}

fn is_pdf(shelf: &Shelf, settings: &Settings, path: &VaultPath) -> bool {
    path.extension() == "pdf" && shelf.library.in_folder(path, &settings.attachments_folder)
}

fn status(shelf: &Shelf, settings: &Settings, note: &VaultPath) -> String {
    as_text(shelf.library.properties(note).get(settings.prop(PropertyKey::Status))).trim().to_string()
}

impl Watch {
    pub(super) fn new(shelf: &Shelf) -> Option<Watch> {
        let place = shelf.index().automating()?;
        Some(Watch {
            _place: place,
            inbox: Settling::inbox(),
            sources: Settling::notes(),
            pdfs: Settling::notes(),
            copies: Settling::notes(),
            export: AutoExport::default(),
            inbox_of: None,
            known: HashMap::new(),
            version: None,
            statuses: HashMap::new(),
            sends: None,
            tablet: None,
            todo: VecDeque::new(),
        })
    }

    pub(super) fn round(&mut self, shelf: &Shelf, news: News) -> Round {
        let (settings, now) = (shelf.library.settings(), news.now);
        news.ended.into_iter().for_each(|(work, ended)| self.ended(work, ended, now));
        for (from, to) in news.moved {
            if let Some(status) = self.statuses.remove(&from) {
                self.statuses.insert(to.clone(), status);
            }
            if let Some(stamp) = self.known.remove(&from) {
                self.known.insert(to, stamp);
            }
        }
        self.follow_settings(shelf, &settings, now);
        self.look(shelf, &settings, news.seen, now);
        let command = settings.pre_extraction_command.trim();
        let held = !command.is_empty() && !library_command::is_allowed(command);
        self.look_at_tablet(shelf, held, now);
        self.todo.extend(self.inbox.due(now).into_iter().map(Work::File));
        self.todo.extend(self.sources.due(now).into_iter().map(Work::Complete));
        self.todo.extend(self.pdfs.due(now).into_iter().map(Work::Extract));
        self.todo.extend(self.copies.due(now).into_iter().map(Work::Check));
        if self.export.due(&settings, now) {
            self.todo.push_back(Work::Export);
        }
        let mut stopped = held && self.tablet.is_some();
        if held {
            let (pdfs, others) =
                std::mem::take(&mut self.todo).into_iter().partition(|w| matches!(w, Work::Extract(_)));
            self.todo = others;
            let pdfs: VecDeque<Work> = pdfs;
            stopped |= !pdfs.is_empty();
            pdfs.into_iter().for_each(|work| self.ended(work, Ended::Done, now));
        }
        let work = if news.busy { None } else { self.todo.pop_front() };
        let dues = [&self.inbox, &self.sources, &self.pdfs, &self.copies].into_iter().filter_map(Settling::next_due);
        let next = dues.chain(self.tablet.as_ref().map(|tablet| tablet.next)).chain(self.export.next_due()).min();
        Round { work, wait: next.map(|next| Duration::from_millis(next.saturating_sub(now))), command: stopped }
    }

    fn ended(&mut self, work: Work, ended: Ended, now: u64) {
        let (queue, due) = match work {
            Work::File(due) => (&mut self.inbox, due),
            Work::Complete(due) => (&mut self.sources, due),
            Work::Extract(due) => (&mut self.pdfs, due),
            Work::Check(due) => (&mut self.copies, due),
            Work::Send(_) | Work::CheckAll | Work::Export => return,
        };
        queue.finished(&due.path, now, ended == Ended::Retry);
        if ended == Ended::Typing {
            queue.changed(&due.path, now);
        }
    }

    fn follow_settings(&mut self, shelf: &Shelf, settings: &Settings, now: u64) {
        let folder = shelf.library.inbox_folder().filter(|_| settings.process_inbox_automatically);
        if self.inbox_of.as_ref() != Some(&folder) {
            self.inbox = Settling::inbox();
            shelf.inbox.at_start(&mut self.inbox, now).ok();
            self.inbox_of = Some(folder);
        }
        let folder = settings.tablet_folder.trim();
        let sends = settings.send_status.trim();
        let sends = Some(sends).filter(|status| !status.is_empty() && !folder.is_empty()).map(String::from);
        if self.sends != sends {
            self.statuses.clear();
            if sends.is_some() {
                let sources = shelf.library.reference_files().unwrap_or_default();
                self.statuses.extend(sources.into_iter().map(|note| (note.clone(), status(shelf, settings, &note))));
            }
            self.sends = sends;
        }
        if self.tablet.as_ref().map_or("", |tablet| tablet.folder.as_str()) != folder {
            let tablet = || Tablet { folder: folder.into(), files: None, next: now };
            (self.copies, self.tablet) = (Settling::notes(), (!folder.is_empty()).then(tablet));
            self.todo.retain(|work| !matches!(work, Work::CheckAll | Work::Check(_)));
        }
    }

    fn look(&mut self, shelf: &Shelf, settings: &Settings, seen: Look, now: u64) {
        let index = shelf.index();
        let of_note = |note: &VaultPath| index.read(|index| index.note(note)).map(|row| (row.size, row.mtime_ns));
        let of_file = |file: &VaultPath| Some((0, shelf.library.vault().modified_ms(file)? as i64));
        let concerned = |path: &VaultPath| {
            shelf.inbox.accepts(path) || shelf.library.is_reference(path) || is_pdf(shelf, settings, path)
        };
        let first = self.version.is_none();
        if !seen.all && !first {
            for path in seen.paths.iter().filter_map(|path| index.vault().relative(path)) {
                if !concerned(&path) && !self.known.contains_key(&path) {
                    continue;
                }
                let stamp = if path.is_note() { of_note(&path) } else { of_file(&path) };
                self.stamped(shelf, settings, path, stamp, now);
            }
            return;
        }
        let version = index.read(|index| index.version());
        if self.version.replace(version) == Some(version) {
            return;
        }
        let rows = index.read(|index| index.notes()).into_iter();
        let mut there: HashMap<VaultPath, Stamp> =
            rows.filter(|row| concerned(&row.path)).map(|row| (row.path, (row.size, row.mtime_ns))).collect();
        let mut files = shelf.inbox.items().unwrap_or_default();
        let attached = setting_path(&settings.attachments_folder).unwrap_or_else(VaultPath::root);
        files.extend(shelf.library.vault().list(&attached).unwrap_or_default());
        let files = files.into_iter().filter(|file| !file.is_note() && concerned(file));
        there.extend(files.filter_map(|file| Some((file.clone(), of_file(&file)?))));
        if first {
            self.known = there;
            return;
        }
        let gone: Vec<_> = self.known.keys().filter(|path| !there.contains_key(path)).cloned().collect();
        gone.into_iter().for_each(|path| self.stamped(shelf, settings, path, None, now));
        there.into_iter().for_each(|(path, stamp)| self.stamped(shelf, settings, path, Some(stamp), now));
    }

    fn stamped(&mut self, shelf: &Shelf, settings: &Settings, path: VaultPath, stamp: Option<Stamp>, now: u64) {
        let before = match stamp {
            Some(stamp) => self.known.insert(path.clone(), stamp),
            None => self.known.remove(&path),
        };
        let event = match (before, stamp) {
            (before, now) if before == now => return,
            (_, None) => Event::Removed,
            (None, _) => Event::Created,
            _ => Event::Changed,
        };
        shelf.inbox.notice(&mut self.inbox, &path, event, now);
        self.export.changed(settings, &path, now);
        if path.is_note() {
            shelf.completer.notice(&mut self.sources, &path, event, now);
            self.follow_status(shelf, settings, path, event);
        } else if event == Event::Changed && settings.extract_on_pdf_save && is_pdf(shelf, settings, &path) {
            self.pdfs.changed(&path, now);
        } else if event == Event::Removed {
            self.pdfs.forget(&path);
        }
    }

    fn follow_status(&mut self, shelf: &Shelf, settings: &Settings, note: VaultPath, event: Event) {
        let Some(sends) = &self.sends else { return };
        if event == Event::Removed || !shelf.library.is_reference(&note) {
            self.statuses.remove(&note);
            return;
        }
        let now = status(shelf, settings, &note);
        let before = self.statuses.insert(note.clone(), now.clone());
        if now != *sends || before.as_ref() == Some(sends) {
            return;
        }
        let known = before.is_some() || {
            let sent = |pdf: &VaultPath| settings.tablet_sent.values().any(|sent| sent.attachment == pdf.as_str());
            shelf.library.pdf_of(&note).is_some_and(|pdf| !sent(&pdf))
        };
        if known {
            self.todo.push_back(Work::Send(note));
        }
    }

    fn look_at_tablet(&mut self, shelf: &Shelf, held: bool, now: u64) {
        let Some(tablet) = self.tablet.as_mut().filter(|tablet| tablet.next <= now) else { return };
        tablet.next = now + POLL_MS;
        if held {
            tablet.files = None;
            return;
        }
        let there = shelf.tablet_files();
        match (&tablet.files, &there) {
            (None, Some(_)) => self.todo.push_back(Work::CheckAll),
            (Some(before), Some(files)) => {
                let changed = files.iter().filter(|(name, stat)| before.get(*name) != Some(stat));
                for name in changed.filter_map(|(name, _)| VaultPath::new(name).ok()) {
                    self.copies.changed(&name, now);
                }
            }
            (_, None) => {}
        }
        tablet.files = there;
    }
}
