-- Who changed a person's subscription (the person's page) and when the owner's keys changed (the
-- security page) are found by target and by action; without these the server read the whole
-- audit log, which only grows: about 0.1 s for each look at a million rows.
CREATE INDEX audit_target ON audit(target, at);
CREATE INDEX audit_action ON audit(action);
