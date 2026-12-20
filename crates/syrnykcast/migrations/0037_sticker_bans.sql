-- Stickers and packs moderators banned (В-771). A ban keeps the files' hashes, so the same pictures
-- under another name or in another pack stay banned, and it outlives the pack it came from.
CREATE TABLE sticker_bans (
  id TEXT PRIMARY KEY,
  -- 'pack' bans a subscriber's pack and every picture it held; 'sticker' bans one picture.
  kind TEXT NOT NULL,
  -- The banned pack, when kind is 'pack'. Not a reference: the pack may be deleted later.
  pack_id TEXT,
  -- Name of the pack or the sticker when it was banned, for the list «Заборонені набори».
  name TEXT NOT NULL,
  reason TEXT NOT NULL DEFAULT '',
  -- Who banned it, as the moderation journal names people.
  actor TEXT NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE INDEX sticker_bans_pack ON sticker_bans(pack_id);
CREATE TABLE sticker_ban_files (
  ban_id TEXT NOT NULL REFERENCES sticker_bans(id) ON DELETE CASCADE,
  hash TEXT NOT NULL,
  PRIMARY KEY (ban_id, hash)
);
CREATE INDEX sticker_ban_files_hash ON sticker_ban_files(hash);
