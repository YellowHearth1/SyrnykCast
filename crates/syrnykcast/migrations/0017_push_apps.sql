-- Apps that get stream notices through UnifiedPush (requirement В-456). An app keeps its followed
-- channels on the device, so a subscription belongs to no person. A new address gets a code first
-- and counts only after the app sends the code back (`confirmed`), so nobody can make the site
-- post to addresses that are not theirs.
CREATE TABLE push_app_subscriptions (
  id TEXT PRIMARY KEY,
  sealed BLOB NOT NULL,
  lang TEXT NOT NULL,
  code_hash TEXT NOT NULL DEFAULT '',
  confirmed INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  failures INTEGER NOT NULL DEFAULT 0
);
