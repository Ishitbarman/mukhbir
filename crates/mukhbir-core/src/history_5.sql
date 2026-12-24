-- Version 5. A log of Mukhbir's firewall rules. Windows Firewall decides what is blocked, never
-- this table. It only remembers since when, and whether a block has failed.

CREATE TABLE firewall_rules (
    id      TEXT PRIMARY KEY,
    program TEXT NOT NULL,
    created INTEGER NOT NULL,
    removed INTEGER, -- NULL while Windows has the rule.
    failed  INTEGER  -- When the blocked app went online anyway.
) STRICT;
