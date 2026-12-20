CREATE TABLE people (
  id TEXT PRIMARY KEY,
  display_name TEXT NOT NULL,
  name_key TEXT NOT NULL UNIQUE,
  password_hash TEXT,
  filter_exempt INTEGER NOT NULL DEFAULT 0,
  points INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL
);
CREATE TABLE identities (
  provider TEXT NOT NULL,
  subject TEXT NOT NULL,
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  handle TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (provider, subject)
);
CREATE INDEX identities_person ON identities(person_id);
CREATE TABLE roles (
  id TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  color TEXT NOT NULL DEFAULT '',
  permissions TEXT NOT NULL,
  builtin INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE person_roles (
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  role_id TEXT NOT NULL REFERENCES roles(id) ON DELETE CASCADE,
  PRIMARY KEY (person_id, role_id)
);
CREATE TABLE sessions (
  token_hash TEXT PRIMARY KEY,
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  created_at INTEGER NOT NULL,
  expires_at INTEGER NOT NULL
);
CREATE TABLE login_flows (
  state_hash TEXT PRIMARY KEY,
  provider TEXT NOT NULL,
  verifier TEXT NOT NULL,
  browser_hash TEXT NOT NULL,
  purpose TEXT NOT NULL,
  person_id TEXT,
  created_at INTEGER NOT NULL
);
CREATE TABLE proofs (
  id_hash TEXT PRIMARY KEY,
  kind TEXT NOT NULL,
  subject TEXT NOT NULL,
  handle TEXT NOT NULL,
  code TEXT NOT NULL,
  fetch_url TEXT NOT NULL,
  person_id TEXT,
  created_at INTEGER NOT NULL
);
CREATE TABLE messages (
  id TEXT PRIMARY KEY,
  platform TEXT NOT NULL,
  platform_message_id TEXT,
  author_id TEXT NOT NULL,
  author_name TEXT NOT NULL,
  person_id TEXT,
  is_owner INTEGER NOT NULL DEFAULT 0,
  is_moderator INTEGER NOT NULL DEFAULT 0,
  text TEXT NOT NULL,
  reply_to TEXT,
  hidden INTEGER NOT NULL DEFAULT 0,
  deleted_at INTEGER,
  deleted_by TEXT,
  sent_at INTEGER NOT NULL
);
CREATE INDEX messages_time ON messages(sent_at);
CREATE INDEX messages_platform ON messages(platform, platform_message_id);
CREATE TABLE relay_copies (
  platform TEXT NOT NULL,
  platform_message_id TEXT NOT NULL,
  source_id TEXT NOT NULL,
  PRIMARY KEY (platform, platform_message_id)
);
CREATE TABLE platform_links (
  platform TEXT NOT NULL,
  platform_user_id TEXT NOT NULL,
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  PRIMARY KEY (platform, platform_user_id)
);
CREATE TABLE sanctions (
  id TEXT PRIMARY KEY,
  person_id TEXT,
  platform TEXT,
  platform_user_id TEXT,
  display_name TEXT NOT NULL,
  kind TEXT NOT NULL,
  reason TEXT NOT NULL,
  source TEXT NOT NULL,
  created_by TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  expires_at INTEGER,
  lifted_at INTEGER,
  lifted_by TEXT
);
CREATE INDEX sanctions_person ON sanctions(person_id);
CREATE INDEX sanctions_account ON sanctions(platform, platform_user_id);
CREATE TABLE sanction_results (
  sanction_id TEXT NOT NULL REFERENCES sanctions(id) ON DELETE CASCADE,
  platform TEXT NOT NULL,
  ok INTEGER NOT NULL,
  detail TEXT NOT NULL,
  external_id TEXT,
  PRIMARY KEY (sanction_id, platform)
);
CREATE TABLE audit (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  actor TEXT NOT NULL,
  action TEXT NOT NULL,
  target TEXT NOT NULL,
  detail TEXT NOT NULL,
  at INTEGER NOT NULL
);
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE secrets (key TEXT PRIMARY KEY, value BLOB NOT NULL);
CREATE TABLE webhooks (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  format TEXT NOT NULL,
  target BLOB NOT NULL,
  signing_secret BLOB NOT NULL,
  events TEXT NOT NULL,
  enabled INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL
);
CREATE TABLE webhook_deliveries (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  webhook_id TEXT NOT NULL REFERENCES webhooks(id) ON DELETE CASCADE,
  event TEXT NOT NULL,
  attempt INTEGER NOT NULL,
  ok INTEGER NOT NULL,
  status INTEGER,
  detail TEXT NOT NULL,
  at INTEGER NOT NULL
);
CREATE INDEX webhook_deliveries_hook ON webhook_deliveries(webhook_id, id);
CREATE TABLE streams (
  id TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  game TEXT NOT NULL,
  started_at INTEGER NOT NULL,
  ended_at INTEGER,
  peak_viewers INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX streams_time ON streams(started_at);
