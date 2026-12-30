-- The address of the issue on GitHub that the author has made from the report. Empty while there is none.
ALTER TABLE reports ADD COLUMN issue TEXT NOT NULL DEFAULT '';
