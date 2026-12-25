-- Chat messages are kept only as long as the streamer chooses (one day by default). What the
-- statistics need from a removed message stays as a count: per day, per author and platform, for
-- people (`kind` 'people': not the owner, not a bot) and for the rest ('other').
CREATE TABLE chat_tallies (
  day INTEGER NOT NULL,
  kind TEXT NOT NULL,
  platform TEXT NOT NULL,
  author_id TEXT NOT NULL,
  person_id TEXT,
  author_name TEXT NOT NULL,
  n INTEGER NOT NULL,
  last_at INTEGER NOT NULL,
  PRIMARY KEY (day, kind, platform, author_id)
);
CREATE INDEX chat_tallies_person ON chat_tallies(person_id, day) WHERE person_id IS NOT NULL;
-- How many people's messages a stream had, written before its messages are removed.
ALTER TABLE streams ADD COLUMN chat_messages INTEGER;
