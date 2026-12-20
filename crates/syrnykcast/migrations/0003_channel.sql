CREATE TABLE emotes (
  name TEXT PRIMARY KEY,
  hash TEXT NOT NULL,
  animated INTEGER NOT NULL,
  bytes INTEGER NOT NULL,
  created_by TEXT NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE TABLE language_allowlist (
  platform TEXT NOT NULL,
  platform_user_id TEXT NOT NULL,
  display_name TEXT NOT NULL,
  added_by TEXT NOT NULL,
  added_at INTEGER NOT NULL,
  PRIMARY KEY (platform, platform_user_id)
);
