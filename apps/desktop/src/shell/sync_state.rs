use ::sync::{BucketError, Member, SyncError, engine::Step};
use logic::{
    lang::{colon, number, plural, quoted},
    path::VaultPath,
};
use replica::{
    live::{Phase, may_pass},
    settings::Settings,
    setup,
};

use super::*;
use crate::views::library::dialog;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Mood {
    Good,
    Busy,
    Waits,
    Stopped,
    Off,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Said {
    pub(super) mood: Mood,
    pub(super) text: String,
}

impl Said {
    fn new(mood: Mood, text: impl Into<String>) -> Said {
        Said { mood, text: text.into() }
    }

    pub(super) fn tone(&self) -> Tone {
        match self.mood {
            Mood::Good => Tone::Done,
            Mood::Stopped => Tone::Failed,
            _ => Tone::Info,
        }
    }
}

const NAME: usize = 40;

pub(super) fn device_name(name: &str) -> String {
    let turns =
        |c: char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    let mut clean = name.chars().filter(|c| !c.is_control() && !turns(*c));
    let mut kept: String = clean.by_ref().take(NAME).collect();
    if clean.next().is_some() {
        kept.push('…');
    }
    match kept.trim() {
        "" => tr("(no name)", "(sans nom)").into(),
        name => name.into(),
    }
}

const SHORT: usize = 8;

pub(super) fn device_label(device: &Member, all: &[(Member, bool)]) -> String {
    let name = device_name(&device.name);
    match all.iter().any(|(other, _)| other.id != device.id && device_name(&other.name) == name) {
        true => format!("{name} ({})", device.id.to_string().chars().take(SHORT).collect::<String>()),
        false => name,
    }
}

pub(super) fn needs_user(why: &SyncError, settings: Option<&Settings>) -> bool {
    match why {
        SyncError::Bucket(BucketError::Clock | BucketError::Classical) => true,
        SyncError::Bucket(BucketError::NoBucket) => {
            settings.is_some_and(|settings| !settings.place.endpoint.starts_with(setup::FOLDER))
        }
        _ => false,
    }
}

fn stopped(why: &SyncError) -> Said {
    Said::new(Mood::Stopped, colon(tr("Stopped", "Arrêté"), why))
}

fn waits(why: &SyncError) -> Said {
    Said::new(Mood::Waits, colon(tr("Waiting", "En attente"), why))
}

pub(super) fn said_of(phase: &Phase, known: bool) -> Said {
    let of = |what: &str, done: usize, of: usize| {
        Said::new(Mood::Busy, format!("{what} {} {} {}", number(done), tr("of", "sur"), number(of)))
    };
    match phase {
        Phase::UpToDate => Said::new(Mood::Good, tr("Up to date", "À jour")),
        Phase::Working(Step::Looking | Step::Reading) if known => said_of(&Phase::UpToDate, true),
        Phase::Working(Step::Looking) => Said::new(Mood::Busy, tr("Looking at the vault…", "Examen du coffre…")),
        Phase::Working(Step::Reading) => Said::new(Mood::Busy, tr("Asking the bucket…", "Lecture du bucket…")),
        Phase::Working(Step::Receiving { done, of: all }) => {
            of(tr("Receiving files:", "Réception des fichiers :"), *done, *all)
        }
        Phase::Working(Step::Sending { done, of: all }) => {
            of(tr("Sending files:", "Envoi des fichiers :"), *done, *all)
        }
        Phase::Paused(busy) => Said::new(Mood::Waits, colon(tr("Waiting", "En attente"), busy.text())),
        Phase::Waiting(why) => waits(why),
        Phase::Stopped(why) => stopped(why),
    }
}

impl Shell {
    pub(super) fn stacks_said(&self) -> Option<Said> {
        let sync = &self.stacks;
        if let Some(claim) = self.claimed() {
            return Some(Said::new(Mood::Busy, claim.text()));
        }
        if let Some(why) = &sync.unreadable {
            return Some(stopped(why));
        }
        let settings = sync.settings.as_ref()?;
        if !settings.on {
            return Some(Said::new(Mood::Off, tr("Paused", "En pause")));
        }
        let mut said = match (&sync.held, &sync.status) {
            (Some(why), _) if may_pass(why) => waits(why),
            (Some(why), _) => stopped(why),
            (None, Some(status)) => said_of(&status.phase, status.agreed_at.is_some()),
            (None, None) => Said::new(Mood::Busy, tr("Starting…", "Démarrage…")),
        };
        let why = match (&sync.held, &sync.status) {
            (Some(why), _) => Some(why),
            (None, Some(status)) => match &status.phase {
                Phase::Waiting(why) => Some(why),
                _ => None,
            },
            (None, None) => None,
        };
        if why.is_some_and(|why| needs_user(why, Some(settings))) {
            said.mood = Mood::Stopped;
        }
        Some(said)
    }

    pub(super) fn stacks_counts(&self) -> Option<String> {
        let status = self.stacks.status.as_ref()?;
        let at = platform::clock::local_at(status.agreed_at? / 1000);
        let day = (at.0, at.1, at.2);
        let when = match day == today() {
            true => time_name((at.3, at.4)),
            false => format!("{} {}", date_name(day), time_name((at.3, at.4))),
        };
        let files = plural(status.files, ("file", "fichier"), ("files", "fichiers"));
        let mut said =
            format!("{} {when} · {} {files}", tr("Last agreed at", "Dernier accord à"), number(status.files));
        if status.left_out > 0 {
            let out = plural(status.left_out, ("left out here", "exclu ici"), ("left out here", "exclus ici"));
            said.push_str(&format!(", {} {out}", number(status.left_out)));
        }
        Some(said)
    }

    pub(super) fn say_conflicts(&mut self, new: &[VaultPath], cx: &mut Context<Self>) {
        let said = match new {
            [] => return,
            [copy] => colon(
                tr(
                    "Changed on two devices, both versions kept",
                    "Modifié sur deux appareils, les deux versions gardées",
                ),
                quoted(copy.name()),
            ),
            many => format!(
                "{} {}",
                number(many.len()),
                tr(
                    "files changed on two devices: both versions of each are kept (Settings, Sync & backup)",
                    "fichiers modifiés sur deux appareils : les deux versions de chacun sont gardées (Réglages, Synchro et sauvegarde)",
                )
            ),
        };
        self.say(Tone::Info, said, cx);
    }

    pub(super) fn say_stopped(&mut self, why: &SyncError, cx: &mut Context<Self>) {
        self.say(Tone::Failed, colon(tr("Sync stopped", "Synchronisation arrêtée"), why), cx);
    }

    pub(super) fn ask_missing(&mut self, missing: usize, window: &mut Window, cx: &mut Context<Self>) {
        let count = format!(
            "{} {}",
            number(missing),
            plural(
                missing,
                ("file is missing from this vault's folder.", "fichier a disparu du dossier de ce coffre."),
                ("files are missing from this vault's folder.", "fichiers ont disparu du dossier de ce coffre."),
            )
        );
        let lines = [
            count.as_str(),
            tr(
                "If a disk is not plugged in, or a folder was moved, cancel: nothing was deleted on your other devices. Put the files back, then choose \"Sync now\".",
                "Si un disque n'est pas branché, ou si un dossier a été déplacé, annulez : rien n'a été supprimé sur vos autres appareils. Remettez les fichiers, puis choisissez « Synchroniser maintenant ».",
            ),
            tr(
                "If you deleted them on purpose, they go to the trash on your other devices too.",
                "Si vous les avez supprimés exprès, ils vont aussi à la corbeille sur vos autres appareils.",
            ),
        ];
        let title = tr("Were these files deleted on purpose?", "Ces fichiers ont-ils été supprimés exprès ?");
        let yes = tr("Yes, delete them everywhere", "Oui, les supprimer partout");
        let act = |this: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
            this.close_dialog(window, cx);
            this.confirm_missing(window, cx);
        };
        let view = self.question(title, &lines, yes, act, window, cx);
        view.update(cx, |ask, _| ask.risky = true);
    }

    pub(super) fn end_question(&mut self, done: Result<(), SyncError>, window: &mut Window, cx: &mut Context<Self>) {
        match done {
            Ok(()) => self.close_dialog(window, cx),
            Err(e) => self.answer_step(dialog::Step::Failed(e.to_string()), cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_from_another_device_stays_on_its_line() {
        assert_eq!(device_name("Laptop\n\u{1b}[31m of\u{202e} work"), "Laptop[31m of work");
        assert_eq!(device_name(&"é".repeat(200)).chars().count(), NAME + 1);
        assert_eq!(device_name("\u{200b}\t"), "(no name)");
    }

    #[test]
    fn a_wait_only_the_user_can_end_is_marked() {
        let settings = |endpoint: &str| Settings {
            root: "/vault".into(),
            vault: ::sync::VaultId(::sync::Hash([0; 32])),
            place: ::sync::bucket::s3::Place { endpoint: endpoint.into(), bucket: "b".into(), region: "auto".into() },
            name: String::new(),
            rules: Vec::new(),
            unapplied: Vec::new(),
            classical: false,
            keys: replica::settings::KeysIn::File,
            on: true,
        };
        let (web, disk) = (settings("https://s3.example.invalid"), settings("file:/media/disk"));
        let gone = SyncError::Bucket(BucketError::NoBucket);
        assert!(needs_user(&gone, Some(&web)) && !needs_user(&gone, Some(&disk)));
        for why in [BucketError::Clock, BucketError::Classical] {
            assert!(needs_user(&why.into(), Some(&disk)));
        }
        assert!(!needs_user(&BucketError::Timeout.into(), Some(&web)) && !needs_user(&SyncError::InUse, Some(&web)));
    }

    #[test]
    fn a_look_at_the_bucket_is_not_news() {
        let reading = Phase::Working(Step::Reading);
        assert_eq!(said_of(&reading, true), said_of(&Phase::UpToDate, true));
        assert_eq!(said_of(&reading, false).mood, Mood::Busy);
        let sending = said_of(&Phase::Working(Step::Sending { done: 3, of: 1200 }), true);
        assert_eq!((sending.mood, sending.text.as_str()), (Mood::Busy, "Sending files: 3 of 1,200"));
        let git = said_of(&Phase::Paused(logic::sync::git_state::Busy::Merge), true);
        assert_eq!((git.mood, git.text.as_str()), (Mood::Waits, "Waiting: a git merge is in progress"));
        assert_eq!(said_of(&Phase::Stopped(SyncError::Revoked), true).mood, Mood::Stopped);
    }
}
