# Syncing a vault

A vault is a folder of plain files. There are three ways to have the same notes on every computer:

- **Stacks Sync** keeps your devices the same all the time, through storage of your own, encrypted.
- **Git** keeps every past version, when you ask. It works beside Stacks Sync: one for now, one for history and backup.
- **A cloud folder** (iCloud, Dropbox) needs nothing else. Use it alone: two programs that move the same files at the same time fight, and a git repository inside a cloud folder ends up corrupted.

## With Stacks Sync

Your devices meet in a *bucket*: a space you rent from a storage provider. Stacks is made for Cloudflare R2, and works with any S3-compatible service that can refuse to write an object twice; it checks that at the start. One device is enough: the bucket is then an encrypted copy of your vault.

Everything is encrypted before it leaves your computer, names included, with methods chosen to hold against a quantum computer too. Your provider sees sizes, dates and how many objects there are. Nothing else. Nobody can open the vault for you: **if you lose every device, what is in the bucket is lost too**. Keep two devices, or a backup.

### Make the bucket

With Cloudflare:

1. In the dashboard, open **R2** and create a bucket. Leave it private.
2. In **Manage API tokens**, create a token with the permission **Object Read & Write**, for this bucket only.
3. Note the **Access Key ID**, the **Secret Access Key**, and the address for S3 clients, like `https://<account>.r2.cloudflarestorage.com`.

### The first device

Open **Settings**, **Sync & backup**, **Stacks Sync**, and give the address, the bucket's name and the two keys. The access keys and the vault's key go to your system's keychain, never in a file of the vault.

Your files are sent, then every change a second or two after you save. What other devices write arrives within a few seconds.

### Another device

1. On a device that is in the vault, choose **Add a device…**. It shows a code. It is good once, for ten minutes.
2. On the new one, choose **Join a vault…**, pick a folder, and paste the code.
3. A moment later both show a number. If it is the same, say yes on the first device.

