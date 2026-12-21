//! Applies client operations to the projection tables. Each op runs in its own
//! transaction, holding the seq lock, and is recorded in `ops` so a replay is a
//! no-op.

use axum::Json;
use axum::extract::{Extension, State};
use chrono::{NaiveDate, Utc};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::auth::Device;
use crate::error::AppResult;
use crate::model::{ItemState, Op, OpKind, OpResult, OpsRequest, OpsResponse, Repeat, Task};
use crate::{SharedState, db, recurrence, sync};

type Tx = Transaction<'static, Postgres>;

#[derive(Debug)]
pub enum ApplyError {
    /// The op is invalid. It is recorded as rejected and the client drops it.
    Reject(String),
    Db(sqlx::Error),
}

impl From<sqlx::Error> for ApplyError {
    fn from(e: sqlx::Error) -> Self {
        ApplyError::Db(e)
    }
}

type ApplyResult = Result<(), ApplyError>;

fn reject<T>(msg: impl Into<String>) -> Result<T, ApplyError> {
    Err(ApplyError::Reject(msg.into()))
}

const MAX_OPS_PER_REQUEST: usize = 500;

pub async fn post_ops(
    State(state): State<SharedState>,
    Extension(device): Extension<Device>,
    Json(req): Json<OpsRequest>,
) -> AppResult<Json<OpsResponse>> {
    let mut results = Vec::with_capacity(req.ops.len());
    for op in req.ops.iter().take(MAX_OPS_PER_REQUEST) {
        results.push(apply_logged(&state, &device, op).await?);
    }
    let sync = sync::changes_since(&state.pool, req.since).await?;
    Ok(Json(OpsResponse { results, sync }))
}

