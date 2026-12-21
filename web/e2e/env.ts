// The e2e suite runs its own server on its own database, recreated every run, so
// it never touches the dev data you click around in.
const admin = process.env.DATABASE_URL ?? "postgres://arki:arki@127.0.0.1:55432/arki";

export const E2E_PORT = 8081;
export const E2E_URL = `http://localhost:${E2E_PORT}`;
export const ADMIN_DATABASE_URL = admin;
export const E2E_DATABASE_URL = admin.replace(/\/[^/?]+(\?|$)/, "/arki_e2e$1");
