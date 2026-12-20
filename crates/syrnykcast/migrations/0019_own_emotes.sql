-- Emoji from the author's own packs used in a message (В-457, В-458), as JSON
-- [{name, hash, animated}], so every viewer sees them without loading anybody's packs.
ALTER TABLE messages ADD COLUMN own_emotes TEXT;