pub async fn apply_logged(
    state: &SharedState,
    device: &Device,
    op: &Op,
) -> anyhow::Result<OpResult> {
    let mut tx = db::write_tx(&state.pool).await?;
    let previous: Option<(String, Option<String>)> =
        sqlx::query_as("SELECT status, error FROM ops WHERE op_id = $1")
            .bind(op.op_id)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some((status, error)) = previous {
        return Ok(OpResult {
            op_id: op.op_id,
            ok: status == "applied",
            error,
        });
    }

    let outcome = apply(&mut tx, device, op).await;
    let error = match outcome {
        Ok(()) => None,
        Err(ApplyError::Reject(msg)) => {
            // Undo any partial writes, then record the rejection.
            tx.rollback().await?;
            tx = db::write_tx(&state.pool).await?;
            Some(msg)
        }
        Err(ApplyError::Db(e)) => return Err(e.into()),
    };

    sqlx::query(
        "INSERT INTO ops (op_id, device_id, member_id, kind, data, client_ts, status, error)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(op.op_id)
    .bind(device.id)
    .bind(device.member_id)
    .bind(op.kind.name())
    .bind(serde_json::to_value(&op.kind)?)
    .bind(op.client_ts)
    .bind(if error.is_none() {
        "applied"
    } else {
        "rejected"
    })
    .bind(&error)
    .execute(&mut *tx)
    .await?;
    if error.is_none() {
        db::notify_change(&mut tx).await?;
    } else {
        tracing::info!(op = op.kind.name(), error = ?error, "rejected op");
    }
    tx.commit().await?;

    Ok(OpResult {
        op_id: op.op_id,
        ok: error.is_none(),
        error,
    })
}

pub async fn apply(tx: &mut Tx, device: &Device, op: &Op) -> ApplyResult {
    match &op.kind {
        OpKind::TaskUpsert {
            id,
            title,
            note,
            repeat,
            due_date,
        } => task_upsert(tx, *id, title, note, repeat.as_ref(), *due_date).await,
        OpKind::TaskDelete { id } => {
            sqlx::query("UPDATE tasks SET deleted = true, seq = nextval('change_seq') WHERE id = $1 AND NOT deleted")
                .bind(id)
                .execute(&mut **tx)
                .await?;
            Ok(())
        }
        OpKind::TaskComplete {
            id,
            completion_id,
            due,
            done_on,
        } => task_complete(tx, device, *id, *completion_id, *due, *done_on).await,
        OpKind::TaskUncomplete { completion_id } => task_uncomplete(tx, *completion_id).await,
        OpKind::ItemUpsert {
            id,
            name,
            section_id,
            state,
        } => item_upsert(tx, *id, name, *section_id, *state).await,
        OpKind::ItemSetState {
            id,
            state,
            shopping,
        } => {
            let id = resolve_item(tx, *id).await?;
            // A tick synced late from an offline phone keeps the time it happened.
            let bought_at =
                (*shopping && *state == ItemState::Have).then(|| op.client_ts.min(Utc::now()));
            sqlx::query(
                "UPDATE items SET state = $2, state_changed_at = now(), bought_at = $3,
                     note = CASE WHEN $2 = 'have' THEN '' ELSE note END,
                     seq = nextval('change_seq')
                 WHERE id = $1 AND NOT deleted",
            )
            .bind(id)
            .bind(state.as_str())
            .bind(bought_at)
            .execute(&mut **tx)
            .await?;
            Ok(())
        }
        OpKind::ItemSetPantry { id, pantry } => {
            let id = resolve_item(tx, *id).await?;
            sqlx::query(
                "UPDATE items SET pantry = $2, seq = nextval('change_seq')
                 WHERE id = $1 AND NOT deleted AND pantry <> $2",
            )
            .bind(id)
            .bind(pantry)
            .execute(&mut **tx)
            .await?;
            Ok(())
        }
        OpKind::CartClear {} => {
            sqlx::query(
                "UPDATE items SET bought_at = NULL, seq = nextval('change_seq') WHERE bought_at IS NOT NULL",
            )
            .execute(&mut **tx)
            .await?;
            Ok(())
        }
        OpKind::ItemSetNote { id, note } => {
            let id = resolve_item(tx, *id).await?;
            let note = limit(note.trim(), 200, "Note")?;
            sqlx::query("UPDATE items SET note = $2, seq = nextval('change_seq') WHERE id = $1 AND NOT deleted")
                .bind(id)
                .bind(note)
                .execute(&mut **tx)
                .await?;
            Ok(())
        }
        OpKind::ItemDelete { id } => {
            let id = resolve_item(tx, *id).await?;
            sqlx::query("UPDATE items SET deleted = true, seq = nextval('change_seq') WHERE id = $1 AND NOT deleted")
                .bind(id)
                .execute(&mut **tx)
                .await?;
            Ok(())
        }
        OpKind::SectionUpsert { id, name, pos } => {
            let name = required(name, 60, "Section name")?;
            sqlx::query(
                "INSERT INTO sections (id, name, pos, seq) VALUES ($1, $2, $3, nextval('change_seq'))
                 ON CONFLICT (id) DO UPDATE SET name = EXCLUDED.name, pos = EXCLUDED.pos, seq = EXCLUDED.seq
                 WHERE NOT sections.deleted",
            )
            .bind(id)
            .bind(name)
            .bind(finite(*pos)?)
            .execute(&mut **tx)
            .await?;
            Ok(())
        }
        OpKind::SectionDelete { id } => {
            sqlx::query("UPDATE items SET section_id = NULL, seq = nextval('change_seq') WHERE section_id = $1")
                .bind(id)
                .execute(&mut **tx)
                .await?;
            sqlx::query("UPDATE sections SET deleted = true, seq = nextval('change_seq') WHERE id = $1 AND NOT deleted")
                .bind(id)
                .execute(&mut **tx)
                .await?;
            Ok(())
        }
        OpKind::StoreUpsert {
            id,
            name,
            pos,
            section_order,
            hidden_sections,
        } => {
            let name = required(name, 40, "Store name")?;
            sqlx::query(
                "INSERT INTO stores (id, name, pos, section_order, hidden_sections, seq)
                 VALUES ($1, $2, $3, $4, $5, nextval('change_seq'))
                 ON CONFLICT (id) DO UPDATE SET name = EXCLUDED.name, pos = EXCLUDED.pos,
                     section_order = EXCLUDED.section_order,
                     hidden_sections = EXCLUDED.hidden_sections, seq = EXCLUDED.seq
                 WHERE NOT stores.deleted",
            )
            .bind(id)
            .bind(name)
            .bind(finite(*pos)?)
            .bind(section_order)
            .bind(hidden_sections)
            .execute(&mut **tx)
            .await?;
            Ok(())
        }
        OpKind::StoreDelete { id } => {
            sqlx::query("UPDATE stores SET deleted = true, seq = nextval('change_seq') WHERE id = $1 AND NOT deleted")
                .bind(id)
                .execute(&mut **tx)
                .await?;
            Ok(())
        }
        OpKind::MemberRename { id, name } => {
            let name = required(name, 40, "Name")?;
            sqlx::query("UPDATE members SET name = $2, seq = nextval('change_seq') WHERE id = $1")
                .bind(id)
                .bind(name)
                .execute(&mut **tx)
                .await?;
            Ok(())
        }
    }
}

fn required<'a>(value: &'a str, max: usize, what: &str) -> Result<&'a str, ApplyError> {
    let value = value.trim();
    if value.is_empty() {
        return reject(format!("{what} can't be empty"));
    }
    limit(value, max, what)
}

