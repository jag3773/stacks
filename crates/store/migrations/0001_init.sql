-- The index of a vault. Everything here is derived from the files and can be deleted at any time.
-- A change to this file, or to what the parser keeps, moves `VERSION` in src/index/schema.rs: an older
-- database is then deleted and built again, never migrated.

-- Every visible file. `path` is the key everywhere: relative, `/` separators, NFC accents.
CREATE TABLE files (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    path      TEXT NOT NULL UNIQUE,
    disk_name TEXT NOT NULL,             -- its name as the disk spells it
    note      INTEGER NOT NULL,          -- 1: a Markdown note, 0: another file
    template  INTEGER NOT NULL,          -- a note of the templates folder: no tag, link, alias or property
    size      INTEGER NOT NULL,          -- size and mtime are the fingerprint
    mtime     INTEGER NOT NULL,          -- nanoseconds since 1970
    hash      BLOB,                      -- of the content; NULL when it was not read
    state     INTEGER NOT NULL,          -- index::State
    title     TEXT NOT NULL,
    words     INTEGER NOT NULL
);

CREATE TABLE folders (path TEXT PRIMARY KEY, disk_name TEXT NOT NULL) WITHOUT ROWID;

CREATE TABLE tags (
    file INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    ord  INTEGER NOT NULL,
    tag  TEXT NOT NULL,                  -- as written, without `#`
    key  TEXT NOT NULL,                  -- in lowercase
    PRIMARY KEY (file, ord)
) WITHOUT ROWID;
CREATE INDEX tags_key ON tags(key);

CREATE TABLE aliases (
    file  INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    ord   INTEGER NOT NULL,
    alias TEXT NOT NULL,
    PRIMARY KEY (file, ord)
) WITHOUT ROWID;

-- Links as written: what they reach is worked out when asked, since it depends on every other file.
CREATE TABLE links (
    file   INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    ord    INTEGER NOT NULL,
    line   INTEGER NOT NULL,             -- from 1
    text   TEXT NOT NULL,                -- the line, shortened
    target TEXT NOT NULL,                -- without anchor nor alias; empty for a link inside the note
    anchor TEXT,
    embed  INTEGER NOT NULL,
    key    TEXT NOT NULL,                -- the last part of the target, folded, without `.md`
    PRIMARY KEY (file, ord)
) WITHOUT ROWID;
CREATE INDEX links_key ON links(key);

CREATE TABLE properties (
    file  INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    ord   INTEGER NOT NULL,
    key   TEXT NOT NULL,
    value TEXT NOT NULL,                 -- JSON: null, true, 1, "text", ["a", "b"]
    PRIMARY KEY (file, ord)
) WITHOUT ROWID;
CREATE INDEX properties_key ON properties(key);

-- Words of every readable note, to find candidates. The text itself is not kept: it is read from the file.
-- The accents and vowel signs of every script stay inside their word (categories Mn and Mc).
CREATE VIRTUAL TABLE search USING fts5(
    title, body,
    content = '', contentless_delete = 1, prefix = '2 3',
    tokenize = "unicode61 remove_diacritics 2 categories 'L* N* Co Mn Mc'"
);
