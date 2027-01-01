# Install

| Your system | How |
|---|---|
| macOS 13 or later, Apple Silicon | [Disk image](#macos), once there is a release |
| Ubuntu, Linux Mint, Debian | [Build from source](#ubuntu-linux-mint-debian) |
| Fedora | [Build from source](#fedora) |
| Another Linux distribution | [Build from source](#other-linux-distributions) |
| macOS, Intel | [Build from source](#macos) |

There is no package for Windows yet. The code is written with Windows in mind, but nobody has run it there.

Compiling needs [rustup](https://rustup.rs), which fetches the right version of Rust by itself. The first build takes a few minutes.

## macOS

Download `stacks-macos.dmg` from the [latest release](https://github.com/jag3773/stacks/releases/latest). Open it and drag Stacks to Applications.

The app is not notarized, because that needs a paid Apple Developer account. So macOS blocks the first launch:

1. Open Stacks once, and close the message.
2. Open **System Settings**, then **Privacy & Security**.
3. Scroll down and click **Open Anyway**.

Or run this once in a terminal:

```bash
xattr -dr com.apple.quarantine /Applications/Stacks.app
```

The licences of everything in the app are in `Stacks.app/Contents/Resources/Licences`.

**To compile it yourself**, you need Xcode (the full app, for the Metal shader compiler):

```bash
git clone https://github.com/jag3773/stacks.git
cd stacks
cargo build --release --locked -p stacks
cargo xtask pdfium
cargo xtask parabloom
scripts/bundle-macos.sh target/release/stacks 0.1.0 dist/stacks-macos.dmg target/pdfium target/parabloom
```

This makes the disk image in `dist`.

## Ubuntu, Linux Mint, Debian

1. Install the build tools and libraries:

   ```bash
   sudo apt install build-essential pkg-config libfontconfig-dev libfreetype-dev \
     libwayland-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev libvulkan1 \
     fonts-noto-color-emoji
   ```

2. Install [rustup](https://rustup.rs). The `cargo` from apt is usually too old.

3. Build and install:

   ```bash
   git clone https://github.com/jag3773/stacks.git
   cd stacks
   make
   sudo make install
   ```

## Fedora

Follow the [steps above](#ubuntu-linux-mint-debian) with these packages. Their names have not been tested.

```bash
sudo dnf install gcc pkgconf-pkg-config fontconfig-devel freetype-devel \
  wayland-devel libxcb-devel libxkbcommon-devel libxkbcommon-x11-devel vulkan-loader \
  google-noto-color-emoji-fonts
```

## Other Linux distributions

You need:

- the development files of fontconfig, freetype, Wayland, libxcb and libxkbcommon (with its X11 part);
- a Vulkan driver for your GPU;
- an emoji font, such as Noto Color Emoji, for 🎉 in notes and names;
- `curl` and `tar`, for PDFium and Parabloom;
- glibc 2.35 or later, as in Ubuntu 22.04 and Debian 12, to expand highlights to whole paragraphs;
- [rustup](https://rustup.rs).

Then:

```bash
make                    # compiles, fetches PDFium and Parabloom, gathers the licences
sudo make install       # PREFIX=/usr/local by default, PREFIX=/usr for a system-wide install
```

`make install` adds the `stacks` command, the library that reads PDFs, the program that expands highlights, an entry in your application menu, and its icon. `sudo make uninstall` removes them.

## Upgrading

On macOS, Stacks [updates itself](updates.md): click **Update** in the banner. Otherwise:

| Installed with | Upgrade |
|---|---|
| macOS, `.dmg` | the **Update** button of the banner, or download the new `.dmg` and drop Stacks on Applications again |
| `make install` | `git pull`, then `make` and `sudo make install` |