fn limit<'a>(value: &'a str, max: usize, what: &str) -> Result<&'a str, ApplyError> {
    if value.chars().count() > max {
        return reject(format!("{what} is too long"));
    }
    Ok(value)
}

fn finite(pos: f64) -> Result<f64, ApplyError> {
    if pos.is_finite() {
        Ok(pos)
    } else {
        reject("Invalid position")
    }
}

fn validate_repeat(repeat: &Repeat) -> ApplyResult {
    if !(1..=365).contains(&repeat.every) {
        return reject("Repeat interval must be 1-365");
    }
    if repeat.weekdays.iter().any(|d| !(1..=7).contains(d)) {
        return reject("Invalid weekday");
    }
    if repeat.month_day.is_some_and(|d| !(1..=31).contains(&d)) {
        return reject("Invalid day of month");
    }
    Ok(())
}

async fn task_upsert(
    tx: &mut Tx,
    id: Uuid,
    title: &str,
    note: &str,
    repeat: Option<&Repeat>,
    due_date: Option<NaiveDate>,
) -> ApplyResult {
    let title = required(title, 200, "Title")?;
    let note = limit(note.trim(), 2000, "Note")?;
    if let Some(r) = repeat {
        validate_repeat(r)?;
        if due_date.is_none() {
            return reject("A repeating chore needs a due date");
        }
    }
    sqlx::query(
        "INSERT INTO tasks (id, title, note, repeat, due_date, seq)
         VALUES ($1, $2, $3, $4, $5, nextval('change_seq'))
         ON CONFLICT (id) DO UPDATE SET title = EXCLUDED.title, note = EXCLUDED.note,
             repeat = EXCLUDED.repeat, due_date = EXCLUDED.due_date, seq = EXCLUDED.seq
         WHERE NOT tasks.deleted",
    )
    .bind(id)
    .bind(title)
    .bind(note)
    .bind(repeat.map(sqlx::types::Json))
    .bind(due_date)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn load_task(tx: &mut Tx, id: Uuid) -> Result<Option<Task>, ApplyError> {
    Ok(sqlx::query_as::<_, Task>(concat!(
        "SELECT ",
        crate::task_columns!(),
        " FROM tasks WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?)
}

async fn task_complete(
    tx: &mut Tx,
    device: &Device,
    id: Uuid,
    completion_id: Uuid,
    due: Option<NaiveDate>,
    done_on: NaiveDate,
) -> ApplyResult {
    let Some(task) = load_task(tx, id).await? else {
        return reject("Chore not found");
    };
    if task.deleted {
        return Ok(());
    }
    let next_due = match &task.repeat {
        Some(repeat) => {
            // Someone already completed this occurrence. Counting it twice
            // would skip a whole interval.
            if task.due_date != due {
                return Ok(());
            }
            let next = recurrence::next_due(repeat, due, done_on);
            sqlx::query(
                "UPDATE tasks SET due_date = $2, seq = nextval('change_seq') WHERE id = $1",
            )
            .bind(id)
            .bind(next)
            .execute(&mut **tx)
            .await?;
            Some(next)
        }
        None => {
            if task.done_at.is_some() {
                return Ok(());
            }
            sqlx::query(
                "UPDATE tasks SET done_at = now(), seq = nextval('change_seq') WHERE id = $1",
            )
            .bind(id)
            .execute(&mut **tx)
            .await?;
            None
        }
    };
    sqlx::query(
        "INSERT INTO task_completions (id, task_id, member_id, done_on, done_at, prev_due, next_due, seq)
         VALUES ($1, $2, $3, $4, now(), $5, $6, nextval('change_seq'))
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(completion_id)
    .bind(id)
    .bind(device.member_id)
    .bind(done_on)
    .bind(task.due_date)
    .bind(next_due)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn task_uncomplete(tx: &mut Tx, completion_id: Uuid) -> ApplyResult {
    let row: Option<(Uuid, Option<NaiveDate>, Option<NaiveDate>, bool)> = sqlx::query_as(
        "SELECT task_id, prev_due, next_due, deleted FROM task_completions WHERE id = $1",
    )
    .bind(completion_id)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((task_id, prev_due, next_due, deleted)) = row else {
        return Ok(());
    };
    if deleted {
        return Ok(());
    }
    if let Some(task) = load_task(tx, task_id).await? {
        if task.repeat.is_some() {
            // Only roll the date back if nothing has moved it since.
            if task.due_date == next_due {
                sqlx::query(
                    "UPDATE tasks SET due_date = $2, seq = nextval('change_seq') WHERE id = $1",
                )
                .bind(task_id)
                .bind(prev_due)
                .execute(&mut **tx)
                .await?;
            }
        } else {
            sqlx::query(
                "UPDATE tasks SET done_at = NULL, seq = nextval('change_seq') WHERE id = $1",
            )
            .bind(task_id)
            .execute(&mut **tx)
            .await?;
        }
    }
    sqlx::query(
        "UPDATE task_completions SET deleted = true, seq = nextval('change_seq') WHERE id = $1",
    )
    .bind(completion_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub fn normalize_name(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Follows a merge so ops queued against a merged-away item still land.
async fn resolve_item(tx: &mut Tx, id: Uuid) -> Result<Uuid, ApplyError> {
    let row: Option<Option<Uuid>> =
        sqlx::query_scalar("SELECT merged_into FROM items WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut **tx)
            .await?;
    match row {
        None => reject("Item not found"),
        Some(merged) => Ok(merged.unwrap_or(id)),
    }
}

async fn item_upsert(
    tx: &mut Tx,
    id: Uuid,
    name: &str,
    section_id: Option<Uuid>,
    state: Option<ItemState>,
) -> ApplyResult {
    let name = required(name, 100, "Name")?;
    let norm = normalize_name(name);
    let section_id: Option<Uuid> = match section_id {
        Some(s) => {
            sqlx::query_scalar("SELECT id FROM sections WHERE id = $1 AND NOT deleted")
                .bind(s)
                .fetch_optional(&mut **tx)
                .await?
        }
        None => None,
    };
    let existing: Option<(bool, Option<Uuid>)> =
        sqlx::query_as("SELECT deleted, merged_into FROM items WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut **tx)
            .await?;
    let same_name: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM items WHERE name_norm = $1 AND NOT deleted AND id <> $2",
    )
    .bind(&norm)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?;

    match existing {
        Some((_, Some(target))) => {
            // Already merged. Edits go to the surviving item.
            Box::pin(item_upsert(tx, target, name, section_id, state)).await
        }
        Some((false, None)) => {
            if same_name.is_some() {
                return reject(format!("\"{name}\" is already in the pantry"));
            }
            sqlx::query(
                "UPDATE items SET name = $2, name_norm = $3, section_id = $4,
                     state = COALESCE($5, state),
                     state_changed_at = CASE WHEN $5 IS NULL OR $5 = state THEN state_changed_at ELSE now() END,
                     bought_at = CASE WHEN $5 IS NULL OR $5 = state THEN bought_at ELSE NULL END,
                     seq = nextval('change_seq')
                 WHERE id = $1",
            )
            .bind(id)
            .bind(name)
            .bind(&norm)
            .bind(section_id)
            .bind(state.map(ItemState::as_str))
            .execute(&mut **tx)
            .await?;
            Ok(())
        }
        Some((true, None)) => {
            // Re-adding a forgotten item revives it unless the name is taken.
            if let Some(target) = same_name {
                return merge_into(tx, id, target, state).await;
            }
            sqlx::query(
                "UPDATE items SET name = $2, name_norm = $3, section_id = $4, state = $5,
                     note = '', state_changed_at = now(), bought_at = NULL, deleted = false, seq = nextval('change_seq')
                 WHERE id = $1",
            )
            .bind(id)
            .bind(name)
            .bind(&norm)
            .bind(section_id)
            .bind(state.unwrap_or(ItemState::Need).as_str())
            .execute(&mut **tx)
            .await?;
            Ok(())
        }
        None => {
            if let Some(target) = same_name {
                // Both phones added "milk" offline. Keep one item and point the
                // other id at it.
                sqlx::query(
                    "INSERT INTO items (id, name, name_norm, section_id, state, merged_into, deleted, seq)
                     VALUES ($1, $2, $3, $4, 'need', $5, true, nextval('change_seq'))",
                )
                .bind(id)
                .bind(name)
                .bind(&norm)
                .bind(section_id)
                .bind(target)
                .execute(&mut **tx)
                .await?;
                return merge_into(tx, id, target, state).await;
            }
            sqlx::query(
                "INSERT INTO items (id, name, name_norm, section_id, state, seq)
                 VALUES ($1, $2, $3, $4, $5, nextval('change_seq'))",
            )
            .bind(id)
            .bind(name)
            .bind(&norm)
            .bind(section_id)
            .bind(state.unwrap_or(ItemState::Need).as_str())
            .execute(&mut **tx)
            .await?;
            Ok(())
        }
    }
}

async fn merge_into(
    tx: &mut Tx,
    from: Uuid,
    target: Uuid,
    state: Option<ItemState>,
) -> ApplyResult {
    sqlx::query("UPDATE items SET merged_into = $2, deleted = true, seq = nextval('change_seq') WHERE id = $1")
        .bind(from)
        .bind(target)
        .execute(&mut **tx)
        .await?;
    // A staple stays a staple, whichever copy was marked.
    sqlx::query(
        "UPDATE items t SET pantry = true, seq = nextval('change_seq')
         FROM items f WHERE f.id = $1 AND t.id = $2 AND f.pantry AND NOT t.pantry",
    )
    .bind(from)
    .bind(target)
    .execute(&mut **tx)
    .await?;
    if let Some(state) = state {
        sqlx::query(
            "UPDATE items SET state = $2, state_changed_at = now(), bought_at = NULL, seq = nextval('change_seq')
             WHERE id = $1 AND state <> $2",
        )
        .bind(target)
        .bind(state.as_str())
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}
