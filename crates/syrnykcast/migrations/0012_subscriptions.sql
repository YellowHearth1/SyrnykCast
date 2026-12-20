-- Wallets of the channel's currency and subscriptions bought from them.
-- A Donatello donation whose message carries the person's code tops their wallet up.
CREATE TABLE wallet_codes (
  person_id TEXT PRIMARY KEY REFERENCES people(id) ON DELETE CASCADE,
  code TEXT NOT NULL UNIQUE
);
CREATE TABLE wallets (
  person_id TEXT PRIMARY KEY REFERENCES people(id) ON DELETE CASCADE,
  balance INTEGER NOT NULL DEFAULT 0 CHECK (balance >= 0),
  updated_at INTEGER NOT NULL
);
-- Every change of a wallet, newest last.
CREATE TABLE wallet_entries (
  id INTEGER PRIMARY KEY,
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  -- Positive for a top-up, negative for a purchase.
  amount INTEGER NOT NULL,
  -- 'donation', 'subscription' or 'owner'.
  kind TEXT NOT NULL,
  -- The donation for a top-up, so no donation counts twice; empty otherwise.
  reference TEXT NOT NULL DEFAULT '',
  -- Hryvnias of the donation, the tier and months bought, or the streamer's note.
  detail TEXT NOT NULL DEFAULT '',
  at INTEGER NOT NULL
);
CREATE UNIQUE INDEX wallet_entries_reference ON wallet_entries(reference) WHERE reference <> '';
CREATE INDEX wallet_entries_person ON wallet_entries(person_id, id);
CREATE TABLE subscriptions (
  person_id TEXT PRIMARY KEY REFERENCES people(id) ON DELETE CASCADE,
  -- Tier number from 1.
  tier INTEGER NOT NULL,
  expires_at INTEGER NOT NULL,
  -- Months paid in all, for the badge.
  months INTEGER NOT NULL DEFAULT 0,
  -- Video and music requests left in this month, seconds.
  request_seconds INTEGER NOT NULL DEFAULT 0,
  -- Films the subscriber may still order in this month.
  films INTEGER NOT NULL DEFAULT 0,
  -- Start of the run of paid months; each month after it gets a fresh allowance (В-426).
  run_started_at INTEGER NOT NULL DEFAULT 0,
  -- Which month of the run the allowance above belongs to, from 0.
  quota_block INTEGER NOT NULL DEFAULT 0,
  updated_at INTEGER NOT NULL
);
CREATE INDEX subscriptions_expiry ON subscriptions(expires_at);
