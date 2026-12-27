-- When the server last saw the broadcast on: after a power cut or a crash the record ends there and
-- not at the next start, which may be days later.
ALTER TABLE streams ADD COLUMN last_seen_at INTEGER;
