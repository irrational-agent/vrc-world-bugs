import { type Env, type Key, Refusal, isOpen, json, smallJson } from "./common.ts";

const DAY = 86_400_000;
const MEGABYTE = 1_000_000;
/** The account has 10 GB for free, and other projects use them too. */
const STORAGE = 8_000 * MEGABYTE;
const STORAGE_FOR_VISITORS = 4_000 * MEGABYTE;
const LARGEST_FILE = 30 * MEGABYTE;
const LARGEST_REPORT = 60_000;
const REFERENCES = 12;
const LONGEST_ANSWER = 4_000;
const KEEP_CLOSED = 180 * DAY;
const PAGE = 200;
const LIMITS = {
	visitor: { reports: 20, bytes: 200 * MEGABYTE },
	friend: { reports: 300, bytes: 3_000 * MEGABYTE },
	author: { reports: 300, bytes: 3_000 * MEGABYTE },
};
const STATUSES = ["open", "fixed", "declined"];
const FILE = /^(shot|ref-\d{1,3})\.(png|jpg)$/;
const ISSUE = /^https:\/\/github\.com\/[\w.-]{1,100}\/[\w.-]{1,100}\/issues\/\d{1,9}$/;
const SHA256 = /^[0-9a-f]{64}$/;
/** Goes before a change in the same batch, which is one transaction. */
const COUNT = "UPDATE settings SET value = value + 1 WHERE name = 'revision'";
const REVISION = "(SELECT value FROM settings WHERE name = 'revision')";

interface Row {
	id: string;
	key_id: string;
	status: string;
	body: string;
	answer: string;
	answered_at: number | null;
	issue: string;
	updated_at: number;
	revision: number;
	role: string;
	name: string;
	files: string | null;
}

export async function me(env: Env, key: Key): Promise<Response> {
	const worlds = await env.DB.prepare("SELECT id, name FROM worlds").all<{ id: string; name: string }>();
	return json({ id: key.id, role: key.role, worlds: worlds.results, open: await isOpen(env) });
}

/** Reports that have changed after a revision. An author sees all of them, or only own ones with `mine`. */
export async function list(env: Env, key: Key, query: URLSearchParams): Promise<Response> {
	const after = Number(query.get("after") ?? 0);
	if (!Number.isSafeInteger(after)) throw new Refusal(400, "bad_query");
	const all = key.role === "author" && !query.has("mine");
	const rows = await env.DB.prepare(
		`SELECT r.id, r.key_id, r.status, r.body, r.answer, r.answered_at, r.issue, r.updated_at, r.revision, k.role, k.name,
			(SELECT GROUP_CONCAT(name) FROM files WHERE report_id = r.id AND arrived = 1) AS files
		FROM reports r JOIN keys k ON k.id = r.key_id
		WHERE r.revision > ?1 AND (?2 OR r.key_id = ?3) ORDER BY r.revision LIMIT ${PAGE}`,
	)
		.bind(after, all ? 1 : 0, key.id)
		.all<Row>();
	const reports = rows.results.map((row) => ({
		// Program 0.2.0 knows only "open" and "fixed" and takes the status from here.
		report: { ...JSON.parse(row.body), status: row.status === "open" ? "open" : "fixed" },
		status: row.status,
		answer: row.answer === "" ? null : { text: row.answer, at: row.answered_at },
		issue: row.issue === "" ? null : row.issue,
		from: { key: row.key_id, role: row.role, name: row.name },
		files: row.files?.split(",") ?? [],
		updated_at: row.updated_at,
	}));
	return json({ reports, revision: rows.results.at(-1)?.revision ?? after, more: rows.results.length === PAGE });
}

/**
 * Takes in a new report or a new text of an old one, together with the SHA-256 of its pictures, and answers which of them
 * have to be sent. The status of an old report is changed only by PATCH.
 */
