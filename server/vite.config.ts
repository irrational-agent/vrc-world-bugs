import { cloudflare } from "@cloudflare/vite-plugin";
import { defineConfig } from "vite";

// The tests keep their database apart from the one of `npm run dev`.
const path = process.env.WORLD_BUGS_STATE;

export default defineConfig({ plugins: [cloudflare(path ? { persistState: { path } } : {})] });
