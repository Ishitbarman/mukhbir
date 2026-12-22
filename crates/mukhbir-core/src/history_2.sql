-- Version 2. An app or script can move to a new version folder. Each connection now remembers
-- where it was at the time. `apps` and `scripts` keep the latest place.

ALTER TABLE connections ADD COLUMN app_path TEXT;
ALTER TABLE connections ADD COLUMN script_path TEXT;

UPDATE connections SET
    app_path = (SELECT path FROM apps WHERE id = app_id),
    script_path = (SELECT path FROM scripts WHERE id = script_id);
