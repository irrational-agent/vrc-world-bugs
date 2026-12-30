-- What the author has answered to the one who sent the report. Empty while there is no answer.
-- From now on `status` may also be 'declined': the author has decided not to change anything.
ALTER TABLE reports ADD COLUMN answer TEXT NOT NULL DEFAULT '';
ALTER TABLE reports ADD COLUMN answered_at INTEGER;
