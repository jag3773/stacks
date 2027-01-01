-- What a device remembers of its sync (`sync::model::Saved`). It can be deleted at any time: the folder and the log are
-- then read again. A later version adds a file beside this one and never changes it: see MIGRATIONS in src/state.rs.

-- One row at most. NULL: never written.
CREATE TABLE progress (
    one    INTEGER PRIMARY KEY CHECK (one = 1),
    head   TEXT,                     -- JSON: model::Head
    roster TEXT,                     -- JSON: model::Roster
    claims TEXT                      -- JSON: [model::Claim]
);
INSERT INTO progress (one) VALUES (1);

-- What is known of each path. One with nothing to remember has no row.
CREATE TABLE paths (
    path TEXT PRIMARY KEY,           -- relative to the vault, as `VaultPath` writes it
    row  TEXT NOT NULL               -- JSON: model::Row
) WITHOUT ROWID;

-- Pieces sent to the bucket that no entry names yet.
CREATE TABLE sent (
    id    INTEGER PRIMARY KEY,
    piece TEXT NOT NULL              -- JSON: model::Piece
);
