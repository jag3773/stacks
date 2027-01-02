CREATE TABLE contents (
    id INTEGER PRIMARY KEY,
    hash TEXT NOT NULL UNIQUE,
    state INTEGER NOT NULL,
    tries INTEGER NOT NULL DEFAULT 0,
    done INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE files (
    path TEXT PRIMARY KEY,
    size INTEGER NOT NULL,
    mtime INTEGER NOT NULL,
    content INTEGER NOT NULL REFERENCES contents(id),
    stale INTEGER NOT NULL DEFAULT 0
) STRICT, WITHOUT ROWID;
CREATE INDEX files_content ON files(content);

CREATE TABLE pages (
    id INTEGER PRIMARY KEY,
    content INTEGER NOT NULL REFERENCES contents(id) ON DELETE CASCADE,
    ord INTEGER NOT NULL,
    number INTEGER,
    text TEXT NOT NULL,
    UNIQUE (content, ord)
) STRICT;

CREATE VIRTUAL TABLE grams USING fts5(
    text, content='', contentless_delete=1, detail=none, tokenize='trigram case_sensitive 1'
);
