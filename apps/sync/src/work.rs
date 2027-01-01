//! The commands that sync, and that say how it goes.

use std::{sync::mpsc, time::Duration};

use futures::executor::block_on;
use logic::{
    lang::{number, tr},
    sync::filter::Rules,
};
use platform::clock;
use replica::{
    live::{Live, Phase, Status, may_pass},
    settings::Settings,
    setup,
};
use sync::{
    SyncError,
    engine::{Ask, Report},
};

use crate::{Done, args::Args, settings, text};

/// Between two tries at a folder that another program syncs, or that is not there.
const BUSY: Duration = Duration::from_secs(5);

/// The settings for this run: the options of the line come after the rules kept, and are not kept.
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
        // Read again each time: the rules may have changed in the app meanwhile.
        match Live::start(&for_now(args)?, move |status| drop(tell.send(status.clone()))) {
            // The app syncs the folder itself, most often: the turn of this one comes when it closes. Or a disk is not
            // plugged in yet, at the start of the computer.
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
    // The thread alone tells now: when it ends, so does this.
    drop(tell);
    let mut last: Option<Status> = None;
    for status in told {
        for line in news(last.as_ref(), &status) {
            say!("{line}");
        }
        if let Phase::Stopped(why) = &status.phase {
            // A service manager would start it again for nothing, and hide why: the reason is the last line.
            return Err(why.to_string());
        }
        last = Some(status);
    }
    Ok(())
}

/// What a journal is told: each change of state once, and never each step.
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
    let setup::Opened { mut engine, lock: _lock, .. } = setup::open(&for_now(args)?).map_err(text)?;
    let ask = Ask { deletions: args.has("confirm-deletions"), ..Ask::everything() };
    let report = block_on(engine.pass(&ask)).map_err(text)?;
    tell(&report);
    if let Some(busy) = report.paused {
        return Err(busy.text().to_owned());
    }
    match report.problems.len() {
        0 => Ok(()),
        n => {
            Err(format!("{} {}", number(n), tr("files could not be synced", "fichiers n'ont pas pu être synchronisés")))
        }
    }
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
    let settings = settings(args)?;
    let Some(saved) = setup::remembered(&settings).map_err(text)? else {
        say!("{}", tr("never synced yet", "jamais synchronisé encore"));
        return Ok(());
    };
    let there = || saved.rows.values().filter(|row| row.there().is_some());
    say!("{}: {}", tr("Bucket", "Bucket"), settings.place.endpoint);
    say!("{}: {}", tr("This device", "Cet appareil"), settings.name);
    say!("{}: {}", tr("Files", "Fichiers"), number(there().count()));
    say!("{}: {}", tr("Left out here", "Laissés de côté ici"), number(there().filter(|row| row.left_out).count()));
    let waiting = saved.rows.values().filter(|r| !r.left_out && r.local.map(|l| l.hash) != r.there().map(|v| v.hash));
    say!("{}: {}", tr("Waiting", "En attente"), number(waiting.count()));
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
        let before = if args.has("reset") { Rules::defaults() } else { settings.rules };
        settings.rules = args.rules_after(before);
        settings.save().map_err(text)?;
        tell!(
            "{}",
            tr(
                "Kept. A sync that runs must be started again to follow them.",
                "Enregistré. Une synchronisation en cours doit être relancée pour les suivre."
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
