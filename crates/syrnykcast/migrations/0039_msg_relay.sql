-- Lystuvalka relay, slice 3 (docs/MESSENGER-PROTOCOL.md, section 4.1). A mailbox belongs to one
-- device of one person; its id is 256 random bits, so nobody can guess it. Envelopes are sealed:
-- the site keeps only the bytes, their size and when they came. There is deliberately no sender
-- column, so the site holds no record of who wrote to whom.
CREATE TABLE msg_mailboxes (
  id TEXT PRIMARY KEY,
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  created_at INTEGER NOT NULL
);
CREATE INDEX msg_mailboxes_person ON msg_mailboxes(person_id);

CREATE TABLE msg_envelopes (
  id INTEGER PRIMARY KEY,
  mailbox_id TEXT NOT NULL REFERENCES msg_mailboxes(id) ON DELETE CASCADE,
  data BLOB NOT NULL,
  size INTEGER NOT NULL,
  received_at INTEGER NOT NULL
);
CREATE INDEX msg_envelopes_mailbox ON msg_envelopes(mailbox_id, id);
CREATE INDEX msg_envelopes_received ON msg_envelopes(received_at);
