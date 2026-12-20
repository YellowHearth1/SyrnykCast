-- Video and music requests from YouTube.
-- Minutes bought with the channel's currency; they do not run out with the month.
CREATE TABLE request_time (
  person_id TEXT PRIMARY KEY REFERENCES people(id) ON DELETE CASCADE,
  seconds INTEGER NOT NULL DEFAULT 0 CHECK (seconds >= 0),
  updated_at INTEGER NOT NULL
);
CREATE TABLE media_requests (
  id TEXT PRIMARY KEY,
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  -- Name in chat when the request was made, for the queue and the player caption.
  person_name TEXT NOT NULL,
  video_id TEXT NOT NULL,
  title TEXT NOT NULL DEFAULT '',
  author TEXT NOT NULL DEFAULT '',
  start_s INTEGER NOT NULL,
  end_s INTEGER NOT NULL,
  -- Seconds taken from the subscription's month and from bought minutes.
  charged_subscription INTEGER NOT NULL DEFAULT 0,
  charged_bought INTEGER NOT NULL DEFAULT 0,
  -- 'queued', 'playing', 'done', 'skipped', 'removed' or 'failed'.
  state TEXT NOT NULL DEFAULT 'queued',
  played_s INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  started_at INTEGER NOT NULL DEFAULT 0,
  finished_at INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX media_requests_state ON media_requests(state, created_at);
CREATE INDEX media_requests_person ON media_requests(person_id, state);
