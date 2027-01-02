# Decisions

What was chosen, and why. Each can be changed by the owner. [design.md](design.md) says how the app behaves as a result.

## Foundations

| Decision | Why | Turned down |
|---|---|---|
| A desktop app on GPUI, with a light phone app possible later | The fastest desktop, and Bref is a working note app to start from | One Tauri codebase: a web view is about as fast as Obsidian. Flutter: no editor to start from |
| A hard fork of Bref at `v0.4.9` | A tag to start from and no upstream merges: a later fix of Bref arrives as a hand-picked commit | Following upstream |
| GPUI 0.3 and Rust 1.101 | The renderer and text code of 0.2.2 were replaced upstream, and every screen built on it would make the move harder. `gpui-macros` 0.3.0 needs Rust 1.100 | Staying on 0.2.2 |
| English only for now, with `tr` kept | One language to get right until the app is stable; the texts stay ready for others | Following the system's language; taking `tr` out |
| No comments in the code | A comment goes stale and is believed. The code is read instead, and reasons live in this document | |
| Any licence that MIT code can be shipped with | `deny.toml` is the list. GPL, LGPL and AGPL would change the licence of the app; the NC and ND licences of Creative Commons forbid uses that MIT allows | A short list with exceptions for each crate |

## The vault and the index

| Decision | Why | Turned down |
|---|---|---|
| SQLite in the cache folder, compiled in | Disposable: the vault stays complete without it | A database in the vault |
| A file's key has NFC accents, and the index keeps the disk's spelling | The same note has one path on macOS and Linux, and can still be opened on both | The disk's own spelling as the key |
| A note is saved by exchanging two files, then looking at the one that came out | A plain rename lost about one save in a hundred of an editor that saved without a pause | Check, then rename |
| Renaming the file when its title changes is a setting, off by default | Obsidian does not tie the two together, and a `README.md` would be renamed | Always on |
| A hand-written reader of links and tags | No CommonMark library knows wikilinks, `%%` and `#tags`, and the editor needs one line at a time | A CommonMark library |
| A YAML library (`saphyr`) to read properties, and a line-level edit to write one | Obsidian accepts YAML that a hand-written reader misses. Writing the whole block again would change what the user did not touch | Parse and write back |
| Documents in a database of their own | Each change to the parser of notes would otherwise read every PDF again | Tables in `index.sqlite`; running `rga`, which needs three programs |
| Groups of three letters for the text of documents | `view` is found in `interview`, as `rga` does | Whole words |

## The library

| Decision | Why | Turned down |
|---|---|---|
| citeproc-js in QuickJS for citations | It is the plugin's own processor, so both write the same text | `hayagriva`: 226 of 800 test references came out different |
| PDFium through raw bindings, with the rules of PDF.js ported | BSD licence, and the same annotations as the plugin. The `stroke_color` and `fill_color` of `pdfium-render` crash: never call them | MuPDF, which is AGPL |
| Parabloom shipped as a separate program | It links MuPDF, so linking it would put the whole app under the AGPL | Linking it; asking the user to install it; writing it again over PDFium |
| The library reaches the computer through traits, and `crates/host` is their one real implementation | The app and the agent server share one way to write and to ask, and the library still compiles for the web | One implementation in each program |
| Only one program does the automatic work on a vault | Two would file the same source twice | |

## Sync

