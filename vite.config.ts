import adapter from "@sveltejs/adapter-static";
import { sveltekit } from "@sveltejs/kit/vite";
import { defineConfig } from "vite";

export default defineConfig({
	plugins: [
		sveltekit({
			adapter: adapter({ pages: ".build/frontend", fallback: "index.html" }),
			outDir: ".build/svelte-kit",
		}),
	],
	clearScreen: false,
	server: {
		// Must match build.devUrl in src-tauri/tauri.conf.json
		port: 1420,
		strictPort: true,
		watch: {
			ignored: ["**/src-tauri/**"],
		},
	},
});
