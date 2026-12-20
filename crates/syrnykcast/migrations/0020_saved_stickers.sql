-- Stickers a person saved from the chat to send again (requirement В-453). Only a pointer to the
-- picture that is already in the site's store, taken from a sticker the chat really showed.
CREATE TABLE saved_stickers (
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  hash TEXT NOT NULL,
  name TEXT NOT NULL,
  animated INTEGER NOT NULL,
  -- The message it was saved from.
  message_id TEXT NOT NULL,
  saved_at INTEGER NOT NULL,
  PRIMARY KEY (person_id, hash)
);
