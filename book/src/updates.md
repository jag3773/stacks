# Updates

Once a day, in the background, Stacks asks GitHub whether a newer version exists. If so, a discreet banner at the bottom of the window says so.

## Updating

Where Stacks can install itself, the banner offers **Update** (also **Update Stacks to …** in the palette). It downloads the new version, installs it, and restarts. Your notes are saved first. If one cannot be, Stacks says so and stays open, with your text: save it, then quit to start the new version.

| Installed with | What Update does |
|---|---|
| macOS `.dmg` | replaces `Stacks.app` in place, and opens it again. It needs write access to the folder that holds it: `/Applications` for most people. |

Elsewhere (compiled from source), the banner links to the download page. Follow [Upgrading](install.md#upgrading).

If an update fails, Stacks stays as it was and says why.

## Trust

Stacks downloads over HTTPS only, and checks the file against the SHA-256 sum that GitHub publishes with the release. The files are not signed (see [Install](install.md#macos)), so an update is as trustworthy as downloading the same file by hand from the repository's releases.

## Privacy

The check is the only network request the app makes for itself until you press **Update**. Looking up a source for the library asks the services that know it. It runs `curl` against `api.github.com/repos/thinkwithstacks/stacks/releases/latest`, which sees your IP address and the client name `stacks`, and nothing else. Without `curl`, or offline, nothing is shown.

## Controls

- **Check now**: type `check for updates now` in the palette, or press **Check now** in **Updates & about** of the [settings tab](settings.md#the-settings-tab). Stacks answers that it is up to date, shows the banner, or says why it cannot tell: no connection, no version published yet, or GitHub refusing the request for a while. This works even when the daily check is off.
- **Stop or resume the daily check**: the **Check for updates** switch of the settings tab, or `updates` in the palette. The choice is kept as `updates=off` in the [`settings` file](settings.md#the-settings-file), and the time of the last check in the `update` file, both in the [configuration folder](vault.md#configuration-files).
