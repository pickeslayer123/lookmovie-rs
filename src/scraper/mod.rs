// scraper/mod.rs
// Shared HTTP client.  One client for the whole app — connection pool is reused.

pub mod cinewave;
pub mod detail;
pub mod episodes;
pub mod search;
pub mod stream;

use anyhow::{Context, Result};
use once_cell::sync::OnceCell;
use reqwest::Client;
use std::time::Duration;

use crate::config::{BASE_URL, REQUEST_TIMEOUT_SECS, USER_AGENT};

static HTTP: OnceCell<Client> = OnceCell::new();

/// Returns the shared reqwest client, initialising it on first call.
pub fn client() -> &'static Client {
    HTTP.get_or_init(|| {
        Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
            .cookie_store(true) // site may require a session cookie
            .https_only(true)
            .build()
            .expect("failed to build HTTP client")
    })
}

/// GET a URL and return the response body as a String.
/// Returns Err on non-2xx status or network failure.
pub async fn get_text(url: &str) -> Result<String> {
    let resp = client()
        .get(url)
        .send()
        .await
        .with_context(|| format!("GET {url}"))?
        .error_for_status()
        .with_context(|| format!("GET {url} returned an error status"))?;
    resp.text()
        .await
        .with_context(|| format!("read body of {url}"))
}

/// GET a URL and parse the response as JSON.
pub async fn get_json(url: &str) -> Result<serde_json::Value> {
    let resp = client()
        .get(url)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await
        .with_context(|| format!("GET {url}"))?
        .error_for_status()
        .with_context(|| format!("GET {url} returned an error status"))?;
    resp.json()
        .await
        .with_context(|| format!("parse JSON from {url}"))
}

/// GET a URL and return raw bytes (for images).
pub async fn get_bytes(url: &str) -> Result<bytes::Bytes> {
    let resp = client()
        .get(url)
        .send()
        .await
        .with_context(|| format!("GET {url}"))?
        .error_for_status()
        .with_context(|| format!("GET {url} returned an error status"))?;
    resp.bytes()
        .await
        .with_context(|| format!("read bytes of {url}"))
}

/// Join a site-relative path with BASE_URL. Absolute URLs are returned as-is.
pub fn absolute_url(path: &str) -> String {
    if path.starts_with("http://") || path.starts_with("https://") {
        path.to_owned()
    } else if let Some(stripped) = path.strip_prefix("//") {
        format!("https://{stripped}")
    } else {
        format!("{BASE_URL}{path}")
    }
}
