-- Name colours people chose on their platform (Twitch), shown when they chose none on the site.
ALTER TABLE messages ADD COLUMN author_color TEXT NOT NULL DEFAULT '';
