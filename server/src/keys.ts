import { type Env, type Key, Refusal, digest, isOpen, json, smallJson } from "./common.ts";

const DAY = 86_400_000;
/** Even a flood from many addresses stops here until the next day. */
const NEW_KEYS_A_DAY = 200;
/** Versions of the text that the person has agreed to. The first one is in program 0.2.0. */
const AGREEMENTS = [1, 2, 3];

/** A program introduces itself after its owner has agreed to send reports, and gets a key of its own. */
export async function introduce(request: Request, env: Env): Promise<Response> {
	const address = request.headers.get("CF-Connecting-IP") ?? "local";
	if (!(await env.NEWCOMERS.limit({ key: address })).success) throw new Refusal(429, "too_many");
	const { agreed } = await smallJson(request, 1000);
	if (!AGREEMENTS.includes(agreed as number)) throw new Refusal(400, "not_agreed");
	if (!(await isOpen(env))) throw new Refusal(403, "closed");
	const now = Date.now();
	const fresh = await env.DB.prepare("SELECT COUNT(*) AS n FROM keys WHERE role = 'visitor' AND created_at > ?")
		.bind(now - DAY)
		.first<number>("n");
	if ((fresh ?? 0) >= NEW_KEYS_A_DAY) throw new Refusal(429, "too_many");

	const random = (n: number) => crypto.getRandomValues(new Uint8Array(n));
	const key = `wb_${btoa(String.fromCharCode(...random(32))).replace(/\+/g, "-").replace(/\//g, "_").replace(/=/g, "")}`;
	const id = [...random(4)].map((b) => b.toString(16).padStart(2, "0")).join("");
	await env.DB.prepare("INSERT INTO keys (id, hash, role, created_at) VALUES (?, ?, 'visitor', ?)")
		.bind(id, await digest(key), now)
		.run();
	return json({ key }, 201);
}

export async function keyOf(request: Request, env: Env): Promise<Key> {
	const [, given] = /^Bearer (wb_[\w-]{43})$/.exec(request.headers.get("Authorization") ?? "") ?? [];
	if (given === undefined) throw new Refusal(401, "no_key");
	const key = await env.DB.prepare("SELECT id, role, name FROM keys WHERE hash = ? AND revoked = 0")
		.bind(await digest(given))
		.first<Key>();
	if (key === null) throw new Refusal(401, "unknown_key");
	return key;
}
