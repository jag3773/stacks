use std::{
    io::{BufRead, IsTerminal, Write},
    time::Duration,
};

use logic::{lang::tr, sync::filter::Rules};
use replica::{
    settings::{KeysIn, Settings},
    setup::{self, Wish},
};
use sync::{SyncError, bucket::s3::Place};

use crate::{Done, args::Args, folder, settings, text};

fn wish(args: &Args) -> Result<Wish, String> {
    Ok(Wish {
        root: folder(args)?,
        name: args.value("name").map_or_else(platform::git::host, str::to_owned),
        rules: args.rules_after(Rules::defaults()),
        classical: args.has("allow-classical"),
        keys: if args.has("key-file") { KeysIn::File } else { KeysIn::Keychain },
    })
}

fn set_up(args: &Args, e: SyncError) -> String {
    let hint = tr(
        "On a computer without a keychain, --key-file keeps the keys in a file only you can read.",
        "Sur un ordinateur sans trousseau, --key-file garde les clés dans un fichier que vous seul pouvez lire.",
    );
    match e {
        SyncError::Keys(_) if !args.has("key-file") => format!("{e}\n{hint}"),
        e => text(e),
    }
}

fn place(args: &Args) -> Result<Option<Place>, String> {
    if let Some(path) = args.value("folder-bucket") {
        let path = std::fs::canonicalize(path).map_err(|e| format!("{path}: {e}"))?;
        let endpoint = format!("{}{}", setup::FOLDER, path.display());
        return Ok(Some(Place { endpoint, bucket: String::new(), region: String::new() }));
    }
    let Some(endpoint) = args.value("endpoint") else { return Ok(None) };
    let missing = || "--bucket: ".to_owned() + tr("a value is missing", "il manque une valeur");
    let bucket = args.value("bucket").ok_or_else(missing)?.to_owned();
    Ok(Some(Place { endpoint: endpoint.to_owned(), bucket, region: args.value("region").unwrap_or("auto").to_owned() }))
}

fn secret(variable: &str, question: &str) -> Result<String, String> {
    if let Ok(value) = std::env::var(variable) {
        return Ok(value);
    }
    if std::io::stdin().is_terminal() {
        eprint!("{question} ");
        std::io::stderr().flush().ok();
    }
    let value = platform::prompt::hidden_line(|| tell!("{}", tr("(it will show)", "(elle s'affichera)")));
    let value = value.map_err(|e| e.to_string())?.trim().to_owned();
    if value.is_empty() {
        Err(format!("{variable}: {}", tr("a value is missing", "il manque une valeur")))
    } else {
        Ok(value)
    }
}

fn access() -> Result<(String, String), String> {
    Ok((
        secret("STACKS_SYNC_ACCESS_KEY", tr("Access key ID:", "Identifiant de la clé d'accès :"))?,
        secret("STACKS_SYNC_SECRET_KEY", tr("Secret access key:", "Clé d'accès secrète :"))?,
    ))
}

pub fn ask(question: &str) -> Result<String, String> {
    if std::io::stdin().is_terminal() {
        eprint!("{question} ");
        std::io::stderr().flush().ok();
    }
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).map_err(|e| e.to_string())?;
    Ok(line.trim().to_owned())
}

pub fn init(args: &Args) -> Done {
    let (wish, place) = (wish(args)?, place(args)?);
    let Some(place) = place else {
        return Err(tr("which bucket? See --help", "quel bucket ? Voir --help").to_owned());
    };
    let (access, secret) = match place.endpoint.starts_with(setup::FOLDER) {
        true => Default::default(),
        false => access()?,
    };
    let made = setup::create(&wish, place, &access, &secret).map_err(|e| set_up(args, e))?;
    say!("{}", tr("The vault is in the bucket.", "Le coffre est dans le bucket."));
    say!(
        "{}",
        tr(
            "Only its devices can read it. Add a second one, or keep a copy of this folder elsewhere: if every device is lost, nobody can open what is in the bucket.",
            "Seuls ses appareils peuvent le lire. Ajoutez-en un deuxième, ou gardez une copie de ce dossier ailleurs : si tous les appareils sont perdus, personne ne peut ouvrir ce qui est dans le bucket.",
        )
    );
    next(&made);
    Ok(())
}

