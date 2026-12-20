-- Emoji can be grouped, for example a streamer's own pictures apart from the rest.
ALTER TABLE emotes ADD COLUMN category TEXT NOT NULL DEFAULT '';
CREATE TABLE emote_categories (
  name TEXT PRIMARY KEY,
  position INTEGER NOT NULL DEFAULT 0
);
