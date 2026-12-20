-- Subscribers' own packs of stickers and emoji (В-450…В-452).
CREATE TABLE packs (
  id TEXT PRIMARY KEY,
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  -- 'stickers' or 'emoji'.
  kind TEXT NOT NULL,
  -- Other subscribers may see the pack and add it to their own menu.
  shared INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX packs_person ON packs(person_id);
CREATE TABLE pack_items (
  pack_id TEXT NOT NULL REFERENCES packs(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  hash TEXT NOT NULL,
  animated INTEGER NOT NULL,
  bytes INTEGER NOT NULL,
  -- 'ready' is shown; 'review' waits for the owner (always so when the nudity filter doubts it).
  state TEXT NOT NULL,
  -- Why it waits, in plain words, for the owner.
  note TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  PRIMARY KEY (pack_id, name)
);
CREATE INDEX pack_items_state ON pack_items(state);
-- Other people's shared packs a person added to their own menu.
CREATE TABLE pack_library (
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  pack_id TEXT NOT NULL REFERENCES packs(id) ON DELETE CASCADE,
  added_at INTEGER NOT NULL,
  PRIMARY KEY (person_id, pack_id)
);