fn next(made: &Settings) {
    if let Some(warning) = made.warning() {
        tell!("{warning}");
    }
    say!("stacks-sync run {}", made.root.display());
}

pub fn join(args: &Args) -> Done {
    let code = match args.plain.get(1).map(|a| a.to_string_lossy().into_owned()) {
        None => ask(tr("Pairing code:", "Code d'association :"))?,
        Some(arg) => {
            let refused = || {
                tr(
                    "the code opens your bucket, and every program of this computer can read a command line: paste it when asked, or give @FILE. This one was shown: make another",
                    "le code ouvre votre bucket, et chaque programme de cet ordinateur peut lire une ligne de commande : collez-le quand il est demandé, ou donnez @FICHIER. Celui-ci a été montré : faites-en un autre",
                )
            };
            let file = arg.strip_prefix('@').ok_or_else(refused)?;
            std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?
        }
    };
    let waiting = setup::join(wish(args)?, &code, place(args)?).map_err(|e| set_up(args, e))?;
    let number = again(|| waiting.number())?;
    say!("{} {number}", tr("This device shows", "Cet appareil affiche"));
    say!(
        "{}",
        tr(
            "Say yes on the other device if it shows the same number. Waiting…",
            "Acceptez sur l'autre appareil s'il affiche le même numéro. En attente…",
        )
    );
    let made = again(|| waiting.granted())?;
    say!("{}", tr("This device is in.", "Cet appareil est accepté."));
    next(&made);
    Ok(())
}

fn again<T>(ask: impl Fn() -> Result<Option<T>, SyncError>) -> Result<T, String> {
    loop {
        match ask() {
            Ok(Some(answer)) => return Ok(answer),
            Err(SyncError::Bucket(e)) if e.passes() => {}
            Err(e) => return Err(text(e)),
            Ok(None) => {}
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

pub fn reconnect(args: &Args) -> Done {
    let (settings, place) = (settings(args)?, place(args)?);
    let there = place.as_ref().unwrap_or(&settings.place);
    let access = if there.endpoint.starts_with(setup::FOLDER) { None } else { Some(access()?) };
    setup::reconnect(&settings, place, access, args.has("allow-classical")).map_err(text)?;
    say!("{}", tr("The vault is there, and opens.", "Le coffre est là, et s'ouvre."));
    Ok(())
}

pub fn leave(args: &Args) -> Done {
    let settings = settings(args)?;
    let last = setup::is_last(&settings);
    if !args.has("yes") {
        let sure = tr("Add --yes if you are sure.", "Ajoutez --yes si vous êtes sûr.");
        match &last {
            Ok(false) => {
                let text = tr(
                    "this folder forgets the vault's keys. Other devices are listed, but one that was lost, or that left, is listed still: make sure that one of them syncs. Without any, nobody can open what is in the bucket.",
                    "ce dossier oublie les clés du coffre. D'autres appareils sont listés, mais un appareil perdu ou parti l'est encore : vérifiez que l'un d'eux synchronise. Sans aucun, personne ne peut ouvrir ce qui est dans le bucket.",
                );
                return Err(format!("{text} {sure}"));
            }
            Ok(true) => {
                let text = tr(
                    "this is the only device of the vault: once its keys are erased, nobody can open what is in the bucket, and files that are left out or deleted here are lost.",
                    "c'est le seul appareil du coffre : une fois ses clés effacées, personne ne peut ouvrir ce qui est dans le bucket, et les fichiers exclus ou supprimés ici sont perdus.",
                );
                return Err(format!("{text} {sure}"));
            }
            Err(e) => {
                let text = tr(
                    "it is not known whether another device still has the vault's keys",
                    "on ne sait pas si un autre appareil a encore les clés du coffre",
                );
                return Err(format!("{text} ({e}). {sure}"));
            }
        }
    }
    setup::leave(&settings).map_err(text)?;
    say!(
        "{}",
        tr(
            "This folder is not synced any more. Its files stay here.",
            "Ce dossier n'est plus synchronisé. Ses fichiers restent ici.",
        )
    );
    if matches!(last, Ok(true)) {
        say!("{}", tr("Nobody can open the bucket now.", "Personne ne peut plus ouvrir le bucket."));
    }
    Ok(())
}
