// scraper/episodes.rs
// Parses the season/episode list out of the show play page.
//
// The show play page embeds a JS object literal (not strict JSON):
//
//   window['show_storage'] = {
//       id_show: 21, ..., hash: '81MZ8KRZIbEMAYU8v5LJQQ', expires: 1795793597,
//       seasons: [
//           { title: 'Pilot', index: '0', episode: '1', id_episode: 35691, season: '1' },
//           ...
//       ]
//   };
//
// It contains the full episode list and the credentials needed for
// /api/v1/security/episode-access.

use std::collections::BTreeMap;

use regex::Regex;
use scraper::{Html, Selector};

use crate::config::JS_SHOW_STORAGE;
use crate::types::{Episode, Season};

#[derive(Debug, Clone)]
pub struct ShowStorage {
    pub hash: String,
    pub expires: u64,
    pub seasons: Vec<Season>,
}

/// Parse `show_storage` from raw play-page HTML.
/// Returns None if the object or its credentials are missing.
pub fn parse_show_storage(html: &str) -> Option<ShowStorage> {
    let script = script_containing(html, JS_SHOW_STORAGE)?;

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

    // Object fields are single-quoted and in a fixed order on this site.
    let episode_re = Regex::new(
        r"(?s)\{\s*title:\s*'((?:\\.|[^'\\])*)'\s*,\s*index:\s*'(\d+)'\s*,\s*episode:\s*'(\d+)'\s*,\s*id_episode:\s*(\d+)\s*,\s*season:\s*'(\d+)'\s*\}",
    )
    .ok()?;

    let mut by_season: BTreeMap<u32, Vec<Episode>> = BTreeMap::new();

    for caps in episode_re.captures_iter(&script) {
        let title = unescape_js_string(caps.get(1).map_or("", |m| m.as_str()));
        let number: u32 = caps.get(3)?.as_str().parse().ok()?;
        let id_episode: u64 = caps.get(4)?.as_str().parse().ok()?;
        let season: u32 = caps.get(5)?.as_str().parse().ok()?;

        by_season.entry(season).or_default().push(Episode {
            season,
            number,
            title: (!title.trim().is_empty()).then_some(title),
            id_episode,
            stream_url: None,
        });
    }

    let seasons = by_season
        .into_iter()
        .map(|(number, mut episodes)| {
            episodes.sort_by_key(|e| e.number);
            Season {
                number,
                title: None,
                episodes,
            }
        })
        .collect();

    Some(ShowStorage {
        hash,
        expires,
        seasons,
    })
}

/// Find the text of the <script> that contains `needle`.
fn script_containing(html: &str, needle: &str) -> Option<String> {
    let doc = Html::parse_document(html);
    let sel = Selector::parse("script").ok()?;
    doc.select(&sel)
        .map(|s| s.text().collect::<String>())
        .find(|text| text.contains(needle) && text.contains('{'))
}

/// Undo the JS single-quoted-string escapes we care about.
fn unescape_js_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();

    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }

        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('\\') => out.push('\\'),
            Some('\'') => out.push('\''),
            Some('"') => out.push('"'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }

    out
}

// ---------------------------------------------------------------------------
// Tests — object copied from the live Breaking Bad play page (2026-11-27).
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const PLAY_PAGE: &str = r#"
        <html><body>
        <script>
            window['show_storage'] = {
                id_show: 21,
                type: 'show',
                slug: '0903747-breaking-bad-2008',
                title: 'Breaking Bad',
                year: '2008',
                total_episodes: 62,
                hash: '81MZ8KRZIbEMAYU8v5LJQQ',
                expires: 1795793597,
                seasons: [
                    {
                        title: 'Pilot',
                        index: '0',
                        episode: '1',
                        id_episode: 35691,
                        season: '1'
                    },
                    {
                        title: 'Cat\'s in the Bag...',
                        index: '1',
                        episode: '2',
                        id_episode: 35701,
                        season: '1'
                    },
                    {
                        title: 'Seven Thirty-Seven',
                        index: '7',
                        episode: '1',
                        id_episode: 35596,
                        season: '2'
                    }
                ]
            };
        </script>
        </body></html>
    "#;

    #[test]
    fn parses_credentials_and_groups_seasons() {
        let s = parse_show_storage(PLAY_PAGE).expect("show_storage parsed");
        assert_eq!(s.hash, "81MZ8KRZIbEMAYU8v5LJQQ");
        assert_eq!(s.expires, 1795793597);
        assert_eq!(s.seasons.len(), 2);
        assert_eq!(s.seasons[0].number, 1);
        assert_eq!(s.seasons[0].episodes.len(), 2);
        assert_eq!(s.seasons[0].episodes[0].title.as_deref(), Some("Pilot"));
        assert_eq!(s.seasons[0].episodes[0].id_episode, 35691);
        assert_eq!(
            s.seasons[0].episodes[1].title.as_deref(),
            Some("Cat's in the Bag...")
        );
        assert_eq!(s.seasons[1].episodes[0].number, 1);
    }

    #[test]
    fn missing_object_returns_none() {
        assert!(parse_show_storage("<html><script>var x = {};</script></html>").is_none());
    }
}
