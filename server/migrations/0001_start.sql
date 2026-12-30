-- Worlds whose authors collect reports.
CREATE TABLE worlds (id TEXT PRIMARY KEY, name TEXT NOT NULL);
INSERT INTO worlds VALUES ('wrld_7af96a75-3bf8-4a5a-b30b-e1440121cf1c', 'Kyiv - Andriivskyi Descent');

-- `open` is 1 while everybody may send reports. Otherwise only friends and authors may.
CREATE TABLE settings (name TEXT PRIMARY KEY, value INTEGER NOT NULL);
-- `revision` is the number of the last change. It never goes back, even when a report is deleted.
INSERT INTO settings VALUES ('open', 0), ('revision', 0);

-- One key for every installed program. The key itself is not kept, only its SHA-256.
-- role: visitor (came by itself, has tight limits), friend (let in by the author), author (sees all reports).
CREATE TABLE keys (
	id TEXT PRIMARY KEY,
	hash TEXT NOT NULL UNIQUE,
	role TEXT NOT NULL,
	name TEXT NOT NULL DEFAULT '',
	created_at INTEGER NOT NULL,
	revoked INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX keys_by_age ON keys (role, created_at);

-- `revision` is the number of the last change of this report, so a program can ask for what is new.
CREATE TABLE reports (
	id TEXT PRIMARY KEY,
	key_id TEXT NOT NULL REFERENCES keys (id),
	world_id TEXT NOT NULL REFERENCES worlds (id),
	status TEXT NOT NULL,
	body TEXT NOT NULL,
	created_at INTEGER NOT NULL,
	updated_at INTEGER NOT NULL,
	revision INTEGER NOT NULL
);
CREATE INDEX reports_by_revision ON reports (revision);
CREATE INDEX reports_by_key ON reports (key_id, created_at);

CREATE TABLE files (
	report_id TEXT NOT NULL REFERENCES reports (id),
	name TEXT NOT NULL,
	sha256 TEXT NOT NULL,
	-- 0 until the picture is being sent.
	size INTEGER NOT NULL DEFAULT 0,
	arrived INTEGER NOT NULL DEFAULT 0,
	PRIMARY KEY (report_id, name)
);
