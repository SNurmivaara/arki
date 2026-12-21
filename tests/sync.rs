//! Runs against a real Postgres: `sqlx::test` creates a fresh database per test
//! from DATABASE_URL (see docker-compose.dev.yml).

use arki::auth::Device;
use arki::config::Config;
use arki::model::{ItemState, Op, OpKind, Repeat, RepeatMode, Unit};
use arki::{AppState, SharedState, ops, sync};
use chrono::{NaiveDate, Utc};
use sqlx::PgPool;
use uuid::Uuid;

async fn setup(pool: PgPool) -> (SharedState, Device, Device) {
    let config = Config::new("http://localhost:8080", "UTC", None, None).unwrap();
    let state = AppState::new(pool.clone(), config);
    let mut devices = Vec::new();
    for name in ["A", "B"] {
        let member_id = arki::auth::find_or_create_member(&pool, name)
            .await
            .unwrap();
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO devices (id, member_id, token_hash) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(member_id)
            .bind(arki::auth::hash(&id.to_string()))
            .execute(&pool)
            .await
            .unwrap();
        devices.push(Device { id, member_id });
    }
    let b = devices.pop().unwrap();
    let a = devices.pop().unwrap();
    (state, a, b)
}

fn op(kind: OpKind) -> Op {
    Op {
        op_id: Uuid::now_v7(),
        client_ts: Utc::now(),
        kind,
    }
}

fn date(s: &str) -> NaiveDate {
    s.parse().unwrap()
}

async fn apply(state: &SharedState, device: &Device, op: &Op) -> bool {
    ops::apply_logged(state, device, op).await.unwrap().ok
}

fn weekly() -> Repeat {
    Repeat {
        every: 1,
        unit: Unit::Week,
        mode: RepeatMode::AfterDone,
        weekdays: vec![],
        month_day: None,
        anchor: date("2026-12-21"),
    }
}

#[sqlx::test]
async fn replaying_an_op_is_a_no_op(pool: PgPool) {
    let (state, a, _) = setup(pool.clone()).await;
    let id = Uuid::now_v7();
    let create = op(OpKind::TaskUpsert {
        id,
        title: "Water the plants".into(),
        note: String::new(),
        repeat: Some(weekly()),
        due_date: Some(date("2026-12-21")),
    });
    assert!(apply(&state, &a, &create).await);
    let complete = op(OpKind::TaskComplete {
        id,
        completion_id: Uuid::now_v7(),
        due: Some(date("2026-12-21")),
        done_on: date("2026-12-22"),
    });
    assert!(apply(&state, &a, &complete).await);
    assert!(apply(&state, &a, &complete).await);

    let due: NaiveDate = sqlx::query_scalar("SELECT due_date FROM tasks WHERE id = $1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(due, date("2026-12-29"));
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM task_completions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 1);
}

#[sqlx::test]
async fn two_offline_completions_count_once(pool: PgPool) {
    let (state, a, b) = setup(pool.clone()).await;
    let id = Uuid::now_v7();
    apply(
        &state,
        &a,
        &op(OpKind::TaskUpsert {
            id,
            title: "Vacuum".into(),
            note: String::new(),
            repeat: Some(weekly()),
            due_date: Some(date("2026-12-21")),
        }),
    )
    .await;
    for (device, day) in [(&a, "2026-12-21"), (&b, "2026-12-22")] {
        let complete = op(OpKind::TaskComplete {
            id,
            completion_id: Uuid::now_v7(),
            due: Some(date("2026-12-21")),
            done_on: date(day),
        });
        assert!(apply(&state, device, &complete).await);
    }
    let due: NaiveDate = sqlx::query_scalar("SELECT due_date FROM tasks WHERE id = $1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        due,
        date("2026-12-28"),
        "first completion wins, second is ignored"
    );
}

#[sqlx::test]
async fn undo_restores_the_due_date(pool: PgPool) {
    let (state, a, _) = setup(pool.clone()).await;
    let id = Uuid::now_v7();
    let completion_id = Uuid::now_v7();
    apply(
        &state,
        &a,
        &op(OpKind::TaskUpsert {
            id,
            title: "Trash".into(),
            note: String::new(),
            repeat: Some(weekly()),
            due_date: Some(date("2026-12-21")),
        }),
    )
    .await;
    apply(
        &state,
        &a,
        &op(OpKind::TaskComplete {
            id,
            completion_id,
            due: Some(date("2026-12-21")),
            done_on: date("2026-12-21"),
        }),
    )
    .await;
    apply(&state, &a, &op(OpKind::TaskUncomplete { completion_id })).await;
    let due: NaiveDate = sqlx::query_scalar("SELECT due_date FROM tasks WHERE id = $1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(due, date("2026-12-21"));
}

#[sqlx::test]
async fn same_item_added_on_both_phones_merges(pool: PgPool) {
    let (state, a, b) = setup(pool.clone()).await;
    let first = Uuid::now_v7();
    let second = Uuid::now_v7();
    for (device, id, name) in [(&a, first, "Milk"), (&b, second, " milk ")] {
        let add = op(OpKind::ItemUpsert {
            id,
            name: name.into(),
            section_id: None,
            state: Some(ItemState::Need),
        });
        assert!(apply(&state, device, &add).await);
    }
    // A note queued against the merged-away id still lands on the survivor.
    assert!(
        apply(
            &state,
            &b,
            &op(OpKind::ItemSetNote {
                id: second,
                note: "2 l".into()
            })
        )
        .await
    );

    let sync = sync::changes_since(&pool, 0).await.unwrap();
    let live: Vec<_> = sync.changes.items.iter().filter(|i| !i.deleted).collect();
    assert_eq!(live.len(), 1);
    assert_eq!(live[0].id, first);
    assert_eq!(live[0].note, "2 l");
}

#[sqlx::test]
async fn invalid_ops_are_rejected_and_remembered(pool: PgPool) {
    let (state, a, _) = setup(pool.clone()).await;
    let bad = op(OpKind::TaskUpsert {
        id: Uuid::now_v7(),
        title: "   ".into(),
        note: String::new(),
        repeat: None,
        due_date: None,
    });
    assert!(!apply(&state, &a, &bad).await);
    assert!(!apply(&state, &a, &bad).await);
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 0);
}

