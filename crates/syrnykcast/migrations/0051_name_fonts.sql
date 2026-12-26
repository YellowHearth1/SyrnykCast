-- A paid subscriber's name font (В-587): one of `syrnyk_core::name_font::FONTS`, empty for none.
-- The chat shows it only while the subscription lasts, like the name style.
ALTER TABLE people ADD COLUMN name_font TEXT NOT NULL DEFAULT '';
