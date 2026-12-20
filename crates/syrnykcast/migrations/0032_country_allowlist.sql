-- Pass codes from the country refusal page that the owner or an admin let in (В-664). Codes are
-- random and say nothing about a person; nothing else about refused visitors is stored.
CREATE TABLE country_allowlist (
    code TEXT PRIMARY KEY,
    note TEXT NOT NULL DEFAULT '',
    added_at INTEGER NOT NULL
);
