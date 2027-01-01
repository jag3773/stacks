CREATE TABLE files (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    path      TEXT NOT NULL UNIQUE,
    disk_name TEXT NOT NULL,
    note      INTEGER NOT NULL,
    template  INTEGER NOT NULL,
    size      INTEGER NOT NULL,
    mtime     INTEGER NOT NULL,
    hash      BLOB,
    state     INTEGER NOT NULL,
    title     TEXT NOT NULL,
    words     INTEGER NOT NULL
);

CREATE TABLE folders (path TEXT PRIMARY KEY, disk_name TEXT NOT NULL) WITHOUT ROWID;

CREATE TABLE tags (
    file INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    ord  INTEGER NOT NULL,
    tag  TEXT NOT NULL,
    key  TEXT NOT NULL,
    PRIMARY KEY (file, ord)
) WITHOUT ROWID;
CREATE INDEX tags_key ON tags(key);

CREATE TABLE aliases (
    file  INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    ord   INTEGER NOT NULL,
    alias TEXT NOT NULL,
    PRIMARY KEY (file, ord)
) WITHOUT ROWID;

CREATE TABLE links (
    file   INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    ord    INTEGER NOT NULL,
    line   INTEGER NOT NULL,
    text   TEXT NOT NULL,
    target TEXT NOT NULL,
    anchor TEXT,
    embed  INTEGER NOT NULL,
    key    TEXT NOT NULL,
    PRIMARY KEY (file, ord)
) WITHOUT ROWID;
CREATE INDEX links_key ON links(key);

CREATE TABLE properties (
    file  INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    ord   INTEGER NOT NULL,
    key   TEXT NOT NULL,
    value TEXT NOT NULL,
    PRIMARY KEY (file, ord)
) WITHOUT ROWID;
CREATE INDEX properties_key ON properties(key);

CREATE VIRTUAL TABLE search USING fts5(
    title, body,
    content = '', contentless_delete = 1, prefix = '2 3',
    tokenize = "unicode61 remove_diacritics 2 categories 'L* N* Co Mn Mc'"
);
