-- Version 4. Alerts about new and changed apps.

-- True for what was known before alerts began. Everything saved until now is.
ALTER TABLE first_seen ADD COLUMN baseline INTEGER NOT NULL DEFAULT 0;
UPDATE first_seen SET baseline = 1;

-- The newest signature of each app. A failed check never replaces a good answer here.
CREATE TABLE signatures (
    app_key        TEXT PRIMARY KEY,
    state          TEXT NOT NULL CHECK (state IN ('signed', 'unsigned', 'invalid', 'notChecked')),
    last_publisher TEXT, -- Kept when the signature disappears.
    path           TEXT NOT NULL,
    stamp          TEXT, -- Changes when the file does. NULL when it couldn't be read.
    last_failed    INTEGER NOT NULL,
    checked        INTEGER NOT NULL
) STRICT;

CREATE TABLE alerts (
    id            INTEGER PRIMARY KEY,
    kind          TEXT NOT NULL,
    app_key       TEXT NOT NULL,
    script_key    TEXT,
    old_publisher TEXT,
    new_publisher TEXT,
    count         INTEGER NOT NULL DEFAULT 1,
    created       INTEGER NOT NULL,
    notified      INTEGER, -- NULL until its Windows notification is due, or not wanted.
    dismissed     INTEGER
) STRICT;

CREATE TABLE muted (
    app_key TEXT PRIMARY KEY
) STRICT;

CREATE INDEX connections_by_process ON connections (pid, process_started);
