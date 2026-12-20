-- Досягнення. Built-in ones live in the code (achievements.rs); this table holds the streamer's own.
CREATE TABLE achievements (
  id TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  description TEXT NOT NULL,
  -- Icon name from web/assets/icons.svg, empty when a picture is used.
  icon TEXT NOT NULL,
  image_hash TEXT,
  created_by TEXT NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE TABLE person_achievements (
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  achievement_id TEXT NOT NULL,
  earned_at INTEGER NOT NULL,
  -- Who gave it by hand; NULL for achievements earned by activity.
  granted_by TEXT,
  -- Shown next to the person's name in chat.
  shown INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (person_id, achievement_id)
);
CREATE INDEX person_achievements_by_achievement ON person_achievements(achievement_id);
ALTER TABLE people ADD COLUMN name_color TEXT NOT NULL DEFAULT '';
ALTER TABLE people ADD COLUMN message_count INTEGER NOT NULL DEFAULT 0;
ALTER TABLE people ADD COLUMN watch_minutes INTEGER NOT NULL DEFAULT 0;
