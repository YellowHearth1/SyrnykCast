-- Complaints of viewers about a message or a sticker (В-772). A complaint goes into the same queue
-- as the messages the filters removed, so moderators decide in one place; the message stays in
-- chat until they do. One row per message and reporter, so nobody complains twice.
ALTER TABLE filter_catches ADD COLUMN message_id TEXT;
CREATE INDEX filter_catches_message ON filter_catches(message_id) WHERE message_id IS NOT NULL;
CREATE TABLE complaints (
  message_id TEXT NOT NULL,
  reporter_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (message_id, reporter_id)
);
CREATE INDEX complaints_reporter ON complaints(reporter_id, created_at);
