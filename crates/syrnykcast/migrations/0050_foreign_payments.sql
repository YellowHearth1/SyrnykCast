-- Ko-fi and Buy Me a Coffee membership payments that already gave a month of a tier, so a payment
-- the service sends again gives nothing twice (`foreign_support`).
CREATE TABLE foreign_payments (
  id TEXT PRIMARY KEY,
  at INTEGER NOT NULL
);
