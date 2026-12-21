//! Pull-based sync. Clients ask for every row with `seq > cursor`; the SSE
//! stream only says "something changed, pull again".

use std::convert::Infallible;
use std::time::Duration;

use axum::Json;
use axum::extract::{Query, State};
use axum::response::sse::{Event, KeepAlive, Sse};
use futures::stream::{self, Stream, StreamExt};
use serde::Deserialize;
use sqlx::PgPool;
use sqlx::postgres::PgListener;
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;

use crate::SharedState;
use crate::db;
use crate::error::AppResult;
use crate::model::{Changes, Completion, Item, Member, Section, Store, SyncResponse, Task};

#[macro_export]
macro_rules! task_columns {
    () => {
        "id, title, note, repeat, due_date, done_at, created_at, deleted, seq"
    };
}

#[derive(Deserialize)]
pub struct PullQuery {
    #[serde(default)]
    since: i64,
}

pub async fn pull(
    State(state): State<SharedState>,
    Query(q): Query<PullQuery>,
) -> AppResult<Json<SyncResponse>> {
    Ok(Json(changes_since(&state.pool, q.since).await?))
}

pub async fn changes_since(pool: &PgPool, since: i64) -> sqlx::Result<SyncResponse> {
    let mut tx = db::read_tx(pool).await?;
    let cursor: i64 = sqlx::query_scalar("SELECT last_value FROM change_seq")
        .fetch_one(&mut *tx)
        .await?;
    // A cursor from the future means the database was restored or reset.
    let full = since <= 0 || since > cursor;
    let since = if full { 0 } else { since };

    macro_rules! rows {
        ($ty:ty, $table:literal, $cols:expr) => {
            sqlx::query_as::<_, $ty>(concat!(
                "SELECT ",
                $cols,
                " FROM ",
                $table,
                " WHERE seq > $1 AND ($2 OR NOT deleted) ORDER BY seq"
            ))
            .bind(since)
            .bind(!full)
            .fetch_all(&mut *tx)
            .await?
        };
    }

    let changes = Changes {
        members: sqlx::query_as::<_, Member>(
            "SELECT id, name, seq FROM members WHERE seq > $1 ORDER BY seq",
        )
        .bind(since)
        .fetch_all(&mut *tx)
        .await?,
        tasks: rows!(Task, "tasks", task_columns!()),
        completions: rows!(
            Completion,
            "task_completions",
            "id, task_id, member_id, done_on, done_at, prev_due, next_due, deleted, seq"
        ),
        sections: rows!(Section, "sections", "id, name, pos, deleted, seq"),
        stores: rows!(
            Store,
            "stores",
            "id, name, pos, section_order, hidden_sections, deleted, seq"
        ),
        items: rows!(
            Item,
            "items",
            "id, name, section_id, state, note, state_changed_at, bought_at, pantry, merged_into, deleted, seq"
        ),
    };
    tx.commit().await?;
    Ok(SyncResponse {
        cursor,
        full,
        changes,
    })
}

pub async fn events(
    State(state): State<SharedState>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let pokes = BroadcastStream::new(state.changes.subscribe()).map(|msg| {
        // A lagged receiver missed pokes; any poke makes the client pull.
        let seq = msg.unwrap_or(0);
        Ok(Event::default().event("poke").data(seq.to_string()))
    });
    // Browsers drop events with empty data, so hello carries the current cursor.
    let cursor: i64 = sqlx::query_scalar("SELECT last_value FROM change_seq")
        .fetch_one(&state.pool)
        .await
        .unwrap_or(0);
    let hello =
        stream::once(async move { Ok(Event::default().event("hello").data(cursor.to_string())) });
    Sse::new(hello.chain(pokes)).keep_alive(
        // Cloudflare drops idle connections after 100 s.
        KeepAlive::new().interval(Duration::from_secs(25)),
    )
}

/// Relays Postgres NOTIFY to SSE subscribers, reconnecting forever.
pub async fn listen(pool: PgPool, tx: broadcast::Sender<i64>) {
    loop {
        match PgListener::connect_with(&pool).await {
            Ok(mut listener) => {
                if let Err(e) = listener.listen("arki_changes").await {
                    tracing::warn!("LISTEN failed: {e}");
                } else {
                    loop {
                        match listener.recv().await {
                            Ok(n) => {
                                let _ = tx.send(n.payload().parse().unwrap_or(0));
                            }
                            Err(e) => {
                                tracing::warn!("listener error: {e}");
                                break;
                            }
                        }
                    }
                }
            }
            Err(e) => tracing::warn!("listener connect failed: {e}"),
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}
