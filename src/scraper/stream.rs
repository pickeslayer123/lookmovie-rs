// scraper/stream.rs
// Resolves direct HLS URLs through the site's security API.
//
// Live flow (2026-11-27):
//   movie detail -> /movies/play/{slug} -> movie_storage { id_movie, hash, expires }
//     GET /api/v1/security/movie-access?id_movie=..&hash=..&expires=..
//     -> { success: true, streams: { "1080p": null, "480p": "https://.../index.m3u8" } }
//
//   show detail -> /shows/play/{slug} -> show_storage { hash, expires, seasons[...] }
//     GET /api/v1/security/episode-access?id_episode=..&hash=..&expires=..
//     -> { success: true, streams: { "1080": null, "480": "https://.../index.m3u8" } }

use std::collections::BTreeMap;

use anyhow::{bail, Context, Result};
use regex::Regex;
use scraper::{Html, Selector};
use url::Url;

use super::get_json;
use crate::config::{API_EPISODE_ACCESS, API_MOVIE_ACCESS, BASE_URL, JS_MOVIE_STORAGE};
use crate::types::{EpisodeAccess, StreamSource};

// ---------------------------------------------------------------------------
// Play-page credentials
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct MovieStorage {
    pub id_movie: u64,
    pub hash: String,
    pub expires: u64,
}

/// Parse `movie_storage` from a movie play page.
pub fn parse_movie_storage(html: &str) -> Option<MovieStorage> {
    let script = script_containing(html, JS_MOVIE_STORAGE)?;

    let id_movie: u64 = Regex::new(r"id_movie\s*:\s*(\d+)")
        .ok()?
        .captures(&script)?
        .get(1)?
        .as_str()
        .parse()
        .ok()?;

    let hash = Regex::new(r#"hash\s*:\s*['"]([^'"]+)['"]"#)
        .ok()?
        .captures(&script)?
        .get(1)?
        .as_str()
        .to_owned();

    let expires: u64 = Regex::new(r"expires\s*:\s*(\d+)")
        .ok()?
        .captures(&script)?
        .get(1)?
        .as_str()
        .parse()
        .ok()?;

    Some(MovieStorage {
        id_movie,
        hash,
        expires,
    })
}

// ---------------------------------------------------------------------------
// Security API
// ---------------------------------------------------------------------------

/// Resolve a movie's stream qualities, highest first.
pub async fn fetch_movie_stream(storage: &MovieStorage) -> Result<Vec<StreamSource>> {
    let mut url = Url::parse(&format!("{BASE_URL}{API_MOVIE_ACCESS}"))?;
    url.query_pairs_mut()
        .append_pair("id_movie", &storage.id_movie.to_string())
        .append_pair("hash", &storage.hash)
        .append_pair("expires", &storage.expires.to_string());

    let json = get_json(url.as_str()).await?;
    parse_stream_response(&json)
}

/// Resolve one episode's stream qualities, highest first.
pub async fn fetch_episode_stream(
    access: &EpisodeAccess,
    id_episode: u64,
) -> Result<Vec<StreamSource>> {
    let mut url = Url::parse(&format!("{BASE_URL}{API_EPISODE_ACCESS}"))?;
    url.query_pairs_mut()
        .append_pair("id_episode", &id_episode.to_string())
        .append_pair("hash", &access.hash)
        .append_pair("expires", &access.expires.to_string());

    let json = get_json(url.as_str()).await?;
    parse_stream_response(&json)
}

/// Parse every non-null stream, dedupe by quality and return highest first.
/// Pure so it can be tested without the network.
pub fn parse_stream_response(json: &serde_json::Value) -> Result<Vec<StreamSource>> {
    let success = json
        .get("success")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if !success {
        let message = json
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("the site rejected the stream request");
        bail!("{message}");
    }

    let streams = json
        .get("streams")
        .and_then(|v| v.as_object())
        .context("response has no streams object")?;

    // BTreeMap keeps one URL per numeric quality and sorts ascending.
    let mut by_rank: BTreeMap<u32, StreamSource> = BTreeMap::new();

    for (quality, value) in streams {
        let Some(url) = value.as_str() else { continue };
        if !is_playable_url(url) {
            continue;
        }

        let rank = quality_rank(quality);
        let label = if rank > 0 {
            format!("{rank}p")
        } else {
            quality.trim().to_owned()
        };

        by_rank.insert(
            rank,
            StreamSource {
                label,
                url: url.to_owned(),
            },
        );
    }

    Ok(by_rank.into_values().rev().collect())
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn quality_rank(key: &str) -> u32 {
    key.trim().trim_end_matches(['p', 'P']).parse().unwrap_or(0)
}

fn is_playable_url(url: &str) -> bool {
    url.starts_with("http") && (url.contains(".m3u8") || url.contains(".mp4"))
}

fn script_containing(html: &str, needle: &str) -> Option<String> {
    let doc = Html::parse_document(html);
    let sel = Selector::parse("script").ok()?;
    doc.select(&sel)
        .map(|s| s.text().collect::<String>())
        .find(|text| text.contains(needle) && text.contains('{'))
}

// ---------------------------------------------------------------------------
// Tests — snippets copied from live pages/API responses on 2026-11-27.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const MOVIE_PLAY_PAGE: &str = r#"
        <html><body><script>
        window['movie_storage'] = {
            id_movie: 112116,
            type: 'movie',
            key: 'lookmovie.mv_112116',
            title: 'Dark',
            year: '2015',
            text_tracks: [],
            hash: "j9gzFJcBtbWIbqIzMesdBg",
            expires: 1795793508    };
        </script></body></html>
    "#;

    #[test]
    fn parses_movie_credentials() {
        let s = parse_movie_storage(MOVIE_PLAY_PAGE).expect("movie_storage parsed");
        assert_eq!(s.id_movie, 112116);
        assert_eq!(s.hash, "j9gzFJcBtbWIbqIzMesdBg");
        assert_eq!(s.expires, 1795793508);
    }

    #[test]
    fn keeps_only_playable_streams() {
        let response = json!({
            "success": true,
            "id_movie": 112116,
            "streams": {
                "720p": null,
                "480p": "https://srv325.endoubaria.cyou/aes/0/token/1795858372/storage1/movie.mp4/index.m3u8",
                "1080p": null
            }
        });

        let streams = parse_stream_response(&response).unwrap();
        assert_eq!(streams.len(), 1);
        assert_eq!(streams[0].label, "480p");
        assert!(streams[0].url.contains(".m3u8"));
    }

    #[test]
    fn sorts_qualities_highest_first() {
        let response = json!({
            "success": true,
            "streams": {
                "480": "https://cdn.example/480.m3u8",
                "1080": "https://cdn.example/1080.m3u8",
                "720": "https://cdn.example/720.m3u8"
            }
        });

        let streams = parse_stream_response(&response).unwrap();
        assert_eq!(
            streams.iter().map(|s| s.label.as_str()).collect::<Vec<_>>(),
            vec!["1080p", "720p", "480p"]
        );
        assert_eq!(streams[0].url, "https://cdn.example/1080.m3u8");
    }

    #[test]
    fn rejects_failed_response() {
        let response = json!({"success": false, "message": "expired hash"});
        assert!(parse_stream_response(&response).is_err());
    }
}
