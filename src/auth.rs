//! Device pairing. There are no passwords: a paired device holds a random
//! token in an HttpOnly cookie that renews itself while the app is used.

use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::{Request, State};
use axum::http::header::{ORIGIN, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum_extra::extract::CookieJar;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::{SharedState, db};

pub const COOKIE: &str = "arki_device";
/// 400 days, the most Chrome allows. Renewed on use, so in practice it never lapses.
const COOKIE_MAX_AGE: i64 = 400 * 24 * 3600;
const PAIR_CODE_TTL_MIN: i64 = 30;
/// Unambiguous characters: no 0/O or 1/I. 32 symbols, so `byte % 32` is unbiased.
const CODE_ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const MAX_FAILURES: usize = 20;
const FAILURE_WINDOW: Duration = Duration::from_secs(600);

#[derive(Debug, Clone)]
pub struct Device {
    pub id: Uuid,
    pub member_id: Uuid,
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut buf = [0u8; N];
    getrandom::fill(&mut buf).expect("OS randomness");
    buf
}

pub fn hash(value: &str) -> Vec<u8> {
    Sha256::digest(value.as_bytes()).to_vec()
}

fn new_code() -> String {
    random_bytes::<6>()
        .iter()
        .map(|b| CODE_ALPHABET[usize::from(*b) % 32] as char)
        .collect()
}

pub fn normalize_code(input: &str) -> String {
    input
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

pub fn is_valid_code(code: &str) -> bool {
    code.len() == 6 && code.bytes().all(|b| CODE_ALPHABET.contains(&b))
}

fn cookie_header(token: &str, secure: bool) -> HeaderValue {
    let secure = if secure { "; Secure" } else { "" };
    HeaderValue::from_str(&format!(
        "{COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={COOKIE_MAX_AGE}{secure}"
    ))
    .expect("valid cookie header")
}

/// Rejects cross-origin writes. Pairing and every API write must come from the
/// app's own origin.
pub async fn origin_guard(
    State(state): State<SharedState>,
    headers: HeaderMap,
    req: Request,
    next: Next,
) -> Response {
    let safe = matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    if !safe
        && let Some(origin) = headers.get(ORIGIN).and_then(|o| o.to_str().ok())
        && origin != state.config.public_url
    {
        return AppError::Forbidden.into_response();
    }
    next.run(req).await
}

pub async fn require_device(
    State(state): State<SharedState>,
    jar: CookieJar,
    mut req: Request,
    next: Next,
) -> AppResult<Response> {
    let unauthorized = || AppError::Unauthorized("This device is not paired".into());
    let token = jar
        .get(COOKIE)
        .map(|c| c.value().to_owned())
        .ok_or_else(unauthorized)?;
    let row: Option<(Uuid, Uuid, DateTime<Utc>)> = sqlx::query_as(
        "SELECT id, member_id, last_seen_at FROM devices
         WHERE token_hash = $1 AND revoked_at IS NULL",
    )
    .bind(hash(&token))
    .fetch_optional(&state.pool)
    .await?;
    let (id, member_id, last_seen) = row.ok_or_else(unauthorized)?;
    req.extensions_mut().insert(Device { id, member_id });

    let mut response = next.run(req).await;
    if Utc::now() - last_seen > chrono::Duration::hours(1) {
        sqlx::query("UPDATE devices SET last_seen_at = now() WHERE id = $1")
            .bind(id)
            .execute(&state.pool)
            .await?;
        response.headers_mut().append(
            SET_COOKIE,
            cookie_header(&token, state.config.secure_cookies),
        );
    }
    Ok(response)
}

#[derive(Debug, Serialize)]
pub struct PairCode {
    pub code: String,
    pub url: String,
    pub expires_at: DateTime<Utc>,
    pub qr_svg: String,
}

pub async fn issue_pair_code(
    pool: &PgPool,
    public_url: &str,
    member_id: Uuid,
) -> anyhow::Result<PairCode> {
    let code = new_code();
    let expires_at = Utc::now() + chrono::Duration::minutes(PAIR_CODE_TTL_MIN);
    sqlx::query("INSERT INTO pair_codes (code_hash, member_id, expires_at) VALUES ($1, $2, $3)")
        .bind(hash(&code))
        .bind(member_id)
        .bind(expires_at)
        .execute(pool)
        .await?;
    let url = format!("{public_url}/pair/{code}");
    let qr_svg = qrcode::QrCode::new(url.as_bytes())?
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(220, 220)
        .quiet_zone(true)
        .build();
    Ok(PairCode {
        code,
        url,
        expires_at,
        qr_svg,
    })
}

pub async fn find_or_create_member(pool: &PgPool, name: &str) -> anyhow::Result<Uuid> {
    let name = name.trim();
    anyhow::ensure!(
        !name.is_empty() && name.len() <= 40,
        "member name must be 1-40 characters"
    );
    let mut tx = db::write_tx(pool).await?;
    let existing: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM members WHERE lower(name) = lower($1)")
            .bind(name)
            .fetch_optional(&mut *tx)
            .await?;
    let id = match existing {
        Some(id) => id,
        None => {
            let id = Uuid::now_v7();
            sqlx::query("INSERT INTO members (id, name) VALUES ($1, $2)")
                .bind(id)
                .bind(name)
                .execute(&mut *tx)
                .await?;
            db::notify_change(&mut tx).await?;
            id
        }
    };
    tx.commit().await?;
    Ok(id)
}

#[derive(Deserialize)]
pub struct CreatePairCode {
    member_id: Option<Uuid>,
    new_member_name: Option<String>,
}

pub async fn create_pair_code(
    State(state): State<SharedState>,
    Json(req): Json<CreatePairCode>,
) -> AppResult<Json<PairCode>> {
    let member_id = match (req.member_id, req.new_member_name) {
        (Some(id), _) => {
            let exists: bool =
                sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM members WHERE id = $1)")
                    .bind(id)
                    .fetch_one(&state.pool)
                    .await?;
            if !exists {
                return Err(AppError::NotFound);
            }
            id
        }
        (None, Some(name)) => find_or_create_member(&state.pool, &name)
            .await
            .map_err(|e| AppError::BadRequest(e.to_string()))?,
        (None, None) => {
            return Err(AppError::BadRequest(
                "member_id or new_member_name required".into(),
            ));
        }
    };
    Ok(Json(
        issue_pair_code(&state.pool, &state.config.public_url, member_id).await?,
    ))
}

#[derive(Deserialize)]
pub struct PairRequest {
    code: String,
    device_name: Option<String>,
}

#[derive(Serialize)]
pub struct Paired {
    device_id: Uuid,
    member_id: Uuid,
}

fn too_many_failures(state: &SharedState) -> bool {
    let mut failures = state.pair_failures.lock().expect("lock");
    failures.retain(|t| t.elapsed() < FAILURE_WINDOW);
    failures.len() >= MAX_FAILURES
}

fn record_failure(state: &SharedState) {
    state
        .pair_failures
        .lock()
        .expect("lock")
        .push(Instant::now());
}

pub async fn pair(
    State(state): State<SharedState>,
    Json(req): Json<PairRequest>,
) -> AppResult<Response> {
    if too_many_failures(&state) {
        return Err(AppError::TooManyRequests);
    }
    let code = normalize_code(&req.code);
    let invalid = || AppError::Unauthorized("That code is wrong or has expired".into());
    if !is_valid_code(&code) {
        record_failure(&state);
        return Err(invalid());
    }

    let mut tx = state.pool.begin().await?;
    let member_id: Option<Uuid> = sqlx::query_scalar(
        "UPDATE pair_codes SET used_at = now()
         WHERE code_hash = $1 AND used_at IS NULL AND expires_at > now()
         RETURNING member_id",
    )
    .bind(hash(&code))
    .fetch_optional(&mut *tx)
    .await?;
    let Some(member_id) = member_id else {
        record_failure(&state);
        return Err(invalid());
    };

    let token = URL_SAFE_NO_PAD.encode(random_bytes::<32>());
    let device_id = Uuid::now_v7();
    let name: String = req
        .device_name
        .unwrap_or_default()
        .chars()
        .take(60)
        .collect();
    sqlx::query("INSERT INTO devices (id, member_id, name, token_hash) VALUES ($1, $2, $3, $4)")
        .bind(device_id)
        .bind(member_id)
        .bind(name)
        .bind(hash(&token))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    let mut response = Json(Paired {
        device_id,
        member_id,
    })
    .into_response();
    response.headers_mut().append(
        SET_COOKIE,
        cookie_header(&token, state.config.secure_cookies),
    );
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_use_the_alphabet() {
        for _ in 0..200 {
            assert!(is_valid_code(&new_code()));
        }
    }

    #[test]
    fn normalizes_typed_codes() {
        assert_eq!(normalize_code(" ab3-k9z "), "AB3K9Z");
        assert!(!is_valid_code("AB0K9Z"));
    }
}
