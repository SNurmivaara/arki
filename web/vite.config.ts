import { defineConfig } from "vitest/config";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { VitePWA } from "vite-plugin-pwa";

const backend = process.env.ARKI_BACKEND ?? "http://localhost:8080";

export default defineConfig({
  plugins: [
    svelte(),
    VitePWA({
      strategies: "injectManifest",
      srcDir: "src",
      filename: "sw.ts",
      registerType: "autoUpdate",
      injectRegister: "auto",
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
