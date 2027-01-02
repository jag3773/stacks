use std::{collections::BTreeSet, sync::mpsc, time::Duration};

use futures::executor::block_on;
use logic::{
    lang::{number, tr},
    path::VaultPath,
    sync::filter::Rules,
};
use platform::clock;
use replica::{
    following::Following,
    live::{Live, Phase, Status, may_pass},
    settings::Settings,
    setup,
};
use sync::{
    SyncError,
    engine::{Ask, Report},
};

use crate::{Done, args::Args, settings, text};

const BUSY: Duration = Duration::from_secs(5);
const AGAIN: Duration = Duration::from_secs(1);
const TRIES: usize = 5;

fn for_now(args: &Args) -> Result<Settings, String> {
    let mut settings = settings(args)?;
    settings.rules = args.rules_after(settings.rules);
    Ok(settings)
}

pub fn run(args: &Args) -> Done {
    if let Some(warning) = for_now(args)?.warning() {
        tell!("{warning}");
    }
    let (tell, told) = mpsc::channel();
    let mut waits: Option<SyncError> = None;
    let _live = loop {
        let tell = tell.clone();
        let (settings, asked) = (settings(args)?, args.clone());
        let following = Following::new(&settings, move |rules| asked.rules_after(rules));
        match Live::following(&settings, following, move |status| drop(tell.send(status.clone()))) {
            Err(e) if may_pass(&e) => {
                if waits.as_ref() != Some(&e) {
                    tell!("{e}");
                    waits = Some(e);
                }
                std::thread::sleep(BUSY);
            }
            live => break live.map_err(text)?,
        }
    };
    drop(tell);
    let mut last: Option<Status> = None;
    for status in told {
        for line in news(last.as_ref(), &status) {
            say!("{line}");
        }
        if let Phase::Stopped(why) = &status.phase {
            return Err(why.to_string());
        }
        last = Some(status);
    }
    Ok(())
}

fn news(last: Option<&Status>, now: &Status) -> Vec<String> {
    let settled = |s: &Status| !matches!(s.phase, Phase::Working(_));
    let mut lines = Vec::new();
    if settled(now)
        && last.is_none_or(|last| last.phase != now.phase && !(now.phase == Phase::UpToDate && settled(last)))
    {
        match &now.phase {
            Phase::Paused(busy) => lines.push(busy.text().to_owned()),
            Phase::Waiting(why) => lines.push(why.to_string()),
            _ => {}
        }
    }
    let (had, problems) = (last.map_or(&[][..], |l| &l.problems), last.map_or(&[][..], |l| &l.conflicts));
    lines.extend(
        now.conflicts
            .iter()
            .filter(|c| !problems.contains(c))
            .map(|c| format!("{}: {c}", tr("two versions", "deux versions"))),
    );
    lines.extend(now.problems.iter().filter(|p| !had.contains(p)).map(|p| format!("{}: {}", p.path, p.why)));
    if now.phase == Phase::UpToDate && last.is_none_or(|l| l.agreed_at.is_none() || l.files != now.files) {
        lines.push(format!("{}: {}", tr("up to date, files", "à jour, fichiers"), number(now.files)));
    }
    lines
}

pub fn once(args: &Args) -> Done {
    let (settings, asked) = (settings(args)?, args.clone());
    let following = Following::new(&settings, move |rules| asked.rules_after(rules));
    following.rules(&settings).map_err(text)?;
    let setup::Opened { mut engine, lock: _lock, .. } = setup::open(&settings).map_err(text)?;
    following.follow(&mut engine).map_err(text)?;
    let ask = Ask { deletions: args.has("confirm-deletions"), ..Ask::everything() };
    let mut report = block_on(engine.pass(&ask)).map_err(text)?;
    for _ in 1..TRIES {
        if report.paused.is_some() || unfinished(&report).is_empty() {
            break;
        }
        std::thread::sleep(AGAIN);
        let before = report;
        report = block_on(engine.pass(&ask)).map_err(text)?;
        add(&mut report, before);
    }
    tell(&report);
    if let Some(busy) = report.paused {
        return Err(busy.text().to_owned());
    }
    let unfinished = unfinished(&report);
    for path in &unfinished {
        tell!("{path}: {}", tr("it changes while it is read", "il change pendant sa lecture"));
    }
    match report.problems.len() + unfinished.len() {
        0 => Ok(()),
        n => Err(format!(
            "{} {}",
            number(n),
            tr("files or folders could not be synced", "fichiers ou dossiers n'ont pas pu être synchronisés")
        )),
    }
}

