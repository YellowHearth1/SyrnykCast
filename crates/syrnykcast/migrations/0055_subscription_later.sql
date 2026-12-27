-- Paid time of a lower tier that waits until the higher one runs out: a month of another tier no
-- longer changes the tier of everything paid before (`subscriptions::give`).
CREATE TABLE subscription_later (
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  tier INTEGER NOT NULL,
  ms INTEGER NOT NULL,
  PRIMARY KEY (person_id, tier)
);
-- Who pays on Ko-fi or Buy Me a Coffee: the code stands only in the first payment of a membership,
-- so the next ones are recognised by a keyed hash of the payer's address (`foreign_support`).
CREATE TABLE foreign_payers (
  payer TEXT PRIMARY KEY,
  person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
  at INTEGER NOT NULL
);
-- A Patreon membership paid for a year at once.
ALTER TABLE patreon_waiting ADD COLUMN months INTEGER NOT NULL DEFAULT 1;
