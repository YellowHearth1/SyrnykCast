-- The plate under a name in chat (В-531…В-534): shape and colours, as JSON.
ALTER TABLE people ADD COLUMN name_plate TEXT NOT NULL DEFAULT '';