fn unfinished(report: &Report) -> BTreeSet<&VaultPath> {
    let known = |path: &VaultPath| report.problems.iter().any(|problem| problem.path == *path);
    report.again.iter().filter(|path| !known(path)).collect()
}

fn add(report: &mut Report, before: Report) {
    report.sent += before.sent;
    report.received += before.received;
    report.merged += before.merged;
    report.trashed += before.trashed;
    report.conflicts.splice(0..0, before.conflicts);
}

fn tell(report: &Report) {
    for (n, what) in [
        (report.sent, tr("sent", "envoyés")),
        (report.received, tr("received", "reçus")),
        (report.merged, tr("merged", "fusionnés")),
        (report.trashed, tr("moved to the trash", "mis à la corbeille")),
    ] {
        if n > 0 {
            say!("{} {what}", number(n));
        }
    }
    for copy in &report.conflicts {
        say!("{}: {copy}", tr("two versions", "deux versions"));
    }
    for skipped in &report.skipped {
        tell!("{}: {skipped}", tr("not synced", "non synchronisé"));
    }
    for problem in &report.problems {
        tell!("{}: {}", problem.path, problem.why);
    }
}

pub fn status(args: &Args) -> Done {
    let settings = for_now(args)?;
    let Some(saved) = setup::remembered(&settings).map_err(text)? else {
        say!("{}", tr("never synced yet", "jamais synchronisé encore"));
        return Ok(());
    };
    let there = || saved.rows.values().filter(|row| row.there().is_some());
    say!("{}: {}", tr("Bucket", "Bucket"), settings.place.endpoint);
    say!("{}: {}", tr("This device", "Cet appareil"), settings.name);
    say!("{}: {}", tr("Files", "Fichiers"), number(there().count()));
    say!("{}: {}", tr("Left out here", "Laissés de côté ici"), number(there().filter(|row| row.left_out).count()));
    let waiting = setup::unsent(&settings, &saved).map_err(text)?;
    say!("{}: {}", tr("Waiting", "En attente"), number(waiting.len()));
    if let Some(at) = saved.rows.values().filter_map(|row| Some(row.remote.as_ref()?.at)).max() {
        let at = clock::local_at(at.div_euclid(1000));
        say!(
            "{}: {:04}-{:02}-{:02} {:02}:{:02}",
            tr("Last change", "Dernier changement"),
            at.0,
            at.1,
            at.2,
            at.3,
            at.4
        );
    }
    Ok(())
}

pub fn rules(args: &Args) -> Done {
    let mut settings = settings(args)?;
    if !args.rules.is_empty() || args.has("reset") || args.has("no-default-excludes") {
        let before = if args.has("reset") { Rules::defaults() } else { settings.rules.clone() };
        let rules = args.rules_after(before);
        let changed = Settings::change(&settings.root, |settings| settings.set_rules(rules)).map_err(text)?;
        settings = changed.unwrap_or(settings);
        tell!(
            "{}",
            tr(
                "Kept. A sync that runs follows them within a few seconds.",
                "Enregistré. Une synchronisation en cours les suit après quelques secondes."
            )
        );
    }
    if let Some(warning) = settings.warning() {
        tell!("{warning}");
    }
    for line in &settings.rules {
        say!("{line}");
    }
    Ok(())
}
