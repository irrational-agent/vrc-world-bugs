// Reports from the server for the one who fixes the world. Needs nothing but Node.js and the author's key.
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join, resolve } from "node:path";
import { parseArgs } from "node:util";

const HELP = `node inbox.mjs <command>

  list [--all]              show the open reports, or the closed ones too
  pull <folder> [--all]     download them: reports.md for reading, reports.json for programs, a folder for every report
  fixed <report>...         mark bugs as fixed
  declined <report>...      close reports without a change. Say why with --answer
  open <report>...          open them again
  answer <report>...        only answer

  issue <report>...         make an issue from the reports with gh, or link an issue that is already there:
      --repo <owner/name> --title <text> --body-file <file>
      --url <address>

  --answer <text>           with the four commands above: write this to the one who sent the report
  --answer-file <file>      the same, but the text comes from a file in UTF-8

A report is named by the beginning of its id, as "list" shows it. The one who sent it sees the status and the answer in the
program or on the page, wherever it was sent from. Answer in the language of the report. A new answer replaces the old one,
and an empty one removes it.

An issue is public. Describe the bug in your own words, and leave out the text, the pictures and the names that came with the
report. Several reports about one bug may lead to one issue. Close the issue itself on GitHub.`;

const SERVER = process.env.WORLD_BUGS_SERVER ?? "https://bugs.irrational-agent.dev";
const home = process.env.WORLD_BUGS_HOME ?? join(homedir(), ".world-bugs");

class Stop extends Error {}

function stop(text) {
	throw new Stop(text);
}

// Node.js for Windows crashes when process.exit() comes right after a request.
process.on("uncaughtException", (error) => {
	console.error(error instanceof Stop ? error.message : error);
	process.exitCode = 1;
});

function key() {
	try {
		return JSON.parse(readFileSync(join(home, "server.json"), "utf8")).key;
	} catch {
		return stop(`There is no key in ${join(home, "server.json")}`);
	}
}

async function ask(method, path, body) {
	const headers = { Authorization: `Bearer ${key()}` };
	const answer = await fetch(SERVER + path, { method, headers, body: body && JSON.stringify(body) });
	if (!answer.ok) stop(`${method} ${path}: ${answer.status} ${await answer.text()}`);
	return answer;
}

async function all() {
	const found = new Map();
	for (let after = 0, more = true; more; ) {
		const page = await (await ask("GET", `/api/reports?after=${after}`)).json();
		for (const item of page.reports) found.set(item.report.id, item);
		({ revision: after, more } = page);
	}
	return [...found.values()].sort((a, b) => Date.parse(a.report.taken_at) - Date.parse(b.report.taken_at));
}

const short = (item) => item.report.id.slice(0, 8);
const sender = ({ from }) => from.name || `${from.role} ${from.key}`;
const round = (n) => Math.round(n * 1000) / 1000;

/** The same six numbers as in the exported ZIP: x y z yaw pitch fov. */
function camera(item) {
	const { pose } = item.report;
	if (!pose) return item.report.shot ? "unknown" : "none, it is a suggestion";
	const c = pose.camera;
	return [c.x, c.y, c.z, c.yaw, c.pitch, c.fov].map(round).join(" ");
}

function print(items) {
	if (items.length === 0) console.log("No reports");
	for (const item of items) {
		const { report } = item;
		console.log(`${short(item)}  ${item.status}  ${report.taken_at.slice(0, 16)}  ${sender(item)} #${report.number}`);
		console.log(`          ${report.comment.replaceAll("\n", "\n          ")}`);
		console.log(`          camera ${camera(item)}  world version ${report.world.version ?? "unknown"}`);
		if (item.issue) console.log(`          issue: ${item.issue}`);
		if (item.answer) console.log(`          answer: ${item.answer.text.replaceAll("\n", "\n          ")}`);
		console.log();
	}
}

