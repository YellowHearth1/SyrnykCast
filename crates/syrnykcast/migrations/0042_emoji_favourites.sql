-- A viewer's favourite emoji, the same on every device (В-196). Empty means none kept yet.
ALTER TABLE people ADD COLUMN emoji_favourites TEXT NOT NULL DEFAULT '';
ALTER TABLE people ADD COLUMN emoji_favourites_at INTEGER NOT NULL DEFAULT 0;