Give the code to nobody else. Your notes stay closed to who has it, but it holds your access key, which opens the bucket even after the ten minutes. If the two numbers differ, refuse: somebody else used the code. [Change the access key](#change-the-access-key), then make another code.

If you copied the code, Stacks takes it off the clipboard when it is of no more use. A program that keeps the history of your clipboard still has it: erase it there.

The folder of the new device may hold notes already. Files that are the same are left alone. For one that differs, the vault's version keeps the name, and yours is written beside it as a conflict copy.

### Choose what this device syncs

Each device has its own list of rules, one a line. Capitals do not count: `Drafts/` also leaves out `drafts/`. The last rule that fits a file decides:

| Rule | Leaves out |
|---|---|
| `Drafts/` | the folder `Drafts`, wherever it is |
| `/Archive/` | the one at the top of the vault |
| `*.psd` | files by their name |
| `type:pdf` | a kind of file: `note`, `pdf`, `image`, `media`, `other` |
| `ext:mp4` | an extension |
| `larger:50MB` | large files |
| `!Drafts/keep.md` | nothing: brings back what a rule above it left out |

A sync that runs without a window follows new rules within a few seconds. What you change counts once you press Enter or **Done**; Escape leaves the rules as they were. What the rules let through is sent at once, and cannot be taken back from the bucket.

The list starts with `.git`, `.trash/`, `.obsidian/` and temporary files. They are rules like the others: change or remove them. Stacks warns you if you remove the one for `.git`, because two devices that write in one repository soon damage it.

A file left out is not a file deleted. It stays on the disk where it is, and on the other devices. Remove the rule, and it is synced again.

### When two devices change the same file

- Changes to different lines of a note are merged.
- When the same lines changed, or the file is not text, both versions are kept: the other one goes beside yours, as `Note (conflict 2026-10-09 laptop).md`. The [vault health](health.md) page lists them.
- A file deleted on one device and changed on another stays, changed.
- A file deleted on another device goes to the trash here.
- A file and a folder cannot have one name. If one device makes the file and another the folder, both are kept: the file takes the name of a conflict copy.
- If a large part of the vault disappears at once, as when a disk is not plugged in, nothing is deleted elsewhere. Stacks asks you first.
- A folder of the vault that is a disk of its own, a USB disk or a network share, may be unplugged: what it held is not taken for deleted, and waits for it.

Files over 32 MB are received last, a part at a time, so that a film on its way in never holds back your notes. If the line drops, it goes on from there. If Stacks is closed meanwhile, that file starts again. A large file on its way out does hold back what you write meanwhile, until it is sent.

### Beside git

Sync carries your files, and each computer's `.git` folder stays its own. What arrives by sync is a change that is not committed yet; what a `git pull` changes is sent to the others. While a merge or a rebase is under way, sync waits, so that no conflict marker reaches another device. It sees this in the vault's repository, or in a larger one that holds the vault, but not in a repository inside the vault.

One device that commits and pushes is enough to keep the history.

### A device you lost

Open **Settings**, **Sync & backup**, and take the device off. The vault's key is changed, and the device reads nothing written after that. It keeps what it had.

Then [change the access key](#change-the-access-key). Until you do, someone with the lost device could still delete or replace objects in the bucket, though not read what you write.

When two devices have the same name, the start of their number is beside it. Each device marks itself in its own settings: look there for the number of the one you still have.

If anything in the bucket was deleted or replaced that way, the other devices notice, stop, and say so. They change none of your files.

### Change the access key

Devices added with a code have the key of the one that made the code. So the order counts:

1. At your provider, make a new key for the same bucket.
2. On each device that stays, this one included, open **Settings**, **Sync & backup**, **Change the access key…**, and give the new one. Without a window: `stacks-sync reconnect`, once the sync of the folder is stopped.
3. At your provider, delete the old key.

Nothing changes on a device if the new key does not open the vault, or if the bucket lacks the last changes the device has seen. One you forgot says that the bucket refused the access key: give it the new one then.

### Stop syncing

Leaving a vault erases its keys from this device. Your files stay. A device that left, or that you lost, is still in the list, so make sure that another one syncs before you leave. On the last device, nobody can open the bucket any more, and what was only there is lost, such as files a rule left out and you then deleted. Stacks asks you before.

### Without a window: `stacks-sync`

On a server, a small computer, or anywhere without a display, `stacks-sync` does the same as the app. [Installing](install.md#stacks-sync) says where to get it.

```
stacks-sync join ~/Notes            # asks for the code of another device
stacks-sync run ~/Notes             # syncs until it is stopped
```

`stacks-sync init` makes a new vault, `invite` adds a device, `once` syncs once and ends, with an error if a file or a folder could not be synced, `status` says where things are. `stacks-sync --help` lists everything, and the options that choose files: `--exclude Drafts/`, `--include-type pdf`, `--max-size 50MB`.

A computer with no keychain needs `--key-file`: the keys go to a file only you can read. To start with the computer, with systemd:

```
systemctl --user enable --now "stacks-sync@$(systemd-escape --path ~/Notes).service"
loginctl enable-linger
```

The app and `stacks-sync` do not sync one folder at the same time. `stacks-sync run` waits while the app is open, and goes on when it closes. If it stops, see [Troubleshooting](troubleshooting.md#the-stacks-sync-service-does-not-start-again).

A network disk or a USB disk can take the place of the bucket: `stacks-sync init ~/Notes --folder-bucket /media/disk/stacks`.

### Limits

- Old versions and deleted files stay in the bucket, encrypted, and take space. Nothing cleans them yet.
- Links to other folders (symbolic links) are not followed.
- Permissions are not carried: a file arrives like any new file of that device. What only you could read may be read by others there, and a script may have to be made executable again.
- A name that one of your computers cannot write, such as `What?.md` on Windows, stays on the others and is reported on that one.
- There is no Stacks on a phone yet.

## With a cloud folder

Put the vault in a folder synced by iCloud, Dropbox, Google Drive or Syncthing. Stacks [follows what changes there](vault.md#changes-from-other-programs). Nothing more is needed, and nothing else should sync it.

## With git

`Ctrl + Shift + S`, or **Sync with git** in the palette, does everything in the background while you keep typing:

1. The open notes are saved, and everything that changed is committed, with the message `Stacks: sync`.
2. What the server has is fetched and merged.
3. The result is sent. If another computer pushed in the meantime, Stacks fetches and merges again, three times at most, then asks you to try again.

![The git sync: commit, then fetch, merge and push, again while the server rejects the push, three times at most](img/git-sync.svg)

A message says what was sent and received, or why it failed. The sync button, at the bottom of the panel or of the rail, turns while it runs; a red dot says the last sync of this vault failed.

### Conflicts

- Two computers that changed different notes, or different parts of the same note, are merged without a question.
- When the same lines changed on both sides, both versions are kept, as Dropbox and Syncthing do. The note keeps the version of this computer. The other one is written next to it as `Note (conflict 2026-10-09 laptop).md`, and the sync completes. The [vault health](health.md) page lists these copies, to compare and keep one.
- You never get `<<<<<<<` markers in a note once a sync is over. A merge that cannot be finished is taken back. If Stacks is killed in the middle of one, the next sync finishes it, and keeps what you wrote in the note meanwhile.
- A note deleted on one side and edited on the other stays, edited.
- A note renamed on one side and edited on the other is a conflict two copies cannot settle: the sync stops, changes nothing, and asks you to merge with git yourself.
- Line endings are never converted.

### A vault not in git yet

The same command says what the sync does, and asks for the address of an *empty* repository. `Esc` leaves everything as it is. Create one on GitHub, GitLab or Codeberg, or on any server you reach by SSH with `git init --bare notes.git`. Stacks then connects the vault and sends its notes.

The trash (`.trash`) is left out of the repository, through a `.gitignore`. A repository that already has a history is not overwritten.

### On another computer

**Clone a vault from a git address…**, in the palette or on the welcome screen, asks for the address and a folder, then opens the clone as the vault. The vault's folder is named after the last part of the address, without `.git`, and must not exist yet. Vaults are cloned one at a time. If the open vault cannot be left when the clone is ready (it is syncing, or a note cannot be saved), Stacks says where the clone is, and **Switch vault** lists it.

### Requirements

- `git` must be installed, and able to reach the repository without asking anything: an SSH key, or a credential helper for HTTPS.
- Stacks never shows a password prompt: ssh runs in batch mode, unless you set `GIT_SSH_COMMAND` yourself. A refused sign-in is reported.
- Without `git`, the sync says so. On macOS, git comes with Apple's developer tools: run `xcode-select --install` in the Terminal.
- When the server stops answering, the sync gives up after about a minute, says so, and you can try again.
- Without a name and an email in the git configuration, the commits are signed `Stacks`.

### Commands that a vault brings

A `.git` folder can name commands that git runs by itself: hooks, and settings such as `core.fsmonitor`, `core.sshCommand` or a filter. A clone never brings any, but a vault received as an archive, or copied from another computer, may. Before the first sync that would run them, Stacks shows them and asks. Enter does not answer this question: press **Allow**, with the mouse or by Tab. Your answer is kept on this computer, and you are asked again only if they change. The commands of your own git settings are not concerned.

### What it refuses

Stacks refuses to sync, says why, and touches nothing, when it finds:

- a merge or a rebase in progress that Stacks did not start;
- a detached HEAD;
- a branch that follows no branch of the server;
- a locked index;
- a vault that is only a folder of a larger repository;
- a vault that is your home folder, or holds it: your private keys and passwords would be sent with your notes.

### Limits

- Syncing with git happens when you ask, not on a timer, nor when quitting.
- There is no Stacks on a phone, where the repository stays readable with another app.
