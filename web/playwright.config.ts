import { defineConfig, devices } from "@playwright/test";
import { ADMIN_DATABASE_URL, E2E_DATABASE_URL, E2E_PORT, E2E_URL } from "./e2e/env";

// Needs the debug binary (cargo build) and psql. Starts its own server on a fresh database.
export default defineConfig({
  testDir: "e2e",
  timeout: 60_000,
  expect: { timeout: 5_000 },
  use: {
    baseURL: E2E_URL,
    ...devices["Pixel 7"],
  },
  webServer: {
    command:
      `psql "${ADMIN_DATABASE_URL}" -q -c "DROP DATABASE IF EXISTS arki_e2e WITH (FORCE)" -c "CREATE DATABASE arki_e2e"` +
      " && ../target/debug/arki serve",
    url: `${E2E_URL}/api/health`,
    env: { DATABASE_URL: E2E_DATABASE_URL, ARKI_BIND: `127.0.0.1:${E2E_PORT}`, ARKI_PUBLIC_URL: E2E_URL },
    reuseExistingServer: false,
  },
});
