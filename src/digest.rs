//! The once-a-day morning notification: "3 chores today · 1 overdue".

use std::time::Duration;

use chrono::NaiveDate;
use serde::Serialize;
use uuid::Uuid;

use crate::SharedState;
use crate::push::{self, PushError, Subscription};

#[derive(Debug, Serialize)]
pub struct Notification {
    pub title: String,
    pub body: String,
    pub url: String,
    pub tag: String,
}

pub async fn run(state: SharedState) {
    let mut tick = tokio::time::interval(Duration::from_secs(60));
    loop {
        tick.tick().await;
        if let Err(e) = run_once(&state).await {
            tracing::warn!("digest run failed: {e:#}");
        }
    }
}

pub async fn run_once(state: &SharedState) -> anyhow::Result<()> {
    if state.config.vapid.is_none() {
        return Ok(());
    }
    let now = chrono::Utc::now().with_timezone(&state.config.tz);
    let today = now.date_naive();
    let devices: Vec<Uuid> = sqlx::query_scalar(
        "SELECT d.id FROM devices d
         WHERE d.revoked_at IS NULL AND d.digest_enabled AND d.digest_time <= $1
           AND (d.digest_last_sent IS NULL OR d.digest_last_sent < $2)
           AND EXISTS (SELECT 1 FROM push_subscriptions p WHERE p.device_id = d.id)",
    )
    .bind(now.time())
    .bind(today)
    .fetch_all(&state.pool)
    .await?;
    if devices.is_empty() {
        return Ok(());
    }
    let digest = build(state, today).await?;
    for device in devices {
        sqlx::query("UPDATE devices SET digest_last_sent = $2 WHERE id = $1")
            .bind(device)
            .bind(today)
            .execute(&state.pool)
            .await?;
        if let Some(n) = &digest {
            send_to_device(state, device, n).await?;
        }
    }
    Ok(())
}

/// None when nothing is due, so nobody gets an empty nag.
pub async fn build(state: &SharedState, today: NaiveDate) -> anyhow::Result<Option<Notification>> {
    let due: Vec<(String, NaiveDate)> = sqlx::query_as(
        "SELECT title, due_date FROM tasks
         WHERE NOT deleted AND done_at IS NULL AND due_date <= $1
         ORDER BY due_date, title",
    )
    .bind(today)
    .fetch_all(&state.pool)
    .await?;
    if due.is_empty() {
        return Ok(None);
    }
    let overdue = due.iter().filter(|(_, d)| *d < today).count();
    let mut title = match due.len() {
        1 => "1 chore today".to_string(),
        n => format!("{n} chores today"),
    };
    if overdue > 0 {
        title.push_str(&format!(" · {overdue} overdue"));
    }
    let names: Vec<&str> = due.iter().take(3).map(|(t, _)| t.as_str()).collect();
    let mut body = names.join(", ");
    if due.len() > 3 {
        body.push_str(&format!(" and {} more", due.len() - 3));
    }
    Ok(Some(Notification {
        title,
        body,
        url: "/#/chores".into(),
        tag: "arki-digest".into(),
    }))
}

/// Returns how many subscriptions accepted the message. Dead ones are removed.
pub async fn send_to_device(
    state: &SharedState,
    device: Uuid,
    notification: &Notification,
) -> anyhow::Result<usize> {
    let Some(vapid) = &state.config.vapid else {
        return Ok(0);
    };
    let subs: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT endpoint, p256dh, auth FROM push_subscriptions WHERE device_id = $1",
    )
    .bind(device)
    .fetch_all(&state.pool)
    .await?;
    let payload = serde_json::to_vec(notification)?;
    let mut sent = 0;
    for (endpoint, p256dh, auth) in subs {
        let sub = Subscription {
            endpoint,
            p256dh,
            auth,
        };
        match push::send(&state.http, vapid, &sub, &payload).await {
            Ok(()) => sent += 1,
            Err(PushError::Gone) => {
                sqlx::query("DELETE FROM push_subscriptions WHERE endpoint = $1")
                    .bind(&sub.endpoint)
                    .execute(&state.pool)
                    .await?;
            }
            Err(PushError::Other(e)) => tracing::warn!("push failed: {e:#}"),
        }
    }
    Ok(sent)
}