#[sqlx::test]
async fn cursor_returns_only_newer_rows_and_tombstones(pool: PgPool) {
    let (state, a, _) = setup(pool.clone()).await;
    let snapshot = sync::changes_since(&pool, 0).await.unwrap();
    assert!(snapshot.full);
    assert_eq!(snapshot.changes.sections.len(), 10, "seeded sections");
    assert_eq!(snapshot.changes.stores.len(), 1, "seeded stores");

    let id = Uuid::now_v7();
    apply(
        &state,
        &a,
        &op(OpKind::ItemUpsert {
            id,
            name: "Coffee".into(),
            section_id: None,
            state: None,
        }),
    )
    .await;
    apply(&state, &a, &op(OpKind::ItemDelete { id })).await;

    let delta = sync::changes_since(&pool, snapshot.cursor).await.unwrap();
    assert!(!delta.full);
    assert!(delta.changes.sections.is_empty());
    assert_eq!(delta.changes.items.len(), 1);
    assert!(delta.changes.items[0].deleted, "tombstone is sent");

    let fresh = sync::changes_since(&pool, 0).await.unwrap();
    assert!(fresh.changes.items.is_empty(), "snapshots skip tombstones");

    let future = sync::changes_since(&pool, delta.cursor + 1000)
        .await
        .unwrap();
    assert!(future.full, "a cursor from the future forces a full resync");
}

#[sqlx::test]
async fn cart_holds_shopping_ticks_until_done_shopping(pool: PgPool) {
    let (state, a, b) = setup(pool.clone()).await;
    let (milk, coffee) = (Uuid::now_v7(), Uuid::now_v7());
    for (id, name) in [(milk, "Milk"), (coffee, "Coffee")] {
        apply(
            &state,
            &a,
            &op(OpKind::ItemUpsert {
                id,
                name: name.into(),
                section_id: None,
                state: Some(ItemState::Need),
            }),
        )
        .await;
    }
    let pool = &pool;
    let bought = |id: Uuid| async move {
        sqlx::query_scalar::<_, Option<chrono::DateTime<Utc>>>(
            "SELECT bought_at FROM items WHERE id = $1",
        )
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
        .is_some()
    };

    // Ticked off while shopping: in the cart. Set to "have" from the pantry: not.
    let tick = |id, shopping| {
        op(OpKind::ItemSetState {
            id,
            state: ItemState::Have,
            shopping,
        })
    };
    apply(&state, &a, &tick(milk, true)).await;
    apply(&state, &b, &tick(coffee, false)).await;
    assert!(bought(milk).await);
    assert!(!bought(coffee).await);

    // Either phone can finish the trip.
    apply(&state, &b, &op(OpKind::CartClear {})).await;
    assert!(!bought(milk).await);
}

#[sqlx::test]
async fn pantry_is_opt_in_and_follows_merged_items(pool: PgPool) {
    let (state, a, b) = setup(pool.clone()).await;
    let pantry = |name: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, bool>(
                "SELECT pantry FROM items WHERE name = $1 AND NOT deleted",
            )
            .bind(name)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let upsert = |id, name: &str| {
        op(OpKind::ItemUpsert {
            id,
            name: name.into(),
            section_id: None,
            state: Some(ItemState::Have),
        })
    };

    // New items are only remembered, not kept in the pantry.
    let flour = Uuid::now_v7();
    apply(&state, &a, &upsert(flour, "Flour")).await;
    assert!(!pantry("Flour").await);
    apply(
        &state,
        &a,
        &op(OpKind::ItemSetPantry {
            id: flour,
            pantry: true,
        }),
    )
    .await;
    assert!(pantry("Flour").await);

    // B adds the same name offline and marks its copy; that lands on the merged item.
    let (rice_a, rice_b) = (Uuid::now_v7(), Uuid::now_v7());
    apply(&state, &a, &upsert(rice_a, "Riisi")).await;
    apply(&state, &b, &upsert(rice_b, "riisi")).await;
    apply(
        &state,
        &b,
        &op(OpKind::ItemSetPantry {
            id: rice_b,
            pantry: true,
        }),
    )
    .await;
    assert!(pantry("Riisi").await);
}