export async function put(request: Request, env: Env, key: Key, id: string): Promise<Response> {
	await mayWrite(env, key);
	const { report, files } = check(await smallJson(request, LARGEST_REPORT), id);
	const { status, answer, issue, ...body } = report;
	const world = (report.world as { id: string }).id;
	const known = await env.DB.prepare("SELECT key_id FROM reports WHERE id = ?").bind(id).first<string>("key_id");
	if (known !== null && known !== key.id) throw new Refusal(403, "not_yours");
	const now = Date.now();
	if (known === null) {
		if ((await env.DB.prepare("SELECT 1 FROM worlds WHERE id = ?").bind(world).first()) === null) {
			throw new Refusal(403, "world_does_not_collect");
		}
		const today = await env.DB.prepare("SELECT COUNT(*) AS n FROM reports WHERE key_id = ? AND created_at > ?")
			.bind(key.id, now - DAY)
			.first<number>("n");
		if ((today ?? 0) >= LIMITS[key.role].reports) throw new Refusal(429, "too_many");
	}
	const names = Object.keys(files);
	const holes = names.map(() => "?").join(", ");
	const gone = await env.DB.prepare(`SELECT name FROM files WHERE report_id = ? AND name NOT IN (${holes})`)
		.bind(id, ...names)
		.all<{ name: string }>();
	await env.DB.batch([
		env.DB.prepare(COUNT),
		env.DB.prepare(
			`INSERT INTO reports (id, key_id, world_id, status, body, created_at, updated_at, revision)
			VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, ${REVISION})
			ON CONFLICT (id) DO UPDATE SET body = excluded.body, updated_at = excluded.updated_at, revision = excluded.revision`,
		).bind(id, key.id, world, status, JSON.stringify(body), now),
		env.DB.prepare(`DELETE FROM files WHERE report_id = ? AND name NOT IN (${holes})`).bind(id, ...names),
		...names.map((name) =>
			env.DB.prepare(
				`INSERT INTO files (report_id, name, sha256) VALUES (?, ?, ?)
				ON CONFLICT DO UPDATE SET sha256 = excluded.sha256, arrived = 0 WHERE sha256 <> excluded.sha256`,
			).bind(id, name, files[name]),
		),
	]);
	if (gone.results.length > 0) await env.FILES.delete(gone.results.map((f) => `${id}/${f.name}`));
	const missing = await env.DB.prepare("SELECT name FROM files WHERE report_id = ? AND arrived = 0")
		.bind(id)
		.all<{ name: string }>();
	return json({ missing: missing.results.map((f) => f.name) });
}

type Json = Record<string, unknown>;

function check(sent: Json, id: string): { report: Json; files: Record<string, string> } {
	const text = (value: unknown, most: number) => typeof value === "string" && value.length <= most;
	const report = (sent.report ?? {}) as Json;
	const files = (sent.files ?? {}) as Json;
	const world = report.world as Json | null | undefined;
	const references = report.references ?? [];
	if (!Array.isArray(references) || references.length > REFERENCES) throw new Refusal(400, "bad_report");
	// A suggestion is only text, with pictures if the person wants.
	const shot = report.shot === null ? [] : [report.shot];
	const names = [...shot, ...references].map((image: Json | null | undefined) => image?.file);
	const fine =
		report.format === 1 &&
		report.id === id &&
		Number.isSafeInteger(report.number) &&
		text(report.taken_at, 40) &&
		text(report.comment, 10_000) &&
		STATUSES.includes(report.status as string) &&
		text(world?.id, 60) &&
		text(world?.name, 200) &&
		names.every((name) => typeof name === "string" && FILE.test(name)) &&
		new Set(names).size === names.length &&
		names.length === Object.keys(files).length &&
		names.every((name) => SHA256.test(String(files[name as string])));
	if (!fine) throw new Refusal(400, "bad_report");
	return { report, files: files as Record<string, string> };
}

export async function putFile(request: Request, env: Env, key: Key, id: string, name: string): Promise<Response> {
	await mayWrite(env, key);
	await own(env, key, id);
	const sha256 = await env.DB.prepare("SELECT sha256 FROM files WHERE report_id = ? AND name = ?")
		.bind(id, name)
		.first<string>("sha256");
	if (sha256 === null) throw new Refusal(404, "unknown_file");
	const size = Number(request.headers.get("Content-Length"));
	if (!Number.isSafeInteger(size) || size <= 0) throw new Refusal(411, "no_length");
	if (size > LARGEST_FILE) throw new Refusal(413, "too_large");

	const [everything, visitors, today] = await env.DB.batch<{ n: number | null }>([
		env.DB.prepare("SELECT SUM(size) AS n FROM files"),
		env.DB.prepare(
			`SELECT SUM(f.size) AS n FROM files f JOIN reports r ON r.id = f.report_id
			JOIN keys k ON k.id = r.key_id WHERE k.role = 'visitor'`,
		),
		env.DB.prepare(
			"SELECT SUM(f.size) AS n FROM files f JOIN reports r ON r.id = f.report_id WHERE r.key_id = ? AND r.created_at > ?",
		).bind(key.id, Date.now() - DAY),
	]);
	const used = (rows: D1Result<{ n: number | null }>) => (rows.results[0]?.n ?? 0) + size;
	if (used(everything) > STORAGE) throw new Refusal(507, "full");
	if (key.role === "visitor" && used(visitors) > STORAGE_FOR_VISITORS) throw new Refusal(507, "full");
	if (used(today) > LIMITS[key.role].bytes) throw new Refusal(429, "too_many");

	// The size is noted first: a picture that breaks off then counts for too much, never for nothing.
	const note = env.DB.prepare("UPDATE files SET size = MAX(size, ?) WHERE report_id = ? AND name = ?");
	await note.bind(size, id, name).run();
	try {
		// R2 itself refuses a picture whose SHA-256 differs.
		await env.FILES.put(`${id}/${name}`, request.body, { sha256, httpMetadata: { contentType: type(name) } });
	} catch (error) {
		console.warn(error);
		throw new Refusal(400, "broken_file");
	}
	await env.DB.batch([
		env.DB.prepare(COUNT),
		env.DB.prepare("UPDATE files SET size = ?, arrived = 1 WHERE report_id = ? AND name = ? AND sha256 = ?").bind(
			size,
			id,
			name,
			sha256,
		),
		env.DB.prepare(`UPDATE reports SET updated_at = ?, revision = ${REVISION} WHERE id = ?`).bind(Date.now(), id),
	]);
	return json({});
}

