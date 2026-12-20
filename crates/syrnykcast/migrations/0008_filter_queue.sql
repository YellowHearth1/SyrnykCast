-- Messages the filters removed. The streamer decides: ban, timeout, immunity or nothing.
-- Rows are forgotten after 30 days whether decided or not.
CREATE TABLE filter_catches (
  id TEXT PRIMARY KEY,
  platform TEXT NOT NULL,
  -- Platform account id, or the person id for messages written on this site.
  account_id TEXT NOT NULL,
  person_id TEXT,
  author_name TEXT NOT NULL,
  text TEXT NOT NULL,
  -- 'words' or 'language'.
  reason TEXT NOT NULL,
  -- Comma-separated rule ids.
  rules TEXT NOT NULL,
  -- What the filter did: delete, drop, timeout or ban.
  action TEXT NOT NULL,
  caught_at INTEGER NOT NULL,
  decided_at INTEGER,
  decided_by TEXT,
  decision TEXT
);
CREATE INDEX filter_catches_open ON filter_catches(decided_at, caught_at);
CREATE INDEX filter_catches_account ON filter_catches(platform, account_id);
-- Platform accounts the word filter leaves alone. People on this site use people.filter_exempt.
CREATE TABLE filter_immunity (
  platform TEXT NOT NULL,
  account_id TEXT NOT NULL,
  display_name TEXT NOT NULL,
  added_by TEXT NOT NULL,
  added_at INTEGER NOT NULL,
  PRIMARY KEY (platform, account_id)
);
