import { bindings, defineConfig, triggers } from "cf/config";
import * as entrypoint from "./src/index.ts" with { type: "cf-worker" };

export default defineConfig({
	worker: {
		name: "world-bugs",
		entrypoint,
		compatibilityDate: "2026-12-26",
		domains: ["bugs.irrational-agent.dev"],
		workersDev: false,
		// Only errors are logged, not who sent what.
		observability: { logs: { enabled: true, invocationLogs: false } },
		env: {
			DB: bindings.d1({ name: "world-bugs", id: "af1f49de-f0e7-41db-89a1-6ce97815f829" }),
			// Private: the pictures are given out only by this Worker, to those who may see them.
			FILES: bindings.r2({ name: "world-bugs-reports" }),
			// New programs that one address may introduce in a minute.
			NEWCOMERS: bindings.rateLimit({ namespace: "7301", simple: { limit: 5, period: 60 } }),
		},
		triggers: [triggers.scheduled({ schedule: "17 3 * * *" })],
	},
});