function describe(item) {
	const { report } = item;
	const files = [report.shot, ...report.references].filter(Boolean).map((image) => image.file).filter((name) => item.files.includes(name));
	const marks = report.marks.map((m) => `${Math.round(m.x * 100)}% × ${Math.round(m.y * 100)}%`).join(", ");
	return [
		`## ${short(item)}: ${report.comment.split("\n")[0]}`,
		"",
		report.comment.includes("\n") ? `${report.comment}\n` : null,
		`- Status: ${item.status}`,
		`- From: ${sender(item)}, their report #${report.number}, ${report.taken_at}`,
		`- World version: ${report.world.version ?? "unknown"}`,
		`- Camera, x y z yaw pitch fov: ${camera(item)}`,
		report.pose && !report.pose.fov_exact ? "- The field of view is approximate: the visitor was in a headset" : null,
		marks ? `- Marks on the picture, from the left and from the top: ${marks}` : null,
		item.issue ? `- Issue: ${item.issue}` : null,
		item.answer ? `- Answer: ${item.answer.text.replaceAll("\n", "\n  ")}` : null,
		"",
		...files.map((name) => `![${name}](${short(item)}/${name})`),
		"",
	].filter((line) => line !== null).join("\n");
}

async function pull(folder, items) {
	mkdirSync(folder, { recursive: true });
	for (const item of items) {
		const place = join(folder, short(item));
		const note = join(place, "report.json");
		const known = existsSync(note) ? JSON.parse(readFileSync(note, "utf8")) : null;
		if (known?.updated_at === item.updated_at) continue;
		mkdirSync(place, { recursive: true });
		for (const name of item.files) {
			const bytes = Buffer.from(await (await ask("GET", `/api/reports/${item.report.id}/${name}`)).arrayBuffer());
			writeFileSync(join(place, `${name}.new`), bytes);
			renameSync(join(place, `${name}.new`), join(place, name));
		}
		for (const name of known?.files ?? []) if (!item.files.includes(name)) rmSync(join(place, name), { force: true });
		writeFileSync(note, JSON.stringify(item, null, 2));
	}
	writeFileSync(join(folder, "reports.json"), JSON.stringify(items, null, 2));
	writeFileSync(join(folder, "reports.md"), `# Bugs\n\n${items.map(describe).join("\n")}`);
	console.log(`${items.length} reports are in ${resolve(folder)}`);
}

async function choose(names) {
	const items = await all();
	return names.map((name) => {
		const fitting = items.filter((item) => name.length >= 4 && item.report.id.startsWith(name));
		return fitting.length === 1 ? fitting[0] : stop(`"${name}" fits ${fitting.length} reports`);
	});
}

async function mark(chosen, change) {
	for (const item of chosen) {
		await ask("PATCH", `/api/reports/${item.report.id}`, change);
		const done = [change.status, change.answer === undefined ? null : "answered", change.issue].filter(Boolean).join(", ");
		console.log(`${short(item)} ${done}: ${item.report.comment.split("\n")[0]}`);
	}
}

function gh(...args) {
	const ran = spawnSync("gh", args, { encoding: "utf8" });
	if (ran.status !== 0) stop(ran.error?.message ?? ran.stderr);
	return ran.stdout.trim();
}

function makeIssue(repo, title, file) {
	// Otherwise the link would lead the one who sent the report nowhere.
	const { visibility } = JSON.parse(gh("repo", "view", repo, "--json", "visibility"));
	if (visibility !== "PUBLIC") stop(`${repo} is not public, so nobody could open the issue`);
	const address = gh("issue", "create", "--repo", repo, "--title", title, "--body-file", file).split("\n").at(-1);
	console.log(`Made ${address}`);
	return address;
}

function options() {
	try {
		const kinds = { all: { type: "boolean" }, answer: { type: "string" }, "answer-file": { type: "string" } };
		for (const name of ["repo", "title", "body-file", "url"]) kinds[name] = { type: "string" };
		return parseArgs({ options: kinds, allowPositionals: true });
	} catch (error) {
		return stop(`${error.message}\n\n${HELP}`);
	}
}

const { values, positionals: [command, ...rest] } = options();
const answer = values["answer-file"] === undefined ? values.answer : readFileSync(values["answer-file"], "utf8");
const wanted = async () => (await all()).filter((item) => values.all || item.status === "open");
if (command === "list") print(await wanted());
else if (command === "pull" && rest.length === 1) await pull(rest[0], await wanted());
else if (["fixed", "declined", "open"].includes(command) && rest.length > 0) await mark(await choose(rest), { status: command, answer });
else if (command === "answer" && rest.length > 0 && answer !== undefined) await mark(await choose(rest), { answer });
else if (command === "issue" && rest.length > 0 && values.url !== undefined) await mark(await choose(rest), { issue: values.url });
else if (command === "issue" && rest.length > 0 && values.repo && values.title && values["body-file"]) {
	const chosen = await choose(rest);
	await mark(chosen, { issue: makeIssue(values.repo, values.title, values["body-file"]) });
}
else stop(HELP);
