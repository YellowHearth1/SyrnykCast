-- A person may stay out of the public ratings (В-538).
ALTER TABLE people ADD COLUMN hide_from_ratings INTEGER NOT NULL DEFAULT 0;
