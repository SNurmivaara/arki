-- Every synced row carries `seq`, taken from one global sequence. Clients pull
-- "everything with seq > my cursor". Writers hold an exclusive advisory lock and
-- readers a shared one, so a cursor never skips a row that commits late.
CREATE SEQUENCE change_seq;

CREATE TABLE members (
    id uuid PRIMARY KEY,
    name text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    seq bigint NOT NULL DEFAULT nextval('change_seq')
);

CREATE TABLE devices (
    id uuid PRIMARY KEY,
    member_id uuid NOT NULL REFERENCES members (id),
    name text NOT NULL DEFAULT '',
    token_hash bytea NOT NULL UNIQUE,
    created_at timestamptz NOT NULL DEFAULT now(),
    last_seen_at timestamptz NOT NULL DEFAULT now(),
    revoked_at timestamptz,
    digest_enabled boolean NOT NULL DEFAULT false,
    digest_time time NOT NULL DEFAULT '08:00',
    digest_last_sent date
);

CREATE TABLE pair_codes (
    code_hash bytea PRIMARY KEY,
    member_id uuid NOT NULL REFERENCES members (id),
    expires_at timestamptz NOT NULL,
    used_at timestamptz
);

-- Append-only log of every client operation. The primary key makes replays idempotent.
CREATE TABLE ops (
    op_id uuid PRIMARY KEY,
    device_id uuid REFERENCES devices (id),
    member_id uuid REFERENCES members (id),
    kind text NOT NULL,
    data jsonb NOT NULL,
    client_ts timestamptz,
    received_at timestamptz NOT NULL DEFAULT now(),
    status text NOT NULL CHECK (status IN ('applied', 'rejected')),
    error text
);

CREATE TABLE tasks (
    id uuid PRIMARY KEY,
    title text NOT NULL,
    note text NOT NULL DEFAULT '',
    repeat jsonb,
    due_date date,
    done_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    deleted boolean NOT NULL DEFAULT false,
    seq bigint NOT NULL
);

CREATE TABLE task_completions (
    id uuid PRIMARY KEY,
    task_id uuid NOT NULL REFERENCES tasks (id),
    member_id uuid REFERENCES members (id),
    done_on date NOT NULL,
    done_at timestamptz NOT NULL,
    prev_due date,
    next_due date,
    deleted boolean NOT NULL DEFAULT false,
    seq bigint NOT NULL
);
CREATE INDEX task_completions_task ON task_completions (task_id, done_at DESC);

CREATE TABLE sections (
    id uuid PRIMARY KEY,
    name text NOT NULL,
    pos double precision NOT NULL,
    deleted boolean NOT NULL DEFAULT false,
    seq bigint NOT NULL
);

CREATE TABLE stores (
    id uuid PRIMARY KEY,
    name text NOT NULL,
    pos double precision NOT NULL,
    section_order uuid [] NOT NULL DEFAULT '{}',
    deleted boolean NOT NULL DEFAULT false,
    seq bigint NOT NULL
);

CREATE TABLE items (
    id uuid PRIMARY KEY,
    name text NOT NULL,
    name_norm text NOT NULL,
    section_id uuid REFERENCES sections (id),
    state text NOT NULL CHECK (state IN ('need', 'have')),
    note text NOT NULL DEFAULT '',
    state_changed_at timestamptz NOT NULL DEFAULT now(),
    -- Set when two devices created the same item offline and the server merged them.
    merged_into uuid REFERENCES items (id),
    deleted boolean NOT NULL DEFAULT false,
    seq bigint NOT NULL
);
CREATE UNIQUE INDEX items_name_norm ON items (name_norm) WHERE NOT deleted;

CREATE TABLE push_subscriptions (
    endpoint text PRIMARY KEY,
    device_id uuid NOT NULL REFERENCES devices (id) ON DELETE CASCADE,
    p256dh text NOT NULL,
    auth text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX members_seq ON members (seq);
CREATE INDEX tasks_seq ON tasks (seq);
CREATE INDEX task_completions_seq ON task_completions (seq);
CREATE INDEX sections_seq ON sections (seq);
CREATE INDEX stores_seq ON stores (seq);
CREATE INDEX items_seq ON items (seq);
