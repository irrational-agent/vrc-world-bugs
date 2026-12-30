// Runs the server on this PC with an empty database and storage of its own: npm test
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";

const PORT = 8791;
const WORLD = "wrld_7af96a75-3bf8-4a5a-b30b-e1440121cf1c";
const DATABASE = "af1f49de-f0e7-41db-89a1-6ce97815f829";
const state = mkdtempSync(join(tmpdir(), "world-bugs-server-"));
const env = { ...process.env, WORLD_BUGS_STATE: state };
const cf = (...args) => [process.execPath, ["node_modules/cf/bin/cf", ...args]];
const sha = (bytes) => createHash("sha256").update(bytes).digest("hex");
const key = (letter) => `wb_${letter.repeat(43)}`;
const picture = (letter) => Buffer.from(letter.repeat(5000));
let server;

function sql(text) {
	const [node, args] = cf("d1", "raw", DATABASE, "--local", "--persist-to", state, "--sql", text);
	const ran = spawnSync(node, args, { env, encoding: "utf8" });
	assert.equal(ran.status, 0, ran.stderr);
	return ran.stdout;
}

before(async () => {
	const [node, args] = cf("d1", "migrations", "apply", DATABASE, "--local", "--persist-to", state);
	const ran = spawnSync(node, args, { env, encoding: "utf8" });
	assert.equal(ran.status, 0, ran.stdout + ran.stderr);
	const row = (id, role, letter) => `('${id}', '${sha(key(letter))}', '${role}', '${role} ${letter}', 1)`;
	sql(`INSERT INTO keys (id, hash, role, name, created_at) VALUES ${row("a", "author", "a")}, ${row("f", "friend", "f")},
		${row("g", "friend", "g")}, ${row("v", "visitor", "v")}`);
	server = spawn(process.execPath, ["node_modules/vite/bin/vite.js", "--port", String(PORT), "--strictPort"], { env });
	let said = "";
	server.stdout.on("data", (d) => (said += d));
	server.stderr.on("data", (d) => (said += d));
	for (let i = 0; i < 100 && server.exitCode === null; i++) {
		const answer = await fetch(`http://localhost:${PORT}/api/me`).catch(() => null);
		if (answer?.status === 401) return;
		await new Promise((done) => setTimeout(done, 300));
	}
	throw new Error(`the server did not start: ${said}`);
});

