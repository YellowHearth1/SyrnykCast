-- The author's marks on subscribers' own packs and on their pictures (requirements В-768, В-769):
-- «Вільне до завантаження» lets anybody download the files, «Зроблено за допомогою ШІ» tells viewers
-- the pictures were generated with artificial intelligence. Without the first mark the files are
-- protected from downloading (В-767).
ALTER TABLE packs ADD COLUMN free_download INTEGER NOT NULL DEFAULT 0;
ALTER TABLE packs ADD COLUMN ai_made INTEGER NOT NULL DEFAULT 0;
ALTER TABLE pack_items ADD COLUMN free_download INTEGER NOT NULL DEFAULT 0;
ALTER TABLE pack_items ADD COLUMN ai_made INTEGER NOT NULL DEFAULT 0;
