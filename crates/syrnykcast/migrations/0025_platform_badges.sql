-- Subscriber badge versions of Twitch chatters, and the badge pictures the server keeps, so that
-- viewers' browsers never load anything from Twitch.
ALTER TABLE messages ADD COLUMN author_sub_badge TEXT NOT NULL DEFAULT '';
CREATE TABLE platform_badges (
  platform TEXT NOT NULL,
  set_id TEXT NOT NULL,
  version TEXT NOT NULL,
  title TEXT NOT NULL,
  content_type TEXT NOT NULL,
  image BLOB NOT NULL,
  fetched_at INTEGER NOT NULL,
  PRIMARY KEY (platform, set_id, version)
);
