import { type Env, isOpen } from "./common.ts";
import icon from "./page/icon.svg?raw";
import html from "./page/page.html?raw";
import style from "./page/page.css?raw";
import script from "./page/page.js?raw";

/** The page on which people write to the author of a world without the program. It comes whole in one answer. */
export async function page(request: Request, env: Env): Promise<Response> {
	const worlds = await env.DB.prepare("SELECT id, name FROM worlds ORDER BY name").all<{ id: string; name: string }>();
	const start = JSON.stringify({ worlds: worlds.results, open: await isOpen(env) });
	const nonce = crypto.randomUUID();
	const parts: Record<string, string> = {
		// The first language of the browser decides, until the person chooses another one on the page.
		language: /^\s*(uk|ru)\b/i.test(request.headers.get("Accept-Language") ?? "") ? "uk" : "en",
		nonce,
		icon,
		iconAddress: encodeURIComponent(icon),
		style,
		script,
		// The name of a world must not close the script element.
		start: start.replaceAll("<", "\\u003c"),
	};
	return new Response(html.replace(/\{\{(\w+)\}\}/g, (_, name: string) => parts[name] ?? ""), {
		headers: {
			"Content-Type": "text/html; charset=utf-8",
			"Cache-Control": "no-cache",
			"Content-Security-Policy": [
				"default-src 'none'",
				`script-src 'nonce-${nonce}'`,
				`style-src 'nonce-${nonce}'`,
				"img-src blob: data:",
				"connect-src 'self'",
				"base-uri 'none'",
				"form-action 'none'",
				"frame-ancestors 'none'",
			].join("; "),
			"Referrer-Policy": "no-referrer",
			"X-Content-Type-Options": "nosniff",
		},
	});
}
