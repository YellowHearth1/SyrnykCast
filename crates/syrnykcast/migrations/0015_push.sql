-- Browsers of followers that asked to be told when a stream starts (Web Push). The push service
-- address and keys are encrypted like other secrets; `id` is the SHA-256 of the address, so the
-- same browser is stored once.
CREATE TABLE push_subscriptions (
  id TEXT PRIMARY KEY,
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  sealed BLOB NOT NULL,
  lang TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  failures INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX push_subscriptions_person ON push_subscriptions(person_id);
