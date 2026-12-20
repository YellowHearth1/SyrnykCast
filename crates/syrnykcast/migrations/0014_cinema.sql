-- «Кінозал»: films and full-length anime viewers order from open databases.
-- Posters fetched once from Kitsu or Wikimedia Commons and kept in the picture store.
CREATE TABLE film_posters (
  source TEXT NOT NULL,
  source_id TEXT NOT NULL,
  -- Hash in the picture store, or empty when the database has no free poster.
  hash TEXT NOT NULL DEFAULT '',
  fetched_at INTEGER NOT NULL,
  PRIMARY KEY (source, source_id)
);
CREATE TABLE film_orders (
  id TEXT PRIMARY KEY,
  person_id TEXT REFERENCES people(id) ON DELETE SET NULL,
  person_name TEXT NOT NULL,
  -- 'wikidata' or 'kitsu'.
  source TEXT NOT NULL,
  source_id TEXT NOT NULL,
  title TEXT NOT NULL,
  year INTEGER NOT NULL DEFAULT 0,
  minutes INTEGER NOT NULL DEFAULT 0,
  kind TEXT NOT NULL DEFAULT 'film',
  -- How it was paid: 'subscription' (the month's film), 'wallet' (the price in `cost`) or 'streamer'.
  paid_with TEXT NOT NULL,
  cost INTEGER NOT NULL DEFAULT 0,
  -- 'wanted', 'watching', 'watched' or 'removed'.
  state TEXT NOT NULL DEFAULT 'wanted',
  -- When the streamer plans it, Unix milliseconds; 0 means «на наступному етері» or not planned yet.
  planned_for INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX film_orders_state ON film_orders(state, planned_for, created_at);
