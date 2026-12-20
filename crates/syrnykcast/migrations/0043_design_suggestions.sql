-- Designs viewers offer the streamer for the site's gallery (В-173). The streamer adds or turns
-- down each one; nothing reaches other viewers before that.
CREATE TABLE design_suggestions (
  id INTEGER PRIMARY KEY,
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  code TEXT NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE INDEX design_suggestions_person ON design_suggestions(person_id);
