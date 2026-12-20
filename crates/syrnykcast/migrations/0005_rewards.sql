-- Channel point rewards, their redemptions, and tokens for programs such as the RustTheater OBS plugin.
-- Titles are unique regardless of letter case, as on Twitch, so the plugin can match rewards by title.
CREATE TABLE rewards (
  id TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  title_key TEXT NOT NULL UNIQUE,
  prompt TEXT NOT NULL DEFAULT '',
  cost INTEGER NOT NULL,
  enabled INTEGER NOT NULL DEFAULT 1,
  paused INTEGER NOT NULL DEFAULT 0,
  color TEXT NOT NULL,
  input_required INTEGER NOT NULL DEFAULT 0,
  max_per_stream INTEGER,
  max_per_user_per_stream INTEGER,
  cooldown_seconds INTEGER,
  auto_fulfill INTEGER NOT NULL DEFAULT 0,
  position INTEGER NOT NULL DEFAULT 0,
  source_ref TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
-- Redemptions keep the title and price they had, so history survives a deleted or edited reward.
CREATE TABLE redemptions (
  id TEXT PRIMARY KEY,
  reward_id TEXT NOT NULL,
  reward_title TEXT NOT NULL,
  color TEXT NOT NULL,
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  display_name TEXT NOT NULL,
  input TEXT NOT NULL DEFAULT '',
  cost INTEGER NOT NULL,
  status TEXT NOT NULL,
  handled_by TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX redemptions_status ON redemptions(status, created_at);
CREATE INDEX redemptions_reward ON redemptions(reward_id, created_at);
CREATE INDEX redemptions_person ON redemptions(person_id, created_at);
-- Only a hash of each token is kept; the token itself is shown once when it is made.
CREATE TABLE app_tokens (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  token_hash TEXT NOT NULL UNIQUE,
  scopes TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  last_used_at INTEGER,
  revoked_at INTEGER
);
