-- The channel's stickers (requirement В-182): big pictures, still or animated, in the site's own
-- picture store. A sticker message keeps a copy of the sticker, so it still shows after the
-- sticker is removed from the set.
CREATE TABLE stickers (
  name TEXT PRIMARY KEY,
  hash TEXT NOT NULL,
  animated INTEGER NOT NULL,
  bytes INTEGER NOT NULL,
  created_by TEXT NOT NULL,
  created_at INTEGER NOT NULL
);
ALTER TABLE messages ADD COLUMN sticker TEXT;
