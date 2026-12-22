-- Version 3. Choices made in the window, such as the home country, as one JSON text per key.

CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT;

-- The location data uses ZZ, "Undefined", for addresses it knows nothing about.
UPDATE connections SET country_code = NULL, country = NULL WHERE country_code = 'ZZ';
