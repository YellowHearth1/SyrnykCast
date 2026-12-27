-- The number of a deleted clip is never given to a new one: links and chat cards of the old clip
-- would show the new one. AUTOINCREMENT needs a new table; the rows keep their numbers.
CREATE TABLE kept_clips_new (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  person_id TEXT NOT NULL,
  title TEXT NOT NULL,
  duration_ms INTEGER NOT NULL,
  bytes INTEGER NOT NULL,
  created_at INTEGER NOT NULL,
  has_frame INTEGER NOT NULL DEFAULT 0
);
INSERT INTO kept_clips_new (id, person_id, title, duration_ms, bytes, created_at, has_frame)
  SELECT id, person_id, title, duration_ms, bytes, created_at, has_frame FROM kept_clips;
DROP TABLE kept_clips;
ALTER TABLE kept_clips_new RENAME TO kept_clips;
CREATE INDEX kept_clips_person ON kept_clips(person_id, created_at);
-- Clips deleted before this version still stand in chat cards: numbering goes on after them.
INSERT INTO sqlite_sequence (name, seq)
  SELECT 'kept_clips', 0 WHERE NOT EXISTS (SELECT 1 FROM sqlite_sequence WHERE name = 'kept_clips');
UPDATE sqlite_sequence SET seq = MAX(
    seq,
    COALESCE((SELECT MAX(CAST(json_extract(clip, '$.id') AS INTEGER)) FROM messages WHERE clip IS NOT NULL), 0)
  ) WHERE name = 'kept_clips';
-- The clips section looks up the card of every clip.
CREATE INDEX messages_clip ON messages(json_extract(clip, '$.id')) WHERE clip IS NOT NULL;