after(async () => {
	server?.kill();
	await new Promise((done) => setTimeout(done, 1000));
	rmSync(state, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
});

async function ask(who, method, path, body) {
	const raw = body instanceof Uint8Array;
	const answer = await fetch(`http://localhost:${PORT}${path}`, {
		method,
		redirect: "manual",
		headers: who ? { Authorization: `Bearer ${key(who)}` } : {},
		body: raw || body === undefined ? body : JSON.stringify(body),
	});
	const text = answer.headers.get("Content-Type")?.includes("json") ? await answer.json() : await answer.bytes();
	return { status: answer.status, body: text, headers: answer.headers };
}

function report(id, pictures, more = {}) {
	const [shot, ...references] = Object.keys(pictures).map((file) => ({ file, width: 16, height: 9 }));
	const files = Object.fromEntries(Object.entries(pictures).map(([name, bytes]) => [name, sha(bytes)]));
	const world = { id: WORLD, name: "Kyiv", version: null };
	const rest = { number: 1, taken_at: "2026-12-30T15:42:10.123+02:00", source: "hotkey", status: "open" };
	return { report: { format: 1, id, ...rest, comment: "Стіна", world, shot, references, ...more }, files };
}

const id = (letter) => letter.repeat(32);

test("a report goes from the sender to the author and back", async () => {
	const pictures = { "shot.jpg": picture("s"), "ref-1.png": picture("r") };
	const path = `/api/reports/${id("1")}`;
	let answer = await ask("f", "PUT", path, report(id("1"), pictures));
	assert.deepEqual([answer.status, answer.body.missing.sort()], [200, ["ref-1.png", "shot.jpg"]]);
	assert.equal((await ask("f", "PUT", `${path}/shot.jpg`, pictures["shot.jpg"])).status, 200);
	assert.equal((await ask("f", "PUT", `${path}/ref-1.png`, picture("x"))).body.error, "broken_file");
	assert.deepEqual((await ask("f", "PUT", path, report(id("1"), pictures))).body.missing, ["ref-1.png"]);
	assert.equal((await ask("f", "PUT", `${path}/ref-1.png`, pictures["ref-1.png"])).status, 200);

	const list = (await ask("a", "GET", "/api/reports")).body;
	const got = list.reports.find((r) => r.report.id === id("1"));
	assert.equal(got.report.comment, "Стіна");
	assert.deepEqual(got.from, { key: "f", role: "friend", name: "friend f" });
	assert.deepEqual(got.files.sort(), ["ref-1.png", "shot.jpg"]);
	const file = await ask("a", "GET", `${path}/shot.jpg`);
	assert.deepEqual(Buffer.from(file.body), pictures["shot.jpg"]);
	assert.equal(file.headers.get("X-Content-Type-Options"), "nosniff");

	// The author marks it, and a later text of the sender does not undo that.
	assert.equal((await ask("a", "PATCH", path, { status: "fixed" })).status, 200);
	assert.equal((await ask("f", "PUT", path, report(id("1"), pictures, { comment: "Інше" }))).status, 200);
	const news = (await ask("f", "GET", `/api/reports?after=${list.revision}`)).body;
	assert.deepEqual(news.reports.map((r) => [r.report.status, r.report.comment]), [["fixed", "Інше"]]);
	assert.deepEqual((await ask("f", "GET", `/api/reports?after=${news.revision}`)).body.reports, []);
});

test("the author answers, and the sender sees it", async () => {
	const path = `/api/reports/${id("b")}`;
	await ask("f", "PUT", path, report(id("b"), {}, { source: "text", shot: null }));
	const { revision } = (await ask("f", "GET", "/api/reports")).body;
	const news = async () => {
		const { reports } = (await ask("f", "GET", `/api/reports?after=${revision}`)).body;
		return reports.map(({ report, status, answer }) => [report.status, status, answer?.text ?? null]);
	};
	assert.equal((await ask("f", "PATCH", path, { answer: "Сам собі" })).body.error, "only_author");
	assert.equal((await ask("f", "PATCH", path, { status: "declined" })).body.error, "only_author");
	assert.equal((await ask("g", "PATCH", path, { status: "open" })).body.error, "unknown_report");
	assert.equal((await ask("a", "PATCH", path, { answer: "x".repeat(4001) })).body.error, "bad_answer");
	assert.equal((await ask("a", "PATCH", path, { status: "gone" })).body.error, "bad_status");
	assert.equal((await ask("a", "PATCH", path, { status: null, answer: "" })).status, 200);
	assert.deepEqual(await news(), [], "nothing has changed yet");

	assert.equal((await ask("a", "PATCH", path, { answer: " Дивлюся \n" })).status, 200);
	assert.deepEqual(await news(), [["open", "open", "Дивлюся"]]);
	// Program 0.2.0 would stumble over an unknown status, so its field says "fixed".
	assert.equal((await ask("a", "PATCH", path, { status: "declined", answer: "Так і було" })).status, 200);
	assert.deepEqual(await news(), [["fixed", "declined", "Так і було"]]);

	// A later text of the sender changes neither, and an answer cannot be smuggled in with it.
	await ask("f", "PUT", path, report(id("b"), {}, { source: "text", shot: null, comment: "Інше", answer: "Моя" }));
	assert.deepEqual(await news(), [["fixed", "declined", "Так і було"]]);
	assert.equal((await ask("f", "PATCH", path, { status: "open" })).status, 200);
	assert.deepEqual(await news(), [["open", "open", "Так і було"]]);
	const [{ answer }] = (await ask("f", "GET", `/api/reports?after=${revision}`)).body.reports;
	assert.ok(Math.abs(Date.now() - answer.at) < 60_000);
	assert.equal((await ask("a", "PATCH", path, { answer: "" })).status, 200);
	assert.deepEqual(await news(), [["open", "open", null]]);
});

test("the author links an issue, and it stays when the answer changes", async () => {
	const path = `/api/reports/${id("d")}`;
	const issue = "https://github.com/somebody/some-world/issues/12";
	await ask("f", "PUT", path, report(id("d"), {}, { source: "text", shot: null, issue }));
	const now = async () => {
		const { reports } = (await ask("f", "GET", "/api/reports")).body;
		return reports.filter((r) => r.report.id === id("d")).map((r) => [r.status, r.answer?.text ?? null, r.issue, "issue" in r.report]);
	};
	assert.deepEqual(await now(), [["open", null, null, false]]);
	assert.equal((await ask("f", "PATCH", path, { issue })).body.error, "only_author");
	for (const odd of ["javascript:alert(1)", "https://example.com/a/b/issues/1", `${issue}?x`, `${issue}\n`, 12]) {
		assert.equal((await ask("a", "PATCH", path, { issue: odd })).body.error, "bad_issue");
	}
	assert.equal((await ask("a", "PATCH", path, { issue })).status, 200);
	assert.equal((await ask("a", "PATCH", path, { status: "fixed", answer: "Готово" })).status, 200);
	assert.deepEqual(await now(), [["fixed", "Готово", issue, false]]);
	assert.equal((await ask("a", "PATCH", path, { issue: "" })).status, 200);
	assert.deepEqual(await now(), [["fixed", "Готово", null, false]]);
});

test("a picture that was replaced or removed does not stay", async () => {
	const path = `/api/reports/${id("2")}`;
	const first = { "shot.jpg": picture("s"), "ref-1.png": picture("r"), "ref-2.png": picture("q") };
	await ask("f", "PUT", path, report(id("2"), first));
	for (const [name, bytes] of Object.entries(first)) await ask("f", "PUT", `${path}/${name}`, bytes);
	const second = { "shot.jpg": picture("s"), "ref-1.png": picture("n") };
	assert.deepEqual((await ask("f", "PUT", path, report(id("2"), second))).body.missing, ["ref-1.png"]);
	assert.equal((await ask("f", "PUT", `${path}/ref-1.png`, second["ref-1.png"])).status, 200);
	assert.deepEqual(Buffer.from((await ask("f", "GET", `${path}/ref-1.png`)).body), second["ref-1.png"]);
	assert.equal((await ask("f", "GET", `${path}/ref-2.png`)).status, 404);
});

test("a suggestion needs no picture", async () => {
	const path = `/api/reports/${id("a")}`;
	const bare = report(id("a"), {}, { source: "text", shot: null });
	assert.deepEqual((await ask("f", "PUT", path, bare)).body, { missing: [] });
	const rich = report(id("a"), { "ref-1.png": picture("r") }, { source: "text", shot: null });
	[rich.report.references] = [[{ file: "ref-1.png", width: 16, height: 9 }]];
	assert.deepEqual((await ask("f", "PUT", path, rich)).body.missing, ["ref-1.png"]);
	assert.equal((await ask("f", "PUT", `${path}/ref-1.png`, picture("r"))).status, 200);
	assert.deepEqual((await ask("f", "PUT", path, bare)).body, { missing: [] });
	assert.equal((await ask("f", "GET", `${path}/ref-1.png`)).status, 404);
	delete bare.report.shot;
	assert.equal((await ask("f", "PUT", path, bare)).body.error, "bad_report");
});

test("nobody reaches the reports of others", async () => {
	const path = `/api/reports/${id("3")}`;
	const pictures = { "shot.jpg": picture("s") };
	await ask("f", "PUT", path, report(id("3"), pictures));
	await ask("f", "PUT", `${path}/shot.jpg`, pictures["shot.jpg"]);
	assert.deepEqual((await ask("g", "GET", "/api/reports")).body.reports, []);
	assert.equal((await ask("g", "GET", `${path}/shot.jpg`)).status, 404);
	assert.equal((await ask("g", "PUT", path, report(id("3"), pictures))).status, 403);
	assert.equal((await ask("g", "PUT", `${path}/shot.jpg`, pictures["shot.jpg"])).status, 404);
	assert.equal((await ask("g", "PATCH", path, { status: "fixed" })).status, 404);
	assert.equal((await ask("g", "DELETE", path)).status, 404);
	assert.equal((await ask(null, "GET", "/api/reports")).status, 401);
	assert.equal((await ask("z", "GET", "/api/reports")).status, 401);
	assert.equal((await ask("f", "GET", `${path}/shot.jpg`)).status, 200);
});

test("the number of the last change does not come back after a deletion", async () => {
	const path = `/api/reports/${id("4")}`;
	await ask("f", "PUT", path, report(id("4"), { "shot.jpg": picture("s") }));
	const { revision } = (await ask("a", "GET", "/api/reports")).body;
	assert.equal((await ask("f", "DELETE", path)).status, 200);
	assert.equal((await ask("f", "DELETE", path)).status, 200);
	await ask("f", "PUT", `/api/reports/${id("5")}`, report(id("5"), { "shot.jpg": picture("s") }));
	const news = (await ask("a", "GET", `/api/reports?after=${revision}`)).body.reports;
	assert.deepEqual(news.map((r) => r.report.id), [id("5")]);
});

test("odd reports are turned down", async () => {
	const good = () => report(id("6"), { "shot.jpg": picture("s") });
	const refuse = async (body, reason, path = `/api/reports/${id("6")}`) =>
		assert.equal((await ask("f", "PUT", path, body)).body.error, reason);
	await refuse({ ...good(), files: {} }, "bad_report");
	await refuse(report(id("6"), { "../a.jpg": picture("s") }), "bad_report");
	await refuse(report(id("6"), { "shot.exe": picture("s") }), "bad_report");
	await refuse(report(id("7"), { "shot.jpg": picture("s") }), "bad_report");
	await refuse(report(id("6"), { "shot.jpg": picture("s") }, { comment: "x".repeat(10_001) }), "bad_report");
	await refuse(report(id("6"), { "shot.jpg": picture("s") }, { comment: "x".repeat(70_000) }), "too_large");
	await refuse(report(id("6"), { "shot.jpg": picture("s") }, { world: { id: "wrld_1", name: "A" } }), "world_does_not_collect");
	await refuse([], "bad_json");
	assert.equal((await ask("f", "GET", "/api/reports?after=x")).status, 400);
	assert.equal((await ask("f", "PUT", `/api/reports/${id("6")}/shot.jpg`, picture("s"))).status, 404);
});

test("visitors can send only while the author has opened the server to everybody", async () => {
	const path = `/api/reports/${id("8")}`;
	const mine = report(id("8"), { "shot.jpg": picture("s") });
	assert.equal((await ask(null, "POST", "/api/keys", { agreed: 1 })).body.error, "closed");
	assert.equal((await ask("v", "PUT", path, mine)).body.error, "closed");
	assert.equal((await ask("v", "GET", "/api/me")).body.open, false);
	sql("UPDATE settings SET value = 1 WHERE name = 'open'");
	assert.equal((await ask(null, "POST", "/api/keys", {})).body.error, "not_agreed");
	const made = await ask(null, "POST", "/api/keys", { agreed: 2 });
	assert.match(made.body.key, /^wb_[\w-]{43}$/);
	const headers = { Authorization: `Bearer ${made.body.key}` };
	const me = await (await fetch(`http://localhost:${PORT}/api/me`, { headers })).json();
	const worlds = [{ id: WORLD, name: "Kyiv - Andriivskyi Descent" }];
	assert.deepEqual([me.role, me.worlds, me.open], ["visitor", worlds, true]);
	assert.equal((await ask("v", "PUT", path, mine)).status, 200);

	const statuses = [];
	for (let i = 0; i < 6; i++) statuses.push((await ask(null, "POST", "/api/keys", { agreed: 1 })).status);
	assert.ok(statuses.includes(429), `one address introduced too many programs: ${statuses}`);
	for (let i = 0; i < 19; i++) {
		const id = i.toString(16).padStart(32, "c");
		assert.equal((await ask("v", "PUT", `/api/reports/${id}`, report(id, { "shot.jpg": picture("s") }))).status, 200);
	}
	const over = id("9");
	assert.equal((await ask("v", "PUT", `/api/reports/${over}`, report(over, { "shot.jpg": picture("s") }))).status, 429);
	assert.equal((await ask("v", "PUT", path, mine)).status, 200, "an old report can still be changed");
});

test("nothing is taken in when the storage is nearly full", async () => {
	const path = `/api/reports/${id("e")}`;
	await ask("f", "PUT", path, report(id("e"), { "shot.jpg": picture("s") }));
	sql(`INSERT INTO files (report_id, name, sha256, size, arrived) VALUES ('${id("1")}', 'ref-9.png', '', 7999999000, 1)`);
	assert.equal((await ask("f", "PUT", `${path}/shot.jpg`, picture("s"))).body.error, "full");
	sql("DELETE FROM files WHERE name = 'ref-9.png'");
	assert.equal((await ask("f", "PUT", `${path}/shot.jpg`, picture("s"))).status, 200);
});

test("the start page comes whole in one answer, and only its own script may run", async () => {
	const open = async (language, method = "GET") => {
		const answer = await fetch(`http://localhost:${PORT}/`, { method, headers: { "Accept-Language": language } });
		return { status: answer.status, headers: answer.headers, html: await answer.text() };
	};
	const start = (html) => JSON.parse(/<script type="application\/json" id="start">(.*?)<\/script>/s.exec(html)[1]);
	const kyiv = { id: WORLD, name: "Kyiv - Andriivskyi Descent" };

	sql("UPDATE settings SET value = 0 WHERE name = 'open'");
	const { status, headers, html } = await open("uk-UA,uk;q=0.9,en;q=0.8");
	assert.equal(status, 200);
	assert.equal(headers.get("Content-Type"), "text/html; charset=utf-8");
	assert.equal(headers.get("X-Content-Type-Options"), "nosniff");
	assert.equal(headers.get("Referrer-Policy"), "no-referrer");
	assert.equal(headers.get("Set-Cookie"), null);
	const policy = headers.get("Content-Security-Policy");
	assert.match(policy, /default-src 'none'.*frame-ancestors 'none'/);
	assert.doesNotMatch(policy, /unsafe|\*|https?:/);
	const [, nonce] = /script-src 'nonce-([\w-]+)'/.exec(policy);
	assert.ok(html.includes(`<script type="module" nonce="${nonce}">`) && html.includes(`<style nonce="${nonce}">`));
	assert.ok(!(await open("uk")).html.includes(nonce), "every answer has a nonce of its own");
	assert.doesNotMatch(html, /\{\{/);
	const links = [...html.matchAll(/ (?:src|href)="([^"]*)"/g)].map(([, address]) => address).filter((a) => !a.startsWith("data:"));
	assert.deepEqual(links, ["#mine", "/download", "https://github.com/irrational-agent/vrc-world-bugs"]);
	assert.deepEqual(start(html), { worlds: [kyiv], open: false });

	const language = async (first) => /<html lang="(\w+)">/.exec((await open(first)).html)[1];
	assert.deepEqual([await language("uk"), await language("ru-RU,en;q=0.5")], ["uk", "uk"]);
	assert.deepEqual([await language("en-US,uk;q=0.9"), await language("pl"), await language("")], ["en", "en", "en"]);

	sql(`UPDATE settings SET value = 1 WHERE name = 'open'; INSERT INTO worlds VALUES ('wrld_2', '</script><b>$&')`);
	assert.deepEqual(start((await open("uk")).html), { worlds: [{ id: "wrld_2", name: "</script><b>$&" }, kyiv], open: true });
	sql("DELETE FROM worlds WHERE id = 'wrld_2'");

	const head = await open("uk", "HEAD");
	assert.deepEqual([head.status, head.html], [200, ""]);
	assert.match(head.headers.get("Content-Security-Policy"), /frame-ancestors 'none'/);
	assert.equal((await ask(null, "POST", "/")).status, 404);
});

test("a short address leads to the program", async () => {
	assert.equal((await ask(null, "HEAD", "/download")).status, 302);
	assert.match((await ask(null, "GET", "/download")).headers.get("Location"), /world-bugs\.exe$/);
});
