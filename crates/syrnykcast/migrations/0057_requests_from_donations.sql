-- A video chosen with a donation joins the queue of requests (В-578). Most donors never sign in, so
-- such a request belongs to nobody on the site; SQLite needs a new table to allow that.
CREATE TABLE media_requests_new (
  id TEXT PRIMARY KEY,
  person_id TEXT REFERENCES people(id) ON DELETE CASCADE,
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
  finished_at INTEGER NOT NULL DEFAULT 0,
  instant INTEGER NOT NULL DEFAULT 0,
  points_paid INTEGER NOT NULL DEFAULT 0,
  resumed_s INTEGER NOT NULL DEFAULT 0
);
INSERT INTO media_requests_new (id, person_id, person_name, video_id, title, author, start_s, end_s,
    charged_subscription, charged_bought, state, played_s, created_at, started_at, finished_at,
    instant, points_paid, resumed_s)
  SELECT id, (SELECT people.id FROM people WHERE people.id = media_requests.person_id), person_name, video_id, title, author, start_s, end_s,
    charged_subscription, charged_bought, state, played_s, created_at, started_at, finished_at,
    instant, points_paid, resumed_s FROM media_requests;
DROP TABLE media_requests;
ALTER TABLE media_requests_new RENAME TO media_requests;
CREATE INDEX media_requests_state ON media_requests(state, created_at);
CREATE INDEX media_requests_person ON media_requests(person_id, state);
