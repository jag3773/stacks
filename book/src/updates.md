# Updates

Once a day, in the background, Stacks asks GitHub whether a newer version exists. On a Mac it then downloads it, checks it, and installs it when you quit.

## Updating

When a new version is ready, a banner at the bottom of the window says so. You can:

- keep working: the new version is there the next time you open Stacks;
- press **Restart to update** (also **Update Stacks to …** in the palette) to have it at once. Your notes are saved first. If one cannot be, Stacks says so and stays open, with your text: save it, then quit.

| Installed with | What happens |
|---|---|
| macOS `.dmg` | Stacks prepares the new version beside `Stacks.app`, and it takes its place when you quit. It needs write access to the folder that holds it: `/Applications` for most people. |
| `make install`, or compiled from source | The banner links to the download page. Follow [Upgrading](install.md#upgrading). |
| `stacks-sync` for Linux | It does not look for updates. Take the new archive from the [releases](https://github.com/thinkwithstacks/stacks/releases/latest). |

If an update fails, Stacks stays as it was. When the download in the background failed, the banner offers **Update**, which tries again and says why it cannot.

## Trust

Each release has a small file beside the disk image, `stacks-macos.dmg.sig`. It names the version, the file and its SHA-256 sum, and it is signed (Ed25519) with a key that only the makers of Stacks hold. The app carries the public half of that key, and installs a download only if:

- it came over HTTPS from the repository's releases;
- the signature is from that key, for that version and that file;
- the file has the sum that was signed.

So someone who replaces a file of a release, without the key, cannot make Stacks install it.

This is the signature of Stacks, not one of Apple: the app is not notarized, and macOS asks you to confirm the [first launch](install.md#macos). The first copy you download by hand is not checked by Stacks, which is not there yet to do it.

## Privacy

The app makes no other request for itself. Looking up a source for the library asks the services that know it. The check runs `curl` against `api.github.com/repos/thinkwithstacks/stacks/releases/latest`, and the download comes from the same repository on GitHub. GitHub sees your IP address and the client name `stacks`, and nothing else. Without `curl`, or offline, nothing is shown.

## Controls

- **Check now**: type `check for updates now` in the palette, or press **Check now** in **Updates & about** of the [settings tab](settings.md#the-settings-tab). Stacks answers that it is up to date, shows the banner, or says why it cannot tell: no connection, no version published yet, or GitHub refusing the request for a while. This works even when Stacks never checks by itself.
- **Choose what happens**: **Updates** in the settings tab.

| Choice | In the [`settings` file](settings.md#the-settings-file) | What it does |
|---|---|---|
| **Install automatically** | nothing, or `updates=install` | downloads in the background, installs when you quit |
| **Only tell me** | `updates=tell` | shows the banner; nothing is downloaded until you press **Update** |
| **Never check** | `updates=off` | asks GitHub nothing by itself |

`updates` in the palette goes between **Never check** and **Install automatically**. The time of the last check is in the `update` file of the [configuration folder](vault.md#configuration-files).
