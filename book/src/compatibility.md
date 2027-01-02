# Compatibility

| System | Status |
|---|---|
| macOS 13 or later, Apple Silicon | what Stacks is made for first. Its tests run there on every change. |
| Linux, Wayland or X11 | its tests run on Ubuntu 24.04 on every change. The app Stacks comes from was made on GNOME. |
| macOS, Intel | should work, built from source. Not tested. |
| Windows | not supported yet. Nobody has built or run it there. |

## Linux

- Stacks needs a working Vulkan driver (Mesa or the vendor one).
- Stacks draws its own title bar, shadow and resize edges, because GNOME under Wayland draws none for applications. Drag the window by the pill at the top right, by the title of the panel, or by the empty part of the rail or of the row of tabs. A double click maximizes it. You can also hold `Alt` and drag from anywhere.

On macOS and Windows, the system title bar is used.

## Stacks Sync

| | Status |
|---|---|
| `stacks-sync` on Linux, x86-64 or ARM, with or without a desktop | one program with nothing to install beside it. Tried on x86-64. |
| `stacks-sync` on macOS | in `Stacks.app/Contents/MacOS`. |
| Cloudflare R2 | what it is made for. Not tried yet with a real bucket. |
| MinIO | tried, on one computer. |
| Amazon S3 and others | should work if the service can refuse to write an object twice: Stacks checks it at the start. Not tried. |
| A server with no post-quantum key exchange | refused, unless you [allow it](troubleshooting.md#the-server-offers-no-post-quantum-key-exchange). |
| A disk shared by several computers in the place of a bucket | in the app, give `file:` and the folder as the address; with `stacks-sync`, `--folder-bucket`. Tried on a local disk, not on a network one. |

Keys are kept in the Keychain on macOS, and on Linux in the keychain of your desktop (the Secret Service: GNOME Keyring was tried). A server that has none keeps them in [a file](sync.md#without-a-window-stacks-sync).

## Fonts

Inter, JetBrains Mono and Space Grotesk (titles) are built into the app. Ideograms and emoji come from a font of your system. See [Fonts](settings.md#fonts).

## Accessibility

- Every view can be reached from the keys.
- Every color pair stays readable in the 13 themes.
- A screen reader cannot use the window yet: Stacks does not name its controls to it.
- Composing text with an input method (Chinese, Japanese, Korean, dead keys) works in notes. In a table cell or a diagram shape, the text is inserted as it is typed.
