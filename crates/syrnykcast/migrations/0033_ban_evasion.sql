-- Signs that a banned person came back through another account (В-703, В-704).
-- Only keyed hashes are stored: HMAC-SHA-256 with the server's own secret `identity_pepper`.
-- No browser marker, no e-mail address and no IP address is ever written here, and every row
-- goes away together with the account or the linked identity it belongs to.

-- The verified e-mail address the provider gave for this identity, hashed.
ALTER TABLE identities ADD COLUMN email_hash TEXT;
CREATE INDEX identities_email ON identities(email_hash) WHERE email_hash IS NOT NULL;

-- Every browser marker the site has handed out, hashed; the primary key keeps them unique.
CREATE TABLE browser_markers (
  marker_hash TEXT PRIMARY KEY,
  created_at INTEGER NOT NULL
);

-- Which people signed in from which browser.
CREATE TABLE person_markers (
  marker_hash TEXT NOT NULL REFERENCES browser_markers(marker_hash) ON DELETE CASCADE,
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  last_seen INTEGER NOT NULL,
  PRIMARY KEY (marker_hash, person_id)
);
CREATE INDEX person_markers_person ON person_markers(person_id);

-- A marker nobody uses any more is forgotten as well.
CREATE TRIGGER person_markers_forget AFTER DELETE ON person_markers
WHEN NOT EXISTS (SELECT 1 FROM person_markers WHERE marker_hash = OLD.marker_hash)
BEGIN
  DELETE FROM browser_markers WHERE marker_hash = OLD.marker_hash;
END;

-- The moderators' queue «Схоже на обхід бана».
CREATE TABLE ban_evasion_notices (
  id TEXT PRIMARY KEY,
  -- The account that signed in from a banned person's browser.
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  -- The banned person it resembles.
  banned_person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  -- The automatic ban; NULL when the account belongs to staff, who are only reported.
  sanction_id TEXT,
  created_at INTEGER NOT NULL,
  -- NULL while open; 'keep' (the ban stays) or 'release' (another person, never banned again).
  decision TEXT,
  decided_by TEXT NOT NULL DEFAULT '',
  decided_at INTEGER
);
CREATE INDEX ban_evasion_open ON ban_evasion_notices(decision, created_at);
CREATE INDEX ban_evasion_pair ON ban_evasion_notices(person_id, banned_person_id);
