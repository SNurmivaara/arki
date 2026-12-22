//! Serves the Svelte build embedded in the binary, plus the web app manifest.

use std::collections::HashMap;
use std::sync::LazyLock;

use axum::extract::Query;
use axum::http::{StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;
use serde_json::json;

use crate::auth::{is_valid_code, normalize_code};

#[derive(RustEmbed)]
#[folder = "web/dist/"]
#[allow_missing = true]
struct Assets;

/// Names the embedded frontend build (written by web/vite.config.ts). Every
/// response carries it, so an open page notices a new release and updates.
/// Empty when the frontend wasn't built.
pub static BUILD_ID: LazyLock<String> = LazyLock::new(|| {
    Assets::get("build.txt")
        .map(|f| String::from_utf8_lossy(&f.data).trim().to_owned())
        .unwrap_or_default()
});

const MANIFEST_LINK: &str = r#"<link rel="manifest" href="/manifest.webmanifest">"#;

/// Each invite gets its own manifest whose start_url is the invite. iOS keeps a
/// home-screen app's cookies separate from Safari's, so the installed app must
/// redeem the code itself.
pub async fn manifest(Query(q): Query<HashMap<String, String>>) -> Response {
    let start_url = match q.get("pair").map(|c| normalize_code(c)) {
        Some(code) if is_valid_code(&code) => format!("/pair/{code}"),
        _ => "/".to_string(),
    };
    let body = json!({
        "id": "/",
        "name": "Arki",
        "short_name": "Arki",
        "description": "Household chores, shopping list and pantry",
        "start_url": start_url,
        "scope": "/",
        "display": "standalone",
        "orientation": "portrait",
        "background_color": "#f5f2ea",
        "theme_color": "#f5f2ea",
        "icons": [
            { "src": "/icons/icon-192.png", "sizes": "192x192", "type": "image/png" },
            { "src": "/icons/icon-512.png", "sizes": "512x512", "type": "image/png" },
            { "src": "/icons/icon-maskable-512.png", "sizes": "512x512", "type": "image/png", "purpose": "maskable" }
        ]
    });
    (
        [
            (header::CONTENT_TYPE, "application/manifest+json"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        body.to_string(),
    )
        .into_response()
}

pub async fn static_handler(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    // A page from an older release may ask for assets this one no longer has:
    // answering with index.html would hand it HTML as a script.
    if path.starts_with("api/") || (path.starts_with("assets/") && Assets::get(path).is_none()) {
        return (
            StatusCode::NOT_FOUND,
            axum::Json(json!({ "error": "Not found" })),
        )
            .into_response();
    }
    if !path.is_empty()
        && let Some(file) = Assets::get(path)
    {
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        let cache = if path.starts_with("assets/") {
            "public, max-age=31536000, immutable"
        } else if path == "sw.js" || path == "build.txt" || path.ends_with(".webmanifest") {
            "no-cache"
        } else {
            "public, max-age=86400"
        };
        return (
            [
                (header::CONTENT_TYPE, mime.as_ref().to_string()),
                (header::CACHE_CONTROL, cache.to_string()),
            ],
            file.data.into_owned(),
        )
            .into_response();
    }
    index(path)
}

fn index(path: &str) -> Response {
    let Some(file) = Assets::get("index.html") else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "Frontend not built. Run `npm run build` in web/.",
        )
            .into_response();
    };
    let mut html = String::from_utf8_lossy(&file.data).into_owned();
    if let Some(code) = path.strip_prefix("pair/").map(normalize_code)
        && is_valid_code(&code)
    {
        html = html.replace(
            MANIFEST_LINK,
            &format!(r#"<link rel="manifest" href="/manifest.webmanifest?pair={code}">"#),
        );
    }
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        html,
    )
        .into_response()
}
