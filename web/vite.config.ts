import { defineConfig } from "vitest/config";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { VitePWA } from "vite-plugin-pwa";

const backend = process.env.ARKI_BACKEND ?? "http://localhost:8080";

// Names this build. The bundle carries it and the server reads it from build.txt,
// so an open page can tell when the server runs a newer release (src/lib/updates.ts).
const build = `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;

export default defineConfig({
  define: { __ARKI_BUILD__: JSON.stringify(build) },
  plugins: [
    svelte(),
    {
      name: "arki-build-id",
      apply: "build",
      generateBundle() {
        this.emitFile({ type: "asset", fileName: "build.txt", source: build });
      },
    },
    VitePWA({
      strategies: "injectManifest",
      srcDir: "src",
      filename: "sw.ts",
      // src/lib/updates.ts registers the worker and reloads onto new releases.
      injectRegister: false,
      // The server renders the manifest itself so pairing links can set start_url.
      manifest: false,
      injectManifest: {
        globPatterns: ["**/*.{js,css,html,svg,png,woff2}"],
      },
    }),
  ],
  server: {
    proxy: {
      "/api": { target: backend, changeOrigin: false },
      "/manifest.webmanifest": backend,
    },
  },
  test: {
    include: ["src/**/*.test.ts"],
  },
});
