-- How each person got into the chat, or why not yet (В-611…В-616).
-- One row per person; it changes when they pass again or a moderator decides.
CREATE TABLE chat_admission (
  person_id TEXT PRIMARY KEY REFERENCES people(id) ON DELETE CASCADE,
  -- The way they went through: rules, rule_points, form or quiz.
  mode TEXT NOT NULL,
  -- pending, admitted, rejected (may try again), failed (test, may try again later) or refused.
  status TEXT NOT NULL,
  -- ChatAdmission.epoch at the time; a newer epoch asks everyone to pass again.
  epoch INTEGER NOT NULL,
  -- Version of the rules text agreed to, for the rule points.
  rules_version TEXT NOT NULL DEFAULT '',
  -- JSON list of {question, answer} as asked, for the form.
  answers TEXT NOT NULL DEFAULT '[]',
  -- JSON list of the rule points not agreed to, as written then.
  declined TEXT NOT NULL DEFAULT '[]',
  -- Wrong answers in the last test.
  mistakes INTEGER NOT NULL DEFAULT 0,
  -- When it was sent; after a failed test the pause the streamer set now counts from here.
  submitted_at INTEGER NOT NULL,
  decided_at INTEGER,
  decided_by TEXT NOT NULL DEFAULT ''
);
CREATE INDEX chat_admission_status ON chat_admission(status, submitted_at);
-- Everyone who agreed to the rules before stays in the chat whichever way is chosen later.
INSERT INTO chat_admission (person_id, mode, status, epoch, rules_version, submitted_at)
  SELECT id, 'rules', 'admitted', 0, rules_version, 0 FROM people WHERE rules_version != '';
