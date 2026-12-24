-- Lookups by person or by role that read whole tables: a person's linked chat accounts (bans,
-- moderation, the chat-link card), a person's sessions (sign out elsewhere) and whether an owner
-- exists (every page on this computer asks). With 100 000 to 200 000 rows each took 4-9 ms; with
-- these, less than 0.01 ms.
CREATE INDEX platform_links_person ON platform_links(person_id);
CREATE INDEX person_roles_role ON person_roles(role_id);
CREATE INDEX sessions_person ON sessions(person_id);
