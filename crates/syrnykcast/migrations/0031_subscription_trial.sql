-- A trial the streamer gave until a chosen day (requirement В-585). Buying or being given months
-- turns it into an ordinary subscription.
ALTER TABLE subscriptions ADD COLUMN trial INTEGER NOT NULL DEFAULT 0;
