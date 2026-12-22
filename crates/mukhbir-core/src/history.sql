-- Version 1. Never edit this once it has shipped. Add a new version instead.
-- Times are milliseconds since 1970.

CREATE TABLE apps (
    id   INTEGER PRIMARY KEY,
    key  TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    path TEXT -- NULL when it couldn't be read without admin rights.
) STRICT;

CREATE TABLE scripts (
    id      INTEGER PRIMARY KEY,
    key     TEXT NOT NULL UNIQUE,
    app_id  INTEGER NOT NULL REFERENCES apps (id),
    path    TEXT NOT NULL,
    package TEXT
) STRICT;

CREATE TABLE connections (
    id              INTEGER PRIMARY KEY,
    app_id          INTEGER REFERENCES apps (id), -- NULL when the process had already ended.
    script_id       INTEGER REFERENCES scripts (id),
    script_status   TEXT NOT NULL
        CHECK (script_status IN ('notAHost', 'identified', 'notIdentified', 'needsAdmin')),
    services        TEXT NOT NULL, -- A JSON list.
    pid             INTEGER NOT NULL,
    process_started INTEGER NOT NULL, -- 0 when unknown. NULLs would never count as equal.
    protocol        TEXT NOT NULL,
    local_address   TEXT NOT NULL,
    remote_ip       TEXT NOT NULL,
    remote_port     INTEGER NOT NULL,
    -- About this connection only. Many websites can share one address.
    domain          TEXT,
    domain_source   TEXT,
    country_code    TEXT,
    country         TEXT,
    owner           TEXT,
    asn             INTEGER,
    started         INTEGER NOT NULL,
    last_seen       INTEGER NOT NULL,
    ended           INTEGER, -- NULL while it's open.
    source          TEXT NOT NULL,
    CHECK ((domain IS NULL) = (domain_source IS NULL)),
    CHECK ((script_id IS NOT NULL) = (script_status = 'identified'))
) STRICT;

-- The same connection can't be open twice.
CREATE UNIQUE INDEX open_connections
    ON connections (protocol, pid, process_started, local_address, remote_ip, remote_port)
    WHERE ended IS NULL;
CREATE INDEX connections_by_start ON connections (started);
CREATE INDEX connections_by_end ON connections (ended);

-- Remembers what is not new. It refers to no other table on purpose, so the cleanup of old
-- connections can never remove anything here.
CREATE TABLE first_seen (
    kind       TEXT NOT NULL CHECK (kind IN ('app', 'script', 'domain', 'ip')),
    key        TEXT NOT NULL,
    first_seen INTEGER NOT NULL,
    source     TEXT NOT NULL,
    PRIMARY KEY (kind, key)
) STRICT, WITHOUT ROWID;
