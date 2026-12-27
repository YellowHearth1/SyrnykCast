-- Files of the picture store that nothing shows any more are removed (`avatars::forget_unused`):
-- before, a picture taken out of a pack stayed in the database for good.
CREATE INDEX avatars_age ON avatars(created_at, hash);
CREATE INDEX pack_items_hash ON pack_items(hash, state);
-- A picture that left a pack, also with its pack or its author, waits for the next clean-up and
-- not for the days a fresh upload gets. The clean-up keeps it when something still shows it.
CREATE TRIGGER pack_items_gone AFTER DELETE ON pack_items BEGIN
  UPDATE avatars SET created_at = 0 WHERE hash = OLD.hash;
END;
