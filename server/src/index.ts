import { type Env, type Key, Refusal, json } from "./common.ts";
import { introduce, keyOf } from "./keys.ts";
import { page } from "./page.ts";
import * as reports from "./reports.ts";

const PROJECT = "https://github.com/irrational-agent/vrc-world-bugs";
const REPORT = /^\/api\/reports\/([0-9a-f]{32})(?:\/([a-z0-9.-]{1,40}))?$/;

export default {
	async fetch(request: Request, env: Env): Promise<Response> {
		try {
			return await answer(request, env);
		} catch (error) {
			if (error instanceof Refusal) return json({ error: error.reason }, error.status);
			console.error(error);
			return json({ error: "broken" }, 500);
		}
	},

	async scheduled(_event: ScheduledController, env: Env): Promise<void> {
		await reports.forgetOld(env);
	},
} satisfies ExportedHandler<Env>;

async function answer(request: Request, env: Env): Promise<Response> {
	const url = new URL(request.url);
	const route = `${request.method === "HEAD" ? "GET" : request.method} ${url.pathname}`;
	// Short addresses for banners in worlds.
	if (route === "GET /") return page(request, env);
	if (route === "GET /download") return Response.redirect(`${PROJECT}/releases/latest/download/world-bugs.exe`, 302);
	if (route === "POST /api/keys") return introduce(request, env);
	if (!url.pathname.startsWith("/api/")) throw new Refusal(404, "unknown_address");

	const key: Key = await keyOf(request, env);
	if (route === "GET /api/me") return reports.me(env, key);
	if (route === "GET /api/reports") return reports.list(env, key, url.searchParams);
	const [, id, file] = REPORT.exec(url.pathname) ?? [];
	if (id === undefined) throw new Refusal(404, "unknown_address");
	if (file !== undefined) {
		if (request.method === "PUT") return reports.putFile(request, env, key, id, file);
		if (request.method === "GET") return reports.getFile(env, key, id, file);
	} else {
		if (request.method === "PUT") return reports.put(request, env, key, id);
		if (request.method === "PATCH") return reports.setStatus(request, env, key, id);
		if (request.method === "DELETE") return reports.remove(env, key, id);
	}
	throw new Refusal(405, "unknown_method");
}

