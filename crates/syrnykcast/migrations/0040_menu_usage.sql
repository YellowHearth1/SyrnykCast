-- What each person uses from the chat's menus (requirement В-638): bot commands, rewards for
-- points, emoji and stickers. `rank` is the base-2 logarithm of a score that halves every two
-- weeks, plus the time of the last use in half-lives, so ordering by it orders by the score now
-- without recomputing every row. Deleted together with the person.
CREATE TABLE menu_usage (
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  kind TEXT NOT NULL,
  item TEXT NOT NULL,
  rank REAL NOT NULL,
  uses INTEGER NOT NULL,
  last_used_ms INTEGER NOT NULL,
  PRIMARY KEY (person_id, kind, item)
) WITHOUT ROWID;
CREATE INDEX menu_usage_rank ON menu_usage (person_id, kind, rank);
