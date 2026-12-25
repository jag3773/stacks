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

## Fonts

Inter, JetBrains Mono and Space Grotesk (titles) are built into the app. Ideograms and emoji come from a font of your system. See [Fonts](settings.md#fonts).

## Accessibility

- Every view can be reached from the keys.
- Every color pair stays readable in the 13 themes.
- A screen reader cannot read the window yet: the toolkit Stacks is drawn with exposes no accessibility tree.
- Composing text with an input method (Chinese, Japanese, Korean, dead keys) works in notes. In a table cell or a diagram shape, the text is inserted as it is typed.
