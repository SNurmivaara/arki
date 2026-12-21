#!/usr/bin/env bash
# Runs every check. Needs the dev database: docker compose -f docker-compose.dev.yml up -d
set -euo pipefail
cd "$(dirname "$0")"
export DATABASE_URL="${DATABASE_URL:-postgres://arki:arki@127.0.0.1:55432/arki}"

echo "== rust"
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test

echo "== web"
cd web
npm run check
npm test
npm run build

if [[ "${E2E:-0}" == "1" ]]; then
  echo "== e2e (own server on :8081, fresh arki_e2e database)"
  (cd .. && cargo build)
  npx playwright test
fi
