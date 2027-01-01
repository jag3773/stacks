# Sync spike report

Task 1 of the [sync plan](plans/2027-01-01-sync.md), 2027-01-01, written once the engine ran. Every claim was run on one Linux machine (x86-64, four cores, shared with other work) unless it is marked *not verified* or *documentation*. The times are of one run each: an order of size, not a benchmark.

## Not verified

Nobody has done these. The first two can change a decision of the [proposal](proposals/2027-01-01-sync.md); all of them are in the owner's [checklist](acceptance.md#10-sync).

- **Cloudflare R2 itself.** No request was ever sent to it: that needs the owner's bucket. Its answers in `crates/sync/tests/fixtures/s3/r2/` are written from its documentation, not recorded.
- **R2's post-quantum TLS.** Whether its S3 address offers X25519MLKEM768. A server that does not is refused by default, so if R2 does not, no vault starts until the user allows it, and the default is to be looked at again.
- **The keychain of macOS**, and what it asks when the app and `stacks-sync` both read one entry.
- **Everything else on macOS**: no build, no test, no disk image was made there with sync in it.
- **Disks that ignore case.** The tests imitate one in memory; no real one was used.
- **Network disks**, for the vault or in the place of a bucket.
- **ARM on Linux.** The release builds it; nobody ran it.
- **systemd at work.** The unit is checked by `systemd-analyze verify`. No service was started: the machine had no systemd running.
- **A slow or cut network, and a large vault over a real line.** Cut writes are tested in memory, and the bucket below was on the same machine.

## Dependencies

`cargo deny check` accepts every licence, source and version of the tree with sync in it. It fails on three advisories (RUSTSEC-2026-0751, and RUSTSEC-2026-0752 twice) about `zgvariant` and `zbus`, which GPUI brought before sync did. Their fix is a change of its own. The Linux keychain uses `zbus` too.

| Need | Used | Instead of what the proposal named |
|---|---|---|
| Receive keys | `x-wing` 0.1.1, over `ml-kem` and `x25519-dalek` | `ml-kem` and a combination of our own |
| Sign | `ml-dsa` 0.1.3 and `ed25519-dalek` 3.0.0 | |
| Seal | `chacha20poly1305` 0.11.0, `hkdf` 0.13.0, SHA-256 | `blake3`, not needed |
| TLS | `aws-lc-rs` 1.20.0, beside `ring` | |
| S3 | `rusty-s3` 0.13.0 | |
| Patterns | `regex`, there already | `globset`, which matches bytes and not letters |
| Keychain | `keyring-core` 1.1.1 and one store for each system | `keyring`, which keeps its first failure for ever |

Whether any of them was audited was not looked into. *Not verified.*

## TLS

Against a server on the same machine, in `crates/platform/src/transfer/tests.rs`, 10 tests passed:

- `ureq` 3.3 takes a second provider: sync connects through `aws-lc-rs`, and lookups keep `ring`.
- The key is agreed by X25519MLKEM768, even when a classical exchange is allowed.
- A classical server is refused before anything is asked of it, and used only if the user allows it.

## The bucket

Against a MinIO server on 127.0.0.1, without TLS:

- `If-None-Match: *` works: the second write of one key answers 412. So do reads of a part, lists and deletions, a wrong key, a missing bucket and a wrong clock. The answers are recorded in `crates/sync/tests/fixtures/s3/minio/`.
- A vault was made, and a second device let in, with two processes of the release build of `stacks-sync`. The two folders were the same at the end.

| Measured on MinIO | |
|---|---|
| First upload: 1,500 notes of 2 kB and one file of 100 MB | 2.3 s |
| The same, received by the second device | 4.4 s |
| A pass with nothing to do | 0.05 to 0.25 s |
| A new note, from saved here to written there, five times | 2.2 to 5.3 s |
| Objects in the bucket at the end | 31 |
| A pairing code | 652 bytes |

The last delay is the design's: 1.5 s without another save, then up to 5 s until the other device asks.

**What polling costs.** One read every 5 s, when nothing changes: 17,280 a day for each device that runs, 1.6 million a month for three. What a provider asks for that is to be read on its price page. *Not verified.*

Not measured: a thousand claims of one key by two processes on a real bucket; packs of 4 and 16 MB. The pack is 8 MiB by choice. For claims, eight threads over one folder in the place of a bucket: of 50 names, each had one winner.

## Keys

- GNOME Keyring, unlocked, in a session of its own: a secret of 20 kB was kept, replaced, read and forgotten.
- A keychain that does not answer is left after its time, and nothing goes to a file by itself.
- The key file has mode 0600. One that others can read is refused.

## The engine

With devices, bucket and disk in memory, all passed: 15 tests of two devices, 7 of pairing and of a device taken off, and 3 of a device killed. One of these stops the engine at each step in turn, runs it again, and compares the folders.

On disk, 25,000 files: what sync remembers of them is saved in 0.45 s and loaded in 0.14 s.

## The program for a computer with no window

| Build of `stacks-sync` | Size | Needs |
|---|---|---|
| glibc, on Ubuntu 24.04 | 12.3 MB | `libc`, `libm`, `libgcc_s`; glibc 2.39, so not Debian 12 |
| musl | 12.6 MB | nothing |

Neither needs a library of a display. The release ships the second. `scripts/try-sync.sh` starts two devices with it, and passes. It reads the system's list of certificates, which a very bare system may lack (`ca-certificates`).
