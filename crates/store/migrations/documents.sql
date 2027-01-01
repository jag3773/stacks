-- The text of the documents of a vault, `documents.sqlite`: a copy, like the index. Reading a library again takes
-- minutes, so it has its own file and its own version (`src/index/documents/mod.rs`).

-- A content, whatever the files that hold it: one that is moved or copied is not read again.
CREATE TABLE contents (
    id INTEGER PRIMARY KEY,
    hash TEXT NOT NULL UNIQUE,
    state INTEGER NOT NULL,
    -- How many readings started and did not end: one that crashes the program is not tried for ever.
    tries INTEGER NOT NULL DEFAULT 0,
    -- The pages read so far.
    done INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE files (
    path TEXT PRIMARY KEY,
    size INTEGER NOT NULL,
    mtime INTEGER NOT NULL,
    content INTEGER NOT NULL REFERENCES contents(id)
) STRICT, WITHOUT ROWID;
CREATE INDEX files_content ON files(content);

CREATE TABLE pages (
    id INTEGER PRIMARY KEY,
    content INTEGER NOT NULL REFERENCES contents(id) ON DELETE CASCADE,
    ord INTEGER NOT NULL,
    -- What the reader calls the page; none in a text without pages.
    number INTEGER,
    text TEXT NOT NULL,
    UNIQUE (content, ord)
) STRICT;

-- Groups of three letters, for the pages a search may be in: `logic::documents::indexed`, and its rowid is the page's.
CREATE VIRTUAL TABLE grams USING fts5(
    text, content='', contentless_delete=1, detail=none, tokenize='trigram case_sensitive 1'
);
