-- Clips kept on the site and shown in its chat as cards (requirements В-119, В-121).
-- The video is <data>/clips/kept/<id>.mp4 and its frame <id>.jpg.
CREATE TABLE kept_clips (
  id INTEGER PRIMARY KEY,
  -- The author: the provider's stable id, never a name.
  person_id TEXT NOT NULL,
  title TEXT NOT NULL,
  duration_ms INTEGER NOT NULL,
  bytes INTEGER NOT NULL,
  created_at INTEGER NOT NULL,
  -- A frame for the card was made.
  has_frame INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX kept_clips_person ON kept_clips(person_id, created_at);
-- The card of a message that shows a kept clip, as JSON.
ALTER TABLE messages ADD COLUMN clip TEXT;
