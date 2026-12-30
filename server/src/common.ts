export interface Env {
	DB: D1Database;
	FILES: R2Bucket;
	NEWCOMERS: RateLimit;
}

export interface Key {
	id: string;
	role: "visitor" | "friend" | "author";
	name: string;
}

/** An answer that is not a success. The program translates the reason for the person. */
export class Refusal extends Error {
	constructor(
		readonly status: number,
		readonly reason: string,
	) {
		super(reason);
	}
}

export function json(value: unknown, status = 200): Response {
	return Response.json(value, { status, headers: { "Cache-Control": "no-store", "X-Content-Type-Options": "nosniff" } });
}

export async function digest(text: string): Promise<string> {
	const bytes = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
	return [...new Uint8Array(bytes)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

export async function isOpen(env: Env): Promise<boolean> {
	return (await env.DB.prepare("SELECT value FROM settings WHERE name = 'open'").first<number>("value")) === 1;
}

/** Reads a small JSON body without trusting the length that the sender names. */
export async function smallJson(request: Request, most: number): Promise<Record<string, unknown>> {
	if (Number(request.headers.get("Content-Length") ?? most + 1) > most) throw new Refusal(413, "too_large");
	let value: unknown;
	try {
		value = await request.json();
	} catch {
		throw new Refusal(400, "bad_json");
	}
	if (typeof value !== "object" || value === null || Array.isArray(value)) throw new Refusal(400, "bad_json");
	return value as Record<string, unknown>;
}
