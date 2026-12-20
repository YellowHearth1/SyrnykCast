-- Earlier names of the site's people (В-536): the chat announces a change and
-- the profile lists the names a person had before, so nobody is surprised by who is who.
CREATE TABLE name_history (
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  old_name TEXT NOT NULL,
  new_name TEXT NOT NULL,
  changed_at INTEGER NOT NULL
);
CREATE INDEX name_history_person ON name_history(person_id, changed_at);
