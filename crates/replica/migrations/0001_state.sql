
CREATE TABLE progress (
    one    INTEGER PRIMARY KEY CHECK (one = 1),
    head   TEXT,
    roster TEXT,
    claims TEXT
);
INSERT INTO progress (one) VALUES (1);

CREATE TABLE paths (
    path TEXT PRIMARY KEY,
    row  TEXT NOT NULL
) WITHOUT ROWID;

CREATE TABLE sent (
    id    INTEGER PRIMARY KEY,
    piece TEXT NOT NULL
);
