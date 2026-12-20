-- A viewer's own look, the same on every device and in the app (В-164). Empty means none kept.
ALTER TABLE people ADD COLUMN viewer_look TEXT NOT NULL DEFAULT '';
ALTER TABLE people ADD COLUMN viewer_look_at INTEGER NOT NULL DEFAULT 0;
