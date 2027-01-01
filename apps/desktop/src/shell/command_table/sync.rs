//! The commands of Stacks Sync. The sync with git is another one, with its own command.

use super::*;

pub(super) fn rows() -> Vec<CommandSpec> {
    vec![
        s::<SetUpSync>()
            .does(|this, window, cx| this.set_up_stacks(window, cx))
            .label(tr("Set up Stacks Sync…", "Configurer Stacks Sync…"))
            .icon("sync.svg")
            .group(Vault)
            .also("s3 bucket r2 cloud devices appareils synchronisation")
            .help(tr(
                "Set up Stacks Sync: this vault kept the same on your devices, encrypted, through a bucket of your own",
                "Configurer Stacks Sync : ce coffre gardé identique sur vos appareils, chiffré, par un bucket à vous",
            ))
            .edit(),
        s::<JoinVault>()
            .does(|this, window, cx| this.join_stacks(window, cx))
            .label(tr("Join a vault…", "Rejoindre un coffre…"))
            .icon("link.svg")
            .group(Vault)
            .also("stacks sync pairing code association appareil")
            .help(tr(
                "Join a vault of another device, with the code it shows (also on the welcome screen)",
                "Rejoindre le coffre d'un autre appareil, avec le code qu'il affiche (aussi sur l'écran d'accueil)",
            ))
            .edit(),
        s::<SyncNow>()
            .does(|this, window, cx| this.stacks_now(window, cx))
            .label(tr("Sync now (Stacks Sync)", "Synchroniser maintenant (Stacks Sync)"))
            .icon("sync.svg")
            .group(Vault)
            .help(tr(
                "Stacks Sync: look at every file now, without waiting",
                "Stacks Sync : examiner tous les fichiers maintenant, sans attendre",
            ))
            .edit(),
        s::<PauseSync>()
            .does(|this, window, cx| this.pause_stacks(window, cx))
            .label(tr("Pause or resume Stacks Sync", "Mettre en pause ou reprendre Stacks Sync"))
            .icon("clock.svg")
            .group(Vault)
            .help(tr(
                "Stacks Sync: pause it for this vault, or take it up again",
                "Stacks Sync : le mettre en pause pour ce coffre, ou le reprendre",
            ))
            .edit(),
        s::<AddDevice>()
            .does(|this, window, cx| this.add_device(window, cx))
            .label(tr("Add a device…", "Ajouter un appareil…"))
            .icon("plus.svg")
            .group(Vault)
            .also("stacks sync pairing code association phone computer ordinateur")
            .help(tr(
                "Stacks Sync: let another device in this vault, with a code good for ten minutes",
                "Stacks Sync : faire entrer un autre appareil dans ce coffre, avec un code valable dix minutes",
            ))
            .edit(),
        s::<SyncSettings>()
            .does(|this, window, cx| this.show_stacks(window, cx))
            .label(tr("Settings of Stacks Sync", "Réglages de Stacks Sync"))
            .icon("gear.svg")
            .group(Vault)
            .also("sync devices rules appareils règles")
            .help(tr(
                "Stacks Sync: its state, the devices, what this device leaves out",
                "Stacks Sync : son état, les appareils, ce que cet appareil exclut",
            ))
            .edit(),
    ]
}