| Decision | Why | Turned down |
|---|---|---|
| A bucket in place of a server | A write that fails if the object exists is all that two devices need to agree on an order. Nothing of ours to host, and one device is enough | A hub of our own; device to device, where both must be awake; a Durable Object or D1, which tie sync to one provider |
| The next log entry is asked for every few seconds | One small read, and nothing to run. A push channel can come beside it | A push service from the start |
| Three-way merge and conflict copies | Obsidian, git and any editor write plain files and keep no record of each edit, which a CRDT needs | A CRDT (Automerge, Yjs) |
| No path left out by the code | What to sync is the user's choice, `.git` included, with a warning | A fixed list |
| The default rule is `.git`, with no slash | In a worktree or a submodule it is a file | `.git/` |
| Leaving always asks for a yes | A device cannot take itself off the log, and one that was lost is listed too: no list proves that another device still has the keys | A mark of departure in the log, which would say nothing of the lost ones |
| Capitals do not count in rules | On a disk that ignores them, `.GIT` is `.git`, and git would run the commands it finds there | As in `.gitignore` |
| Hybrid keys and signatures, and X-Wing for the first | A hybrid holds while either half does, and X-Wing is a published combination | Post-quantum alone; a combination of our own |
| XChaCha20-Poly1305, with a random nonce for each object | Its nonce is long enough to be drawn at random for ever. A counter would go back when a device loses its state, and a nonce used twice breaks the encryption | AES-GCM or ChaCha20-Poly1305, whose nonces are too short for that; a counter |
| A file written less than about three seconds ago is read again, whatever its date says | Some disks date files to two seconds, so two writes can have one date | Trusting date and size at once |
| A field for a key takes its room at once | A text that grows leaves copies of itself in memory, and wiping the field does not reach them | An ordinary field |
| Random names for contents | A name made from the content says when two are equal | A keyed hash |
| Pieces of 8 MiB, each an object | A cut upload goes on from the last piece, and a change near the end of a file sends its end only | Multipart uploads |
| A server without the post-quantum exchange is refused by default | The setup is new: nothing older has to be kept working | Accepting both |
| Two crates, `sync` and `replica` | A phone uses the engine with a side of its own | One crate |
| An S3 client that does no network itself (`rusty-s3`), over `ureq` | One HTTP library in the app, and the engine compiles for the web | The AWS SDK, which brings a runtime |
| Patterns on `regex` | `globset` matches bytes, so `?` misses an accented letter | `globset` |
| `keyring-core` and one store for each system | `keyring` keeps its first failure until the program ends, which a service cannot live with | `keyring` |
| `stacks-sync` for Linux is built with musl | It starts on any distribution, with nothing to install but the list of certificates | glibc, which asks for the version of the machine that built it |

## Versions held back

`Cargo.lock` descends from GPUI's own. Many versions are the ones GPUI already brings, which keeps the program small.

| Crate | Held at | Why |
|---|---|---|
| `notify` | 7 | 8 needs a `bitflags` that would move GPUI's lock |
| `ureq` | 3.3 | Later versions encrypt with aws-lc, which is more C to build, in place of ring |
| `rustls` | `ring` for lookups, as `ureq`; `aws-lc-rs` for sync alone | `ring` has no post-quantum key exchange. Each client names its own: with both there, rustls has no default |
| `sha2` | 0.10, and 0.11 as `sha2-next` for sync | The key and signature crates of sync need 0.11 |
| `pdfium-render` | =0.9.8, `pdfium_8179` | The build that `cargo xtask pdfium` downloads |

## Build

| Decision | Why |
|---|---|
| Fat LTO, one codegen unit | 6% smaller than thin LTO, and no slower |
| `opt-level = "s"` for diagrams, formulas, PDF export and D-Bus | Another 6% off, and no gesture is slower. The editor, GPUI, text shaping and search keep full speed: everything at `s` would cost 15% on each keystroke |
| Dependencies optimised in development builds | Text shaping and layout run in most tests |
| `GIT_DEFAULT_HASH: sha256` in the workflows | This repository names its commits by SHA-256, and the checkout action assumes the older names |
| The macOS image is signed ad hoc | There is no Apple Developer account, so it is not notarized |
| Updates are signed with an Ed25519 key of our own | Anyone who can replace a file of a release can replace its sum too. A key that is not in the repository makes an automatic installation safe without an Apple Developer account, which would also take away the warning at the first launch |
| What is signed is a statement: version, file name and sum | A signature of the file alone would let an older version, or another file, be served as the new one |
| The key is a secret of the `release` environment, which only version tags reach | The release workflow also runs on branches, and those runs must not be able to sign |
| `rustix` for the exchange of the two apps | It is in the lock file already, and offers the system's exchange of two names without `unsafe` |
| `ExecStart=:` in the service of `stacks-sync` | The colon stops systemd from replacing a `$` in the name of the folder |
