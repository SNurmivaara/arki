pub mod api;
pub mod auth;
pub mod config;
pub mod db;
pub mod digest;
pub mod error;
pub mod model;
pub mod ops;
pub mod push;
pub mod recurrence;
pub mod sync;
pub mod web;

use std::sync::{Arc, Mutex};
use std::time::Instant;

use axum::Router;
use axum::http::{HeaderName, HeaderValue};
use axum::middleware::from_fn_with_state;
use axum::routing::{delete, get, post, put};
use sqlx::PgPool;
use tokio::sync::broadcast;
use tower_http::compression::CompressionLayer;
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::trace::TraceLayer;

pub struct AppState {
    pub pool: PgPool,
    pub config: config::Config,
    /// Latest change seq, fanned out to SSE clients.
    pub changes: broadcast::Sender<i64>,
    pub http: reqwest::Client,
    pub pair_failures: Mutex<Vec<Instant>>,
}

pub type SharedState = Arc<AppState>;

impl AppState {
    pub fn new(pool: PgPool, config: config::Config) -> SharedState {
        let (changes, _) = broadcast::channel(64);
        Arc::new(Self {
            pool,
            config,
            changes,
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(15))
                .build()
                .expect("http client"),
            pair_failures: Mutex::new(Vec::new()),
        })
    }
}

pub fn router(state: SharedState) -> Router {
    let authed = Router::new()
        .route("/api/me", get(api::me))
        .route("/api/me/settings", put(api::update_settings))
        .route("/api/devices", get(api::devices))
        .route("/api/devices/{id}", delete(api::revoke_device))
        .route("/api/pair-codes", post(auth::create_pair_code))
        .route(
            "/api/push/subscription",
            post(api::push_subscribe).delete(api::push_unsubscribe),
        )
        .route("/api/push/test", post(api::push_test))
        .route("/api/sync", get(sync::pull))
        .route("/api/ops", post(ops::post_ops))
        .route("/api/events", get(sync::events))
        .route("/api/tasks/due", get(api::tasks_due))
        .route("/api/list", get(api::shopping_list))
        .route_layer(from_fn_with_state(state.clone(), auth::require_device));

    Router::new()
        .route("/api/health", get(|| async { "ok" }))
        .route("/api/ready", get(api::ready))
        .route("/api/pair", post(auth::pair))
        .merge(authed)
        .route("/manifest.webmanifest", get(web::manifest))
        .fallback(web::static_handler)
        .layer(from_fn_with_state(state.clone(), auth::origin_guard))
        .layer(CompressionLayer::new())
        .layer(SetResponseHeaderLayer::overriding(
            HeaderName::from_static("x-content-type-options"),
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            HeaderName::from_static("x-arki-build"),
            HeaderValue::from_str(&web::BUILD_ID).unwrap_or(HeaderValue::from_static("")),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            HeaderName::from_static("referrer-policy"),
            HeaderValue::from_static("no-referrer"),
        ))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
