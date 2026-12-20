-- People who follow the channel on this site. A row stays when someone stops following, so the
-- channel is announced only on the first follow and follow-unfollow cannot flood the alerts.
CREATE TABLE follows (
  person_id TEXT PRIMARY KEY REFERENCES people(id) ON DELETE CASCADE,
  active INTEGER NOT NULL DEFAULT 1,
  first_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX follows_active ON follows(active);
