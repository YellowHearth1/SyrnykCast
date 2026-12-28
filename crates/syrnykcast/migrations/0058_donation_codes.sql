-- Codes viewers write in the comment of a jar top-up to choose a GIF, a sound, an answer in the
-- running poll or a video (В-578, В-629). The site keeps the choice, the comment carries the code.
CREATE TABLE donation_codes (
  code TEXT PRIMARY KEY,
  -- 'gif', 'sound', 'vote' or 'video'.
  kind TEXT NOT NULL,
  -- The sticker's name, the sound as the alerts store it, the poll's id or the YouTube video's id.
  target TEXT NOT NULL,
  -- Name of the sound or the video.
  title TEXT NOT NULL DEFAULT '',
  -- The answer's number from 0, or the second the video starts from.
  start INTEGER NOT NULL DEFAULT 0,
  -- Length of the piece of the video.
  seconds INTEGER NOT NULL DEFAULT 0,
  -- Who chose the video; the other codes are the same for everybody.
  person_id TEXT REFERENCES people(id) ON DELETE CASCADE,
  created_at INTEGER NOT NULL,
  -- Unix milliseconds; no value for codes that stay.
  expires_at INTEGER,
  -- The donation that used up a video's code.
  used_by TEXT
);
CREATE UNIQUE INDEX donation_codes_gif ON donation_codes(target) WHERE kind = 'gif';
CREATE UNIQUE INDEX donation_codes_vote ON donation_codes(target, start) WHERE kind = 'vote';
CREATE INDEX donation_codes_person ON donation_codes(person_id) WHERE person_id IS NOT NULL;

-- Votes given with donations: one donation, one vote, counted beside the free and bought ones.
CREATE TABLE poll_donations (
  donation_id TEXT PRIMARY KEY,
  poll_id TEXT NOT NULL REFERENCES polls(id) ON DELETE CASCADE,
  option INTEGER NOT NULL,
  at INTEGER NOT NULL
);
CREATE INDEX poll_donations_poll ON poll_donations(poll_id);
