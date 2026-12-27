-- A Patreon charge whose patron has not signed in to the site with Patreon yet: the tier it gives
-- waits here, at most one per Patreon account, until that account signs in (`patreon`).
CREATE TABLE patreon_waiting (
  user_id TEXT PRIMARY KEY,
  payment TEXT NOT NULL,
  tier INTEGER NOT NULL,
  at INTEGER NOT NULL
);
