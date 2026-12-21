//! Plain REST endpoints around the sync core: identity, devices, settings,
//! push subscriptions, and name-based reads for a future MCP server.

use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use uuid::Uuid;

use crate::SharedState;
use crate::auth::Device;
use crate::digest::{self, Notification};
use crate::error::{AppError, AppResult};

/// Readiness for monitoring: 503 when Postgres can't be reached. The container
/// healthcheck stays on /api/health, so a database outage doesn't get Arki
/// restarted or pulled from the proxy while the app shell can still be served.
pub async fn ready(State(state): State<SharedState>) -> (StatusCode, &'static str) {
    let check = sqlx::query("SELECT 1").execute(&state.pool);
    match tokio::time::timeout(Duration::from_secs(3), check).await {
        Ok(Ok(_)) => (StatusCode::OK, "ok"),
        Ok(Err(e)) => {
            tracing::warn!("readiness check failed: {e}");
            (StatusCode::SERVICE_UNAVAILABLE, "database unavailable")
        }
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "database timeout"),
    }
}

#[derive(Serialize)]
pub struct Me {
    device_id: Uuid,
    member_id: Uuid,
    digest_enabled: bool,
    digest_time: String,
    has_push: bool,
    vapid_public_key: Option<String>,
}

pub async fn me(
    State(state): State<SharedState>,
    Extension(device): Extension<Device>,
) -> AppResult<Json<Me>> {
    let (digest_enabled, digest_time, has_push): (bool, NaiveTime, bool) = sqlx::query_as(
        "SELECT digest_enabled, digest_time,
                EXISTS (SELECT 1 FROM push_subscriptions p WHERE p.device_id = d.id)
         FROM devices d WHERE id = $1",
    )
    .bind(device.id)
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(Me {
        device_id: device.id,
        member_id: device.member_id,
        digest_enabled,
        digest_time: digest_time.format("%H:%M").to_string(),
        has_push,
        vapid_public_key: state.config.vapid.as_ref().map(|v| v.public_key.clone()),
    }))
}

#[derive(Deserialize)]
pub struct SettingsUpdate {
    digest_enabled: bool,
    digest_time: String,
}

pub async fn update_settings(
    State(state): State<SharedState>,
    Extension(device): Extension<Device>,
    Json(req): Json<SettingsUpdate>,
) -> AppResult<Json<Me>> {
    let time = NaiveTime::parse_from_str(&req.digest_time, "%H:%M")
        .map_err(|_| AppError::BadRequest("Time must be HH:MM".into()))?;
    // Moving the time later today should still send today's digest.
    sqlx::query(
        "UPDATE devices SET digest_enabled = $2,
             digest_last_sent = CASE WHEN digest_time <> $3 THEN NULL ELSE digest_last_sent END,
             digest_time = $3
         WHERE id = $1",
    )
    .bind(device.id)
    .bind(req.digest_enabled)
    .bind(time)
    .execute(&state.pool)
    .await?;
    me(State(state), Extension(device)).await
}

#[derive(Serialize, sqlx::FromRow)]
pub struct DeviceInfo {
    id: Uuid,
    name: String,
    member_name: String,
    created_at: DateTime<Utc>,
    last_seen_at: DateTime<Utc>,
    #[sqlx(skip)]
    this_device: bool,
}

pub async fn devices(
    State(state): State<SharedState>,
    Extension(device): Extension<Device>,
) -> AppResult<Json<Vec<DeviceInfo>>> {
    let mut rows: Vec<DeviceInfo> = sqlx::query_as(
        "SELECT d.id, d.name, m.name AS member_name, d.created_at, d.last_seen_at
         FROM devices d JOIN members m ON m.id = d.member_id
         WHERE d.revoked_at IS NULL ORDER BY d.created_at",
    )
    .fetch_all(&state.pool)
    .await?;
    for row in &mut rows {
        row.this_device = row.id == device.id;
    }
    Ok(Json(rows))
}

pub async fn revoke_device(
    State(state): State<SharedState>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let mut tx = state.pool.begin().await?;
    sqlx::query("DELETE FROM push_subscriptions WHERE device_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let n =
        sqlx::query("UPDATE devices SET revoked_at = now() WHERE id = $1 AND revoked_at IS NULL")
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
    tx.commit().await?;
    if n == 0 {
        return Err(AppError::NotFound);
    }
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct PushKeys {
    p256dh: String,
    auth: String,
}

#[derive(Deserialize)]
pub struct PushSubscription {
    endpoint: String,
    keys: PushKeys,
}

pub async fn push_subscribe(
    State(state): State<SharedState>,
    Extension(device): Extension<Device>,
    Json(sub): Json<PushSubscription>,
) -> AppResult<Json<serde_json::Value>> {
    if !sub.endpoint.starts_with("https://") {
        return Err(AppError::BadRequest("Invalid push endpoint".into()));
    }
    sqlx::query(
        "INSERT INTO push_subscriptions (endpoint, device_id, p256dh, auth) VALUES ($1, $2, $3, $4)
         ON CONFLICT (endpoint) DO UPDATE SET device_id = $2, p256dh = $3, auth = $4",
    )
    .bind(&sub.endpoint)
    .bind(device.id)
    .bind(&sub.keys.p256dh)
    .bind(&sub.keys.auth)
    .execute(&state.pool)
    .await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct Endpoint {
    endpoint: String,
}

pub async fn push_unsubscribe(
    State(state): State<SharedState>,
    Extension(device): Extension<Device>,
    Json(req): Json<Endpoint>,
) -> AppResult<Json<serde_json::Value>> {
    sqlx::query("DELETE FROM push_subscriptions WHERE endpoint = $1 AND device_id = $2")
        .bind(&req.endpoint)
        .bind(device.id)
        .execute(&state.pool)
        .await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

pub async fn push_test(
    State(state): State<SharedState>,
    Extension(device): Extension<Device>,
) -> AppResult<Json<serde_json::Value>> {
    if state.config.vapid.is_none() {
        return Err(AppError::BadRequest(
            "Push is not configured on the server".into(),
        ));
    }
    let today = state.config.today();
    let notification = digest::build(&state, today).await?.unwrap_or(Notification {
        title: "Arki".into(),
        body: "Nothing due today. Reminders work!".into(),
        url: "/#/chores".into(),
        tag: "arki-test".into(),
    });
    let sent = digest::send_to_device(&state, device.id, &notification).await?;
    Ok(Json(serde_json::json!({ "sent": sent })))
}

#[derive(Serialize, sqlx::FromRow)]
pub struct DueTask {
    title: String,
    due_date: NaiveDate,
    note: String,
}

pub async fn tasks_due(State(state): State<SharedState>) -> AppResult<Json<Vec<DueTask>>> {
    let rows = sqlx::query_as(
        "SELECT title, due_date, note FROM tasks
         WHERE NOT deleted AND done_at IS NULL AND due_date <= $1 ORDER BY due_date, title",
    )
    .bind(state.config.today())
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

#[derive(Serialize, sqlx::FromRow)]
pub struct ListItem {
    name: String,
    section: Option<String>,
    note: String,
}

pub async fn shopping_list(State(state): State<SharedState>) -> AppResult<Json<Vec<ListItem>>> {
    let rows = sqlx::query_as(
        "SELECT i.name, s.name AS section, i.note FROM items i
         LEFT JOIN sections s ON s.id = i.section_id AND NOT s.deleted
         WHERE NOT i.deleted AND i.state = 'need'
         ORDER BY s.pos NULLS LAST, i.name",
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}
