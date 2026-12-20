-- Watch streaks (В-501, В-502) and instant playback for points (В-503).
-- Broadcasts that follow each other within the streamer's break are one broadcast for streaks: the
-- group is the id of its first `streams` row. Older rows each stay their own broadcast.
ALTER TABLE streams ADD COLUMN streak_group TEXT;
UPDATE streams SET streak_group = id;
CREATE INDEX streams_streak_group ON streams(streak_group);
-- Minutes each signed-in viewer watched the broadcast on now; older broadcasts are cleared.
CREATE TABLE streak_watch (
  group_id TEXT NOT NULL,
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  minutes INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (group_id, person_id)
);
-- A person's streak: how many broadcasts in a row, their best, and the last broadcast counted.
CREATE TABLE watch_streaks (
  person_id TEXT PRIMARY KEY REFERENCES people(id) ON DELETE CASCADE,
  streak INTEGER NOT NULL,
  best INTEGER NOT NULL,
  last_group TEXT NOT NULL,
  points_total INTEGER NOT NULL DEFAULT 0,
  updated_at INTEGER NOT NULL
);
-- Instant playback paid with points: it plays before the queue and pauses a regular request, which
-- then goes on from where it stopped (`resumed_s` seconds were already played).
ALTER TABLE media_requests ADD COLUMN instant INTEGER NOT NULL DEFAULT 0;
ALTER TABLE media_requests ADD COLUMN points_paid INTEGER NOT NULL DEFAULT 0;
ALTER TABLE media_requests ADD COLUMN resumed_s INTEGER NOT NULL DEFAULT 0;
