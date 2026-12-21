# Arki

A small self-hosted PWA for a household's chores and groceries. It does three things:

- **Chores**: chores that repeat ("water the plants every week"), one-offs with a date, and a someday list.
- **Shopping**: a shared shopping list, grouped by section in each store's walking order, with a shared cart while you shop.
- **Pantry**: a memory of everything you've bought. Each item is either *need* or *have*, so "ran out of coffee" is one tap.

It installs to the home screen on Android and iPhone, works offline in the store, and syncs live between phones. No accounts or passwords: each device is paired once with a link or a 6-character code.

Product spec and the things Arki deliberately leaves out: [docs/product.md](docs/product.md).

## How it works

One Rust binary (axum, sqlx, Postgres) serves the API and the Svelte 5 app, which is embedded in it.

- **Sync is an op log.** Every change is a semantic op like `item.set_state` or `task.complete`. The phone applies it to its IndexedDB copy straight away and queues it. The server applies queued ops idempotently and stamps changed rows with a global `seq`; phones pull everything past their cursor. An SSE stream only says "something changed".
- **Conflicts resolve by meaning, not by row.** Two phones completing the same chore offline count once, and two phones adding "milk" offline merge into one item.
- **Push without OpenSSL.** Web Push encryption (RFC 8291) and VAPID (RFC 8292) are implemented on RustCrypto. They're checked against the RFC test vector.
- **Recurrence** lives in `src/recurrence.rs` and a TypeScript mirror in `web/src/lib/recurrence.ts`, so phones can reschedule offline. Both run the same cases in `web/src/lib/recurrence.cases.json`.
- **Types**: TypeScript types in `web/src/lib/gen` are generated from the Rust structs by `cargo test`.

## Development

You need Rust (stable), Node 24+ and Docker.

```sh
docker compose -f docker-compose.dev.yml up -d   # Postgres on 127.0.0.1:55432
export DATABASE_URL=postgres://arki:arki@127.0.0.1:55432/arki

(cd web && npm ci && npm run build)              # the binary embeds web/dist
cargo run -- serve                               # http://localhost:8080
cargo run -- pair --member "Me"                  # prints a pairing link
```

For frontend work with hot reload, run `npm run dev` in `web/` and open http://localhost:5173. Vite proxies `/api` to the server. Start the server with `ARKI_PUBLIC_URL=http://localhost:5173` so the origin check accepts writes.

Push needs a key pair: `cargo run -- vapid-keys`, then set `ARKI_VAPID_PRIVATE_KEY`.

### Tests

```sh
./test.sh          # fmt, clippy, Rust unit + DB tests, svelte-check, vitest, build
E2E=1 ./test.sh    # plus Playwright: two phones, live sync, offline, drag, pairing
                   # (starts its own server on :8081 with a fresh arki_e2e database)
```

## Deploying

Arki needs Postgres and an HTTPS origin.

1. Create the database and role: `psql -h <host> -U postgres -f deploy/create-db.sql` (change the password first).
2. Copy `deploy/docker-compose.yml` and `deploy/.env.example` (as `.env`) next to each other and fill in `.env`. Generate the VAPID key with `docker run --rm ghcr.io/snurmivaara/arki vapid-keys`.
3. `docker compose up -d`.
4. Serve the container over HTTPS through your reverse proxy or tunnel. Don't put a login proxy in front: Arki pairs devices itself.
5. Pair your phone with `docker exec -it arki arki pair --member "<name>"`, then open the link.
6. Pair other phones from a paired one: **Settings → Advanced → Devices → Add a device**, then share the link or show the QR.
   - **iPhone**: open the link in Safari. Arki asks to be added to the Home Screen first (Share → Add to Home Screen), then pairs itself when opened from there. If that fails, type the 6-character code in the app.
   - **Android**: open the link in Chrome. It pairs right away; Chrome then offers to install.
7. Each phone can turn on the morning reminder in Settings. On iPhone this only works in the Home Screen app.

Releases: publish a GitHub release `vX.Y.Z` and the image is pushed to GHCR.

## Layout

```
src/             Rust server: ops.rs (applying ops), sync.rs (pull + SSE), recurrence.rs,
                 auth.rs (pairing), push.rs (Web Push), digest.rs (morning reminder)
migrations/      Plain SQL, applied on startup. Never edit a released migration, and keep them
                 additive (new columns nullable or defaulted) so the previous image still runs.
web/src/lib/     Sync engine (sync.svelte.ts), local op application (apply.ts), recurrence.ts
web/src/views/   Chores, Shopping, Pantry, Settings, pairing screens
web/e2e/         Playwright tests
deploy/          Example compose file, env example, database creation SQL
```
