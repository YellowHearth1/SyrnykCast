-- Details that make replies and channel events look right in the shared chat.
ALTER TABLE messages ADD COLUMN author_handle TEXT NOT NULL DEFAULT '';
ALTER TABLE messages ADD COLUMN author_badges TEXT NOT NULL DEFAULT '[]';
ALTER TABLE messages ADD COLUMN notice TEXT;
ALTER TABLE messages ADD COLUMN reply_author TEXT;
ALTER TABLE messages ADD COLUMN reply_handle TEXT;
ALTER TABLE messages ADD COLUMN reply_excerpt TEXT;
CREATE INDEX messages_author ON messages(platform, author_id, sent_at);
