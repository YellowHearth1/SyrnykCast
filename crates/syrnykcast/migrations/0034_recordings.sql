-- Recordings of broadcasts (requirement В-708). The file lives in <data>/recordings.
CREATE TABLE recordings (
  id INTEGER PRIMARY KEY,
  file TEXT NOT NULL UNIQUE,
  title TEXT NOT NULL DEFAULT '',
  started_at INTEGER NOT NULL,
  duration_ms INTEGER NOT NULL DEFAULT 0,
  bytes INTEGER NOT NULL DEFAULT 0,
  -- Marked «Keep»: never removed automatically.
  keep INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX recordings_time ON recordings(started_at);
