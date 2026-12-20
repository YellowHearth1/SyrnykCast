-- Which version of the chat rules a person agreed to; empty until they do.
ALTER TABLE people ADD COLUMN rules_version TEXT NOT NULL DEFAULT '';
