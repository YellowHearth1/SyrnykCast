-- Link previews in chat and the «Медіа» list (В-460, В-461).
-- A preview belongs to a link, not to a message, so one fetch serves every message with it.
CREATE TABLE link_previews (
  url TEXT PRIMARY KEY,
  -- 'page' or 'image'; empty when the link gave nothing to show.
  kind TEXT NOT NULL,
  title TEXT NOT NULL,
  description TEXT NOT NULL,
  site TEXT NOT NULL,
  -- Small picture in the site's store, already past the nudity filter.
  image_hash TEXT,
  animated INTEGER NOT NULL DEFAULT 0,
  fetched_at INTEGER NOT NULL
);
-- Links a person keeps to send again: no picture is uploaded for them, only the link.
CREATE TABLE saved_media (
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  url TEXT NOT NULL,
  saved_at INTEGER NOT NULL,
  PRIMARY KEY (person_id, url)
);
