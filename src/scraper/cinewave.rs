// scraper/cinewave.rs
// CineWave's 4K server, backed by its HdHub Stremio addon.
//
// Live endpoint (2026-11-27):
//   GET {HDHUB_BASE}/{HDHUB_CONFIG}/stream/{movie|series}/{id}.json
//   id = tt1234567 for movies, tt1234567:season:episode for series
//
// The addon returns signed FSL/R2 links. The `/hax/{32-hex-id}` file id is also
// served by HdHub's public HubCDN bucket, which is unsigned and range-capable:
//   {HDHUB_PUBLIC_BUCKET}/{id}
//
// That gives us real 4K/1080p/720p MKV streams in libmpv instead of the
// lookmovie guest API's 480p cap.

use anyhow::{bail, Context, Result};
use regex::Regex;
use serde_json::Value;
use std::collections::BTreeMap;
use url::Url;

use super::get_json;
use crate::config::{HDHUB_BASE, HDHUB_CONFIG, HDHUB_PUBLIC_BUCKET};
use crate::types::{MediaKind, StreamSource};

/// Resolve the best CineWave/HdHub streams for a movie or one episode.
pub async fn fetch_streams(
    imdb_id: &str,
    kind: MediaKind,
    season: Option<u32>,
    episode: Option<u32>,
) -> Result<Vec<StreamSource>> {
    let imdb_id = imdb_id.trim();
    if !imdb_id.starts_with("tt") {
        bail!("CineWave needs an IMDb id, got {imdb_id:?}");
    }

    let (type_path, id) = match kind {
        MediaKind::Movie => ("movie", imdb_id.to_owned()),
        MediaKind::Show => (
            "series",
            format!("{imdb_id}:{}:{}", season.unwrap_or(1), episode.unwrap_or(1)),
        ),
    };

    let url = format!("{HDHUB_BASE}/{HDHUB_CONFIG}/stream/{type_path}/{id}.json");
    let json = get_json(&url)
        .await
        .with_context(|| format!("CineWave/HdHub lookup for {id}"))?;

    Ok(parse_streams(&json))
}

/// Parse the HdHub response into one playable source per quality.
/// Pure so it can be tested without network access.
pub fn parse_streams(json: &Value) -> Vec<StreamSource> {
    let Some(items) = json.get("streams").and_then(Value::as_array) else {
        return vec![];
    };

    // rank -> (score, source)
    let mut best: BTreeMap<u32, (i32, StreamSource)> = BTreeMap::new();

    for item in items {
        let Some(raw_url) = item.get("url").and_then(Value::as_str) else {
            continue;
        };
        if raw_url.trim().is_empty() {
            continue;
        }

        let name = item.get("name").and_then(Value::as_str).unwrap_or("");
        let desc = item
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("");
        let text = format!("{name} {desc}").to_lowercase();

        if is_rejected(&text) {
            continue;
        }

        let Some(rank) = quality_rank(&text) else {
            continue;
        };

        let Some(url) = public_proxy_url(raw_url) else {
            continue;
        };

        let score = candidate_score(&text, rank);
        let label = quality_label(rank);
        let source = StreamSource { label, url };

        match best.get(&rank) {
            Some((current, _)) if *current >= score => {}
            _ => {
                best.insert(rank, (score, source));
            }
        }
    }

    best.into_values().rev().map(|(_, source)| source).collect()
}

fn is_rejected(text: &str) -> bool {
    const BAD: &[&str] = &[
        "10gbps download only",
        "file not found",
        "castle",
        "hubcdn",
        "pixeldrain",
        "donation",
        "discord",
        "no streams",
        "hls stream",
    ];
    BAD.iter().any(|needle| text.contains(needle))
}

fn quality_rank(text: &str) -> Option<u32> {
    // "4KHDHub" must not be mistaken for a 4K quality label, so use word
    // boundaries. 2160p wins when several labels appear.
    let re = Regex::new(r"\b(2160p|4k|1080p|720p|480p)\b").ok()?;
    let mut rank = 0;
    for caps in re.captures_iter(text) {
        let value = caps.get(1)?.as_str();
        rank = rank.max(match value {
            "2160p" | "4k" => 2160,
            "1080p" => 1080,
            "720p" => 720,
            "480p" => 480,
            _ => 0,
        });
    }
    (rank > 0).then_some(rank)
}

fn quality_label(rank: u32) -> String {
    if rank == 2160 {
        "4K".to_owned()
    } else {
        format!("{rank}p")
    }
}

fn candidate_score(text: &str, rank: u32) -> i32 {
    let mut score = 0;
    let is_dv = text.contains("dv.hdr")
        || text.contains(".dv.")
        || text.contains("dolby vision")
        || text.contains(" dv ");
    let is_h264 = text.contains("h.264") || text.contains("x264");

    if !is_dv {
        score += 20;
    }
    if is_h264 {
        score += if rank <= 1080 { 30 } else { 10 };
    }
    if rank >= 2160 && text.contains("h.265") {
        score += 5;
    }
    score
}

fn public_proxy_url(raw: &str) -> Option<String> {
    if raw.starts_with(HDHUB_PUBLIC_BUCKET) {
        return Some(raw.to_owned());
    }

    let url = Url::parse(raw).ok()?;
    let id = url
        .path_segments()?
        .rev()
        .find(|segment| is_hex32(segment))?;

    Some(format!("{HDHUB_PUBLIC_BUCKET}/{id}"))
}

fn is_hex32(value: &str) -> bool {
    value.len() == 32 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../../tests/fixtures/provider_example_s01e01.json");

    #[test]
    fn picks_4k_and_uses_the_unsigned_hubcdn_url() {
        let json: Value = serde_json::from_str(FIXTURE).unwrap();
        let streams = parse_streams(&json);

        assert_eq!(
            streams.iter().map(|s| s.label.as_str()).collect::<Vec<_>>(),
            vec!["4K", "1080p", "720p"]
        );
        assert!(streams[0].url.starts_with(HDHUB_PUBLIC_BUCKET));
        assert!(streams[0].url.ends_with("22222222222222222222222222222222"));
        assert!(streams[1].url.ends_with("44444444444444444444444444444444"));
        assert!(streams[2].url.ends_with("55555555555555555555555555555555"));
    }

    #[test]
    fn rejects_empty_or_unusable_responses() {
        assert!(parse_streams(&serde_json::json!({"streams": []})).is_empty());
        assert!(parse_streams(&serde_json::json!({})).is_empty());
        assert!(parse_streams(
            &serde_json::json!({"streams": [
                {"name": "Donation needed", "description": "donate", "url": ""},
                {"name": "HLS", "description": "[HLS Stream] Instant", "url": "https://pub-0be00833ff0b4efbae63822bdf570da8.r2.dev/5a9e6cb0caecd6e5075f14547b3eb992"}
            ]})
        )
        .is_empty());
    }

    #[tokio::test]
    #[ignore = "live network test"]
    async fn live_cinewave_returns_4k() {
        let streams = fetch_streams("tt18224594", MediaKind::Show, Some(1), Some(1))
            .await
            .unwrap();
        assert!(!streams.is_empty(), "CineWave returned no streams");
        assert_eq!(streams[0].label, "4K");
        assert!(streams[0].url.starts_with(HDHUB_PUBLIC_BUCKET));
    }
}
