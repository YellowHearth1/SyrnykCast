-- Follows, subscriptions, gifts and raids are a small share of the chat, yet the panel's summary,
-- the gift ratings and the list of recent events looked for them by reading every message: on a
-- million messages about 0.25 s each. A partial index holds only those notices.
CREATE INDEX messages_notices ON messages(sent_at) WHERE notice IS NOT NULL;
