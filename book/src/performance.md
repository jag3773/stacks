# Performance

Measured on the author's machine (Intel Core i9-13900H, Linux, release build), on vaults of 30-line notes linked to each other.

The tables under *The app*, *One gesture* and *Large files* are those of Bref 0.4.9, the app Stacks comes from. They have not been measured again on that machine; what was measured on Stacks is under [Opening a big vault](#opening-a-big-vault) and [Stacks itself](#stacks-itself).

## The app

| Vault | 1,000 notes | 5,000 notes | 20,000 notes |
|---|---|---|---|
| Window on screen | 75 ms | 60 ms | 75 ms |
| Vault indexed, in the background | 20 ms | 90 ms | 275 ms |
| Palette: to open, then per letter | 1.7 ms, 1.5 ms | 3.6 ms, 1.9 ms | 11 ms, 4 ms |
| A note written by another program shows up | in 0.3 to 0.45 s | in 0.3 to 0.45 s | in 0.4 to 0.55 s |
| Memory | 62 MB | 86 MB | 180 MB |

At rest, it uses 0.3 % of one processor core.

## Opening a big vault

Stacks keeps an index of each vault in the cache folder of your system. The first time, it reads every note; after that, only those that changed. Measured on a vault of 21,000 notes (84 MB on disk), files already in the system's cache, on a shared virtual machine with four cores:

| | First time | Next times |
|---|---|---|
| The window is made | 6 ms | 5 ms |
| The notes are listed | 3.3 to 5.7 s | 0.21 to 0.29 s |
| What changed since is read too | the same | 0.54 to 0.71 s |

The window is timed without a screen: what the system adds before you see it is not counted.

A search of the whole vault takes 0.4 to 1.2 s there: it reads the files, so it finds any piece of a word. The palette asks the index, which finds words by their beginning.

## One gesture

The time spent between a key and the frame it hands to the graphics card, measured without a display. Drawing comes on top; a screen at 120 Hz leaves 8 ms for both.

| Gesture | Work before the frame is drawn |
|---|---|
| A letter in a short note | 1.1 ms |
| A letter in a note of 1,000 lines | 1.2 ms |
| A letter, an arrow or Enter in a note of 5,000 lines | 1.2 to 1.5 ms |
| A letter in a table of 400 rows | 3.0 ms |
| One notch of the mouse wheel | 1.1 ms |

## Large files

- A table of 1,400 rows with a running total in each row: about 25 ms per keystroke. See [Formulas](tables.md#formulas).
- A table of 300,000 rows in a note opens in about 40 ms, and typing in it takes under 10 ms. See [Very large tables](tables.md#very-large-tables).
- A CSV file of a million rows is parsed in under a tenth of a second, and a million rows cost about 12 MB. See [CSV and TSV files](csv.md).

## Stacks itself

The same benchmarks, run on Stacks before its first release, without a display, on a shared virtual machine with four cores. It is slower than the machine above, so the two sets of figures do not compare.

| Vault | 1,000 notes | 5,000 notes | 20,000 notes |
|---|---|---|---|
| A letter in a note of 5,000 lines | 2.4 to 2.5 ms | 2.4 to 2.6 ms | 2.3 to 2.7 ms |
| The palette opens | 4 to 5 ms | 6 to 7 ms | 19 to 21 ms |
| A letter in the palette | 3.0 to 3.3 ms | 3.8 to 4.2 ms | 4.0 to 4.5 ms |
| A note written by another program, work in the window's thread | 11 to 12 ms | 25 to 30 ms | 90 to 99 ms |
| Memory of the benchmark | 76 MB | 164 MB | 329 MB |

## Where the figures come from

The first table comes from the running app (window, memory, outside change) and from the scale benchmark (index, palette). The others come from benchmarks run without a display. To measure on your machine:

```bash
cargo test --release --locked -- --ignored --nocapture bench
```

Each benchmark reads its parameters from environment variables named in its doc comment.
