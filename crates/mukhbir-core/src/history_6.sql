-- Version 6. Install Watch.

-- The report is kept as it was shown. It's deleted after 90 days, like connections.
CREATE TABLE recordings (
    id      INTEGER PRIMARY KEY,
    started INTEGER NOT NULL,
    stopped INTEGER NOT NULL,
    report  TEXT NOT NULL -- JSON.
) STRICT;

-- Which network owners each domain has been on. Kept for good, like `first_seen`.
CREATE TABLE domain_networks (
    domain     TEXT NOT NULL,
    asn        INTEGER NOT NULL,
    first_seen INTEGER NOT NULL,
    PRIMARY KEY (domain, asn)
) STRICT, WITHOUT ROWID;