export async function getFile(env: Env, key: Key, id: string, name: string): Promise<Response> {
	await own(env, key, id, true);
	const file = FILE.test(name) ? await env.FILES.get(`${id}/${name}`) : null;
	if (file === null) throw new Refusal(404, "unknown_file");
	return new Response(file.body, {
		headers: {
			"Content-Type": type(name),
			"Content-Length": String(file.size),
			"Content-Disposition": "attachment",
			"Cache-Control": "private, no-store",
			"X-Content-Type-Options": "nosniff",
		},
	});
}

function type(name: string): string {
	return name.endsWith(".png") ? "image/png" : "image/jpeg";
}

/** Changes the status, the answer and the issue, or some of them. A sender may only open a report again or close it. */
export async function change(request: Request, env: Env, key: Key, id: string): Promise<Response> {
	await own(env, key, id, true);
	const { status = null, answer = null, issue = null } = await smallJson(request, 20_000);
	if (status !== null && !STATUSES.includes(status as string)) throw new Refusal(400, "bad_status");
	if (answer !== null && (typeof answer !== "string" || answer.length > LONGEST_ANSWER)) {
		throw new Refusal(400, "bad_answer");
	}
	if (issue !== null && issue !== "" && !(typeof issue === "string" && ISSUE.test(issue))) {
		throw new Refusal(400, "bad_issue");
	}
	if (key.role !== "author" && (status === "declined" || answer !== null || issue !== null)) throw new Refusal(403, "only_author");
	const words = typeof answer === "string" ? answer.trim() : null;
	await env.DB.batch([
		env.DB.prepare(COUNT),
		// Every expression sees the old values, so the time changes only together with the answer.
		env.DB.prepare(
			`UPDATE reports SET status = COALESCE(?1, status), answer = COALESCE(?2, answer), issue = COALESCE(?5, issue),
				answered_at = CASE WHEN ?2 IS NULL OR ?2 = answer THEN answered_at ELSE ?3 END,
				updated_at = ?3, revision = ${REVISION}
			WHERE id = ?4 AND (status <> COALESCE(?1, status) OR answer <> COALESCE(?2, answer) OR issue <> COALESCE(?5, issue))`,
		).bind(status, words, Date.now(), id, issue),
	]);
	return json({});
}

export async function remove(env: Env, key: Key, id: string): Promise<Response> {
	const owner = await env.DB.prepare("SELECT key_id FROM reports WHERE id = ?").bind(id).first<string>("key_id");
	// The program may repeat a request whose answer got lost.
	if (owner === null) return json({});
	await own(env, key, id, true);
	await erase(env, id);
	return json({});
}

async function erase(env: Env, id: string): Promise<void> {
	const files = await env.DB.prepare("SELECT name FROM files WHERE report_id = ?").bind(id).all<{ name: string }>();
	if (files.results.length > 0) await env.FILES.delete(files.results.map((f) => `${id}/${f.name}`));
	await env.DB.batch([
		env.DB.prepare("DELETE FROM files WHERE report_id = ?").bind(id),
		env.DB.prepare("DELETE FROM reports WHERE id = ?").bind(id),
	]);
}

/** Half a year after a report was fixed or declined it is no longer needed. The README promises this. */
export async function forgetOld(env: Env): Promise<void> {
	const old = await env.DB.prepare("SELECT id FROM reports WHERE status <> 'open' AND updated_at < ? LIMIT 20")
		.bind(Date.now() - KEEP_CLOSED)
		.all<{ id: string }>();
	for (const { id } of old.results) await erase(env, id);
}

async function mayWrite(env: Env, key: Key): Promise<void> {
	if (key.role === "visitor" && !(await isOpen(env))) throw new Refusal(403, "closed");
}

async function own(env: Env, key: Key, id: string, orAuthor = false): Promise<void> {
	const owner = await env.DB.prepare("SELECT key_id FROM reports WHERE id = ?").bind(id).first<string>("key_id");
	if (owner === null || (owner !== key.id && !(orAuthor && key.role === "author"))) {
		throw new Refusal(404, "unknown_report");
	}
}
