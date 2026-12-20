-- Polls and predictions on the stream (В-473 and В-474).
CREATE TABLE polls (
  id TEXT PRIMARY KEY,
  question TEXT NOT NULL,
  -- JSON list of answers.
  options TEXT NOT NULL,
  -- Points one extra vote costs; 0 means only the free vote.
  extra_vote_cost INTEGER NOT NULL,
  started_at INTEGER NOT NULL,
  ends_at INTEGER NOT NULL,
  -- Set once the results are announced.
  ended_at INTEGER,
  created_by TEXT NOT NULL
);
CREATE TABLE poll_votes (
  poll_id TEXT NOT NULL REFERENCES polls(id) ON DELETE CASCADE,
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  option INTEGER NOT NULL,
  -- The one free vote of each person.
  free INTEGER NOT NULL,
  votes INTEGER NOT NULL,
  points_spent INTEGER NOT NULL,
  at INTEGER NOT NULL
);
CREATE UNIQUE INDEX poll_votes_free ON poll_votes(poll_id, person_id) WHERE free = 1;
CREATE INDEX poll_votes_poll ON poll_votes(poll_id);
CREATE TABLE predictions (
  id TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  -- JSON list of outcomes.
  outcomes TEXT NOT NULL,
  -- 'open', 'locked', 'resolved' or 'canceled'.
  state TEXT NOT NULL,
  opened_at INTEGER NOT NULL,
  locks_at INTEGER NOT NULL,
  -- Winning outcome from 0, once resolved.
  winner INTEGER,
  finished_at INTEGER,
  created_by TEXT NOT NULL
);
CREATE TABLE prediction_bets (
  prediction_id TEXT NOT NULL REFERENCES predictions(id) ON DELETE CASCADE,
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  outcome INTEGER NOT NULL,
  amount INTEGER NOT NULL,
  PRIMARY KEY (prediction_id, person_id)
);
