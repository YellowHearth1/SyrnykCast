-- When a picture of a pack was last sent, so a pack nobody uses can go (В-469).
ALTER TABLE packs ADD COLUMN used_at INTEGER NOT NULL DEFAULT 0;
UPDATE packs SET used_at = updated_at;
