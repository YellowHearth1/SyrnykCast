-- People who got the subscribers' role in the streamer's Fluxer community (requirement В-632),
-- so the role is taken back when the subscription ends, also after the site was off.
CREATE TABLE fluxer_roles (
  person_id TEXT PRIMARY KEY REFERENCES people(id) ON DELETE CASCADE,
  user_id TEXT NOT NULL,
  given_at INTEGER NOT NULL
);
