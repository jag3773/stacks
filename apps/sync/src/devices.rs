//! The commands about the devices of a vault. They work while `run` syncs the same folder.

use std::time::Duration;

use futures::executor::block_on;
use logic::lang::tr;
use replica::setup;
use sync::{Member, engine::Engine};

use crate::{Done, args::Args, clean_name, settings, start::ask, text};

pub fn invite(args: &Args) -> Done {
    let settings = settings(args)?;
    let mut engine = setup::aside(&settings).map_err(text)?;
    let invitation = engine.invite(settings.place.clone(), None).map_err(text)?;
    let code = invitation.to_text().map_err(text)?;
    // Alone on the standard output: it can be sent to a file, or to another program.
    say!("{code}");
    tell!(
        "{}",
        tr(
            "Give this code to the new device only. It lets one device in, for ten minutes, but it also holds the access key of your bucket: who kept it can delete objects there until you change that key. Waiting…",
            "Ne donnez ce code qu'au nouvel appareil. Il fait entrer un appareil, pendant dix minutes, mais il contient aussi la clé d'accès de votre bucket : qui l'a gardé peut y effacer des objets tant que vous ne changez pas cette clé. En attente…",
        )
    );
    let guest = loop {
        match block_on(engine.asked(&invitation)).map_err(text)? {
            Some(guest) => break guest,
            None => std::thread::sleep(Duration::from_secs(1)),
        }
    };
    tell!("{} {}", clean_name(&guest.name), tr("asks to join, and shows", "demande à entrer, et affiche"));
    tell!("{}", guest.number);
    let question = tr("Does it show this number? [y/N]", "Affiche-t-il ce numéro ? [o/N]");
    if !args.has("yes") && !matches!(ask(question)?.to_lowercase().as_str(), "y" | "yes" | "o" | "oui") {
        return Err(tr(
            "the device was not let in. If it was not yours, someone else has the code, and the access key in it: make a new key at your provider, and give it to each of your devices with `stacks-sync reconnect`",
            "l'appareil n'a pas été accepté. S'il n'était pas à vous, quelqu'un d'autre a le code, et la clé d'accès qu'il contient : créez une nouvelle clé chez votre fournisseur, et donnez-la à chacun de vos appareils avec `stacks-sync reconnect`",
        )
        .to_owned());
    }
    block_on(engine.admit(&invitation, &guest)).map_err(text)?;
    tell!("{}", tr("The device is in.", "L'appareil est accepté."));
    Ok(())
}

fn read(args: &Args) -> Result<Engine, String> {
    let mut engine = setup::aside(&settings(args)?).map_err(text)?;
    block_on(engine.catch_up()).map_err(text)?;
    Ok(engine)
}

/// The start of a device's name in hexadecimal: enough to tell two devices of one name apart.
fn short(member: &Member) -> String {
    member.id.to_string()[..8].to_owned()
}

pub fn list(args: &Args) -> Done {
    let engine = read(args)?;
    for member in &engine.saved().roster.members {
        let state = match (member.until, member.id == engine.me()) {
            (Some(_), _) => tr("taken off", "retiré"),
            (None, true) => tr("this device", "cet appareil"),
            (None, false) => "",
        };
        say!("{}  {}  {state}", short(member), clean_name(&member.name));
    }
    Ok(())
}

pub fn remove(args: &Args) -> Done {
    let asked =
        args.value("device").ok_or("--device: ".to_owned() + tr("a value is missing", "il manque une valeur"))?;
    let mut engine = read(args)?;
    let members = engine.saved().roster.members.iter().filter(|m| m.until.is_none());
    let found: Vec<Member> = members.filter(|m| m.name == asked || short(m) == asked).cloned().collect();
    let [device] = found.as_slice() else {
        return Err(match found.is_empty() {
            true => format!("{asked}: {}", tr("no device has this name", "aucun appareil ne porte ce nom")),
            false => format!(
                "{asked}: {}",
                tr(
                    "several devices have this name: give the number of one",
                    "plusieurs appareils portent ce nom : donnez le numéro de l'un d'eux"
                ),
            ),
        });
    };
    block_on(engine.revoke(device.id)).map_err(text)?;
    say!(
        "{}",
        tr(
            "The device is taken off, and the key was changed. It keeps what it had. With its access key it could still delete objects, and this device may have the same one: make a new key at your provider, give it to each device that stays with `stacks-sync reconnect`, then delete the old one.",
            "L'appareil est retiré, et la clé a été changée. Il garde ce qu'il avait. Avec sa clé d'accès il pourrait encore effacer des objets, et cet appareil a peut-être la même : créez une nouvelle clé chez votre fournisseur, donnez-la à chaque appareil qui reste avec `stacks-sync reconnect`, puis supprimez l'ancienne.",
        )
    );
    Ok(())
}
