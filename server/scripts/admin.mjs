// Keys and settings of the server. It uses the sign-in of `cf`, so only the owner of the account can run it.
import { spawnSync } from "node:child_process";
import { createHash, randomBytes } from "node:crypto";
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";

const HELP = `npm run admin -- <command>

  keys                        show who may send
  key author <name>           make a key that sees all reports, for the program and inbox.mjs on this PC
  key friend <name> [file]    make a key for somebody else and write it into a file
  revoke <id>                 stop accepting a key
  open | close                let everybody send reports, or only those with a key
  worlds                      show the worlds that collect reports
  world <id> <name>           collect reports from one more world`;

const DATABASE = "af1f49de-f0e7-41db-89a1-6ce97815f829";
const server = join(import.meta.dirname, "..");
const home = join(homedir(), ".world-bugs");

function sql(text, ...params) {
	const args = [join(server, "node_modules/cf/bin/cf"), "d1", "raw", DATABASE, "--sql", text];
	for (const param of params) args.push("--params", String(param));
	const ran = spawnSync(process.execPath, args, { cwd: server, encoding: "utf8" });
	if (ran.status !== 0) stop(ran.stderr || ran.stdout);
	const { columns, rows } = [JSON.parse(ran.stdout)].flat()[0].results;
	return rows.map((row) => Object.fromEntries(columns.map((name, i) => [name, row[i]])));
}

function stop(text) {
	console.error(text);
	process.exit(1);
}

/** The key itself is only written into the file, never shown. */
function makeKey(role, name, file) {
	if (existsSync(file)) stop(`${file} is already there. Move it away first.`);
	const key = `wb_${randomBytes(32).toString("base64url")}`;
	const id = randomBytes(4).toString("hex");
	const hash = createHash("sha256").update(key).digest("hex");
	sql("INSERT INTO keys (id, hash, role, name, created_at) VALUES (?, ?, ?, ?, ?)", id, hash, role, name, Date.now());
	mkdirSync(dirname(file), { recursive: true });
	writeFileSync(file, role === "author" ? `${JSON.stringify({ key }, null, 2)}\n` : `${key}\n`, { mode: 0o600 });
	console.log(`Key ${id} for ${name} is in ${file}`);
}

const [command, first, second, third] = process.argv.slice(2);
switch (command) {
	case "keys":
		console.table(
			sql(`SELECT id, role, name, DATE(created_at / 1000, 'unixepoch') AS made, revoked,
				(SELECT COUNT(*) FROM reports WHERE key_id = keys.id) AS reports FROM keys ORDER BY created_at`),
		);
		break;
	case "key":
		if (!["author", "friend"].includes(first) || !second) stop(HELP);
		if (first === "author") makeKey(first, second, join(home, "server.json"));
		else makeKey(first, second, third ?? join(home, "keys", `${second.replace(/[^\p{L}\d-]+/gu, "-")}.txt`));
		break;
	case "revoke":
		console.log(sql("UPDATE keys SET revoked = 1 WHERE id = ? RETURNING id", first).length ? "Done" : "No such key");
		break;
	case "open":
	case "close":
		sql("UPDATE settings SET value = CAST(? AS INTEGER) WHERE name = 'open'", command === "open" ? 1 : 0);
		console.log(command === "open" ? "Everybody can send reports now" : "Only those with a key can send reports now");
		break;
	case "worlds":
		console.table(sql("SELECT id, name FROM worlds"));
		break;
	case "world":
		if (!/^wrld_[\w-]{36}$/.test(first ?? "") || !second) stop(HELP);
		sql("INSERT INTO worlds VALUES (?, ?) ON CONFLICT DO UPDATE SET name = excluded.name", first, second);
		console.log("Done");
		break;
	default:
		stop(HELP);
}
