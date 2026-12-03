// SPA mode for Tauri: there is no Node server, so adapter-static with an index.html fallback.
// See https://v2.tauri.app/start/frontend/sveltekit/
import adapter from "@sveltejs/adapter-static";
import { vitePreprocess } from "@sveltejs/vite-plugin-svelte";

/** @type {import('@sveltejs/kit').Config} */
const config = {
  preprocess: vitePreprocess(),
  compilerOptions: {
    // Runes mode everywhere: Svelte 4 syntax (`export let`, `$:`) is a compile error (ADR 0002).
    runes: true,
  },
  kit: {
    adapter: adapter({ fallback: "index.html" }),
  },
};

export default config;
