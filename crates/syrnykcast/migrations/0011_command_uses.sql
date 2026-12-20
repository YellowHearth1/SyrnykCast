-- How many times each chat command was used, for the {count} variable of its answer.
CREATE TABLE command_uses (
  name TEXT PRIMARY KEY,
  uses INTEGER NOT NULL DEFAULT 0
);
