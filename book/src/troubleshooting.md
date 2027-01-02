# Troubleshooting

## The window takes two seconds to open (Linux)

Another Vulkan driver is slow to load. Stacks already skips the NVIDIA one when the machine has no NVIDIA card, unless you set `VK_LOADER_DRIVERS_DISABLE` yourself. To see what remains, run `VK_LOADER_DEBUG=driver stacks` in a terminal.

## The window does not open, with an error about a surface or an adapter

There is no usable Vulkan driver. Install the one for your GPU: `vulkan-intel`, `vulkan-radeon`, `nvidia-utils`… on Arch; `mesa-vulkan-drivers` on Ubuntu.

## macOS refuses to open Stacks

The app is not notarized. See [macOS](install.md#macos) for the one-time step.

## Bold text is not bold

The font you picked is a variable font, which the text engine cannot embolden. [Pick another font](settings.md#fonts), or none to go back to the built-in ones.

## A note was not renamed after I changed its title

Files keep their name unless you turn on **Rename the file when its title changes**, in the settings (Editor). With it on, a note keeps its name if another note already has the new one, or if the file name did not match the title before the change. See [Names and renaming](vault.md#names-and-renaming).

## A message says something could not be saved

Stacks never drops a failed write in silence. A message at the bottom names what was lost: the settings, the shortcuts or the layout of the panes (the configuration folder is read-only or full), a pasted picture (the vault folder cannot be written), or a note whose links could not follow a rename (it stays as it was: fix its links by hand). Check that the folder exists and can be written, then do it again.

## Changes made elsewhere show up late

Stacks is told by the system when the vault changes, and also looks at it every 30 seconds in case an event got lost. When the system cannot watch the folder, it looks every two seconds: on some network drives, or when Linux has run out of inotify watches. In that case, raise `fs.inotify.max_user_watches`.

See [Changes from other programs](vault.md#changes-from-other-programs).

## Sync with git fails

`git` must reach the repository without asking anything, and the vault must be in a plain state. See [Requirements](sync.md#requirements) and [What it refuses](sync.md#what-it-refuses).

## Stacks Sync waits

Something is in the way that may pass. Nothing is lost: your changes stay in the folder, and Stacks tries again by itself, every few seconds at first, then up to five minutes apart. What it says is at the bottom of the window, and in **Settings**, **Sync & backup**. `stacks-sync` prints it; for a service, read it with `journalctl --user -u 'stacks-sync@*'`.

| It says | What to do |
|---|---|
| the computer is offline, or the server cannot be reached | Check the network, and the bucket's address if this is new. |
| the bucket did not answer in time | Nothing, unless it lasts: a slow line, or a fault at your provider. |
| the bucket is busy | Nothing. Your provider asks to slow down, or has a fault. |
| the bucket's folder is not there | The bucket is a folder on a disk: plug the disk in. |
| no bucket has this name | If the bucket is a folder, plug its disk in. Otherwise it was deleted or renamed at your provider: bring it back under its name. |
| the bucket refuses this computer's time: check its clock | Set the clock, or turn on the automatic time of your system. |
| the server offers no post-quantum key exchange | See [below](#the-server-offers-no-post-quantum-key-exchange). On a network that is not yours, it may be that network: try another. |
| the bucket is at another address, or the bucket answered: … | If it lasts, check at your provider that the bucket is where it was. On the network of a hotel, sign in first. |
| the vault's folder is not there | Plug the vault's disk in, or put the folder back. Nothing is deleted elsewhere. |
| a git merge (a rebase, a cherry-pick, a revert, a bisect) is in progress | Finish it or cancel it with git. Sync goes on by itself after. |
| git is at work in this folder | Nothing. If it lasts while no git runs, a git that was stopped left `.git/index.lock`: remove that file. |
| the sync state: … | The cache of this computer cannot be read or written: the disk is full, most often. |

Of these, three do not end by themselves: a bucket that is gone, a wrong clock, and a server with no post-quantum key exchange. The app says so in a message, with a red mark on the sync button, and still goes on by itself once it is settled.

"Another program is syncing this folder" is not an error: the app and `stacks-sync` take turns, and the first one keeps the folder. `stacks-sync run` waits while the app is open, and goes on when it closes. There is nothing to start again.

## Stacks Sync stops

It needs you. Nothing was deleted or overwritten, here or elsewhere.

| It says | What to do |
|---|---|
| the bucket refused the access key | The key was deleted at your provider, or may not write in this bucket. It needs **Object Read & Write**. Give another one with [Change the access key…](sync.md#change-the-access-key). |
| the sync keys: … | The keychain is locked, does not answer, or has no key for this vault. Unlock it, and start again. On a computer without one, `stacks-sync` needs `--key-file`. |
| … is readable by other users | The file of the keys was opened to others. If nobody read it, `chmod 600` and its path. If somebody may have, take this device off from another one, and add it again. |
| … files are missing from the vault's folder | See [below](#many-files-are-missing). |
| this device was taken off the vault | Someone did it from another device. Your files are here. To come back, stop syncing this folder, then join again with a new code. |
| a newer version of Stacks wrote in this vault | [Update](updates.md) this one. |
| the bucket was emptied or put back to an older state | See [below](#the-bucket-was-emptied-or-put-back). |
| an object of the bucket is damaged, an object is larger than expected | Something else wrote in the bucket, or your provider lost data. Keep the vault's folders as they are, and [report it](https://github.com/thinkwithstacks/stacks/issues), without the keys. |

When you set up or join a vault, what the first table says to wait for is to be settled first, and the form stays open with what you typed. It may also say:

| It says | What to do |
|---|---|
| no bucket has this name | Check the name, and the address. |
| the bucket is at another address | Check the address and the region. |
| the bucket refused the access key | It was mistyped, or may not write in this bucket. |
| this service cannot hold a synced vault | It lets two devices write one object, and would lose changes. Use another provider. |
| this folder is being set up already | The first set-up goes on, even with its form closed. Wait for its message. |
| this is not a pairing code | Copy the whole code, in one piece. |
| this pairing code is too old | It is good for ten minutes. Make another. If it was new, one of the two clocks is wrong. |
| this pairing code was used already | If you did not use it yourself, somebody else has it, and it holds your access key: [change that key](sync.md#change-the-access-key), then make another code. Look at the list of devices too, and take off one you do not know; a device you refused is not in it. |
| this folder is synced already | Stop syncing it first. |

### The server offers no post-quantum key exchange

Stacks asks for a connection that a quantum computer will not open later, and your provider has none. Your notes are encrypted before they leave in any case: whoever records the connection today could learn later the names of the objects, which say nothing, and their sizes. You may accept that: turn on **Accept a server without post-quantum encryption** when you set up the vault or join it, or later in **Change the access key…**, with the keys left empty. With `stacks-sync`, add `--allow-classical` to `init`, `join` or `reconnect`. A company network that reads what goes through it can cause this too.

### Many files are missing

More than half of the files, and more than twenty, or all of them, are gone from the folder. It looks like a disk that is not plugged in, so nothing was deleted elsewhere.

- You did not delete them: bring them back, and sync again.
- You did: answer **Yes, delete them everywhere** when Stacks asks. With `stacks-sync`, run `stacks-sync once ~/Notes --confirm-deletions`, then start it again. On the other devices the files go to the trash.

### The bucket was emptied or put back

The bucket no longer has the last change this device read. To trust it would put old notes in the place of new ones.

If your provider restored the bucket, ask for its latest state. Otherwise start again: stop syncing the folder on each device, make a new vault from the one that has the best copy, and join it from the others. Files that are the same are left alone.

### Some files are not synced

The rest of the vault is. Each has its reason beside its name.

| It says | What to do |
|---|---|
| has a name this disk cannot hold | It holds a character, or a length, that this system refuses. Rename it on another device. A file you had under another name stays there until someone edits it elsewhere; it is then in the trash. |
| already exists | Another file here has the same name in other letters, as `Note.md` and `note.md`. Or a file your rules leave out has the name of a folder that arrives. Or a link has the name of a file that arrives. Rename one. |
| its copy is left out by the rules | The file was changed on two devices, or is a folder on another one. Both versions would be kept, but this device's rules leave out the name of the second. Change [the rules](sync.md#choose-what-this-device-syncs), or make the file the same on both devices by hand. |
| changed meanwhile | Nothing: another program was writing it. It is looked at again. |
| permission denied, the disk is full | What it says. |

### The stacks-sync service does not start again

systemd tries five times in ten minutes, then leaves it. Read the last line of `journalctl --user -u 'stacks-sync@*'`, do what it asks, then:

```
name="stacks-sync@$(systemd-escape --path ~/Notes).service"
systemctl --user reset-failed "$name"
systemctl --user start "$name"
```

If it works but stops when you log out, run `loginctl enable-linger` once.

## Stacks crashed

The last crash is written to the file `crash` of the [configuration folder](vault.md#configuration-files), with the version of Stacks. Attach it to a [bug report](https://github.com/thinkwithstacks/stacks/issues): on Windows, the window has no console to show it.

## Known limits

- The name field of a new folder or a rename only edits at its end: type, or erase with `Backspace`.
- Links written as plain text inside a code block are not followed when a note is renamed.
