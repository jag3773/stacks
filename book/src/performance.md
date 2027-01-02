# Performance

Measured before the first release, on a shared virtual machine with four cores running Linux.

## Opening a big vault

Stacks keeps an index of each vault in the cache folder of your system. The first time, it reads every note; after that, only those that changed. Measured on a vault of 21,000 notes (84 MB on disk), files already in the system's cache:

| | First time | Next times |
|---|---|---|
| The window is made | 6 ms | 5 ms |
| The notes are listed | 3.3 to 5.7 s | 0.21 to 0.29 s |
| What changed since is read too | the same | 0.54 to 0.71 s |

The window is timed without a screen: what the system adds before you see it is not counted.

A search of the whole vault takes 0.4 to 1.2 s there: it reads the files, so it finds any piece of a word. The palette asks the index, which finds words by their beginning.

## Typing, the palette and memory

On vaults of 30-line notes linked to each other. Measured without a display: drawing comes on top.

| Vault | 1,000 notes | 5,000 notes | 20,000 notes |
|---|---|---|---|
| A letter in a note of 5,000 lines | 2.4 to 2.5 ms | 2.4 to 2.6 ms | 2.3 to 2.7 ms |
| The palette opens | 4 to 5 ms | 6 to 7 ms | 19 to 21 ms |
| A letter in the palette | 3.0 to 3.3 ms | 3.8 to 4.2 ms | 4.0 to 4.5 ms |
| A note written by another program, work in the window's thread | 11 to 12 ms | 25 to 30 ms | 90 to 99 ms |
| Memory of the benchmark | 76 MB | 164 MB | 329 MB |

## Measuring on your machine

```bash
cargo test --release --locked -- --ignored --nocapture bench
```
