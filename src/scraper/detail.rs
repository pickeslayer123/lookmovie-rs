// scraper/detail.rs
// Fetches the view page for a movie or show, then resolves the play page and
// (for movies) the playable HLS URL. Shows get their season list from the play
// page and resolve each episode's URL lazily when the user clicks it.

use anyhow::Result;
use scraper::{ElementRef, Html, Selector};

use super::episodes::parse_show_storage;
use super::search::parse_year;
use super::stream::{fetch_movie_stream, parse_movie_storage};
use super::{absolute_url, get_text};
use crate::config::{
    ATTR_DETAIL_POSTER, BASE_URL, PATH_PLAY, PATH_VIEW, SEL_DETAIL_GENRES, SEL_DETAIL_PLAY,
    SEL_DETAIL_POSTER, SEL_DETAIL_RATING, SEL_DETAIL_SYNOPSIS, SEL_DETAIL_TITLE, SEL_DETAIL_YEAR,
};
use crate::types::{EpisodeAccess, MediaDetail, MediaKind, MediaStub};

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

pub async fn fetch_detail(slug: &str, kind: MediaKind) -> Result<MediaDetail> {
    let segment = kind.url_segment();
    let url = format!("{BASE_URL}/{segment}/{PATH_VIEW}/{slug}");
    let html = get_text(&url).await?;

    let mut detail = parse_detail(&html, slug, kind)?;

    // The play button points at a separate play page. If the site removed it,
    // keep the metadata and explain why playback is unavailable.
    let Some(play_href) = find_play_href(&html) else {
        detail.stream_note = Some(
            "Play button not found on the detail page; the site markup may have changed.".into(),
        );
        return Ok(detail);
    };

    let play_url = absolute_url(&play_href);
    let play_html = match get_text(&play_url).await {
        Ok(h) => h,
        Err(e) => {
            detail.stream_note = Some(format!("Could not load the play page: {e}"));
            return Ok(detail);
        }
    };

    match kind {
        MediaKind::Movie => {
            let Some(storage) = parse_movie_storage(&play_html) else {
                detail.stream_note =
                    Some("movie_storage credentials not found on the play page.".into());
                return Ok(detail);
            };

            match fetch_movie_stream(&storage).await {
                Ok(streams) if !streams.is_empty() => {
                    detail.stream_url = Some(streams[0].url.clone());
                    detail.streams = streams;
                }
                Ok(_) => {
                    detail.stream_note =
                        Some("The site returned no playable stream for this title.".into());
                }
                Err(e) => {
                    detail.stream_note = Some(format!("Stream lookup failed: {e}"));
                }
            }
        }
        MediaKind::Show => {
            let Some(storage) = parse_show_storage(&play_html) else {
                detail.stream_note =
                    Some("show_storage credentials not found on the play page.".into());
                return Ok(detail);
            };

            detail.seasons = storage.seasons;
            detail.episode_access = Some(EpisodeAccess {
                hash: storage.hash,
                expires: storage.expires,
                play_url: play_url.clone(),
            });

            if detail.seasons.is_empty() {
                detail.stream_note = Some("The show play page contains no episodes.".into());
            }
        }
    }

    Ok(detail)
}

// ---------------------------------------------------------------------------
// Pure metadata parser
// ---------------------------------------------------------------------------

pub fn parse_detail(html: &str, slug: &str, kind: MediaKind) -> Result<MediaDetail> {
    let doc = Html::parse_document(html);

    let title_el = select_first(&doc, SEL_DETAIL_TITLE);
    let raw_title = title_el
        .as_ref()
        .map(|e| normalize_ws(&e.text().collect::<String>()))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| slug.replace('-', " "));

    let year = select_first(&doc, SEL_DETAIL_YEAR)
        .map(|e| e.text().collect::<String>())
        .and_then(|t| parse_year(&t));

    let title = strip_title_year(&raw_title, year);

    let synopsis = select_first(&doc, SEL_DETAIL_SYNOPSIS)
        .map(|e| normalize_ws(&e.text().collect::<String>()))
        .filter(|s| !s.is_empty());

    let poster_url =
        select_first(&doc, SEL_DETAIL_POSTER).and_then(|e| poster_url_from_element(&e));

    let rating = select_first(&doc, SEL_DETAIL_RATING)
        .map(|e| e.text().collect::<String>())
        .and_then(|t| t.trim().parse::<f32>().ok())
        .filter(|r| (0.0..=10.0).contains(r));

    let mut genres = Vec::new();
    if let Ok(sel) = Selector::parse(SEL_DETAIL_GENRES) {
        for el in doc.select(&sel) {
            for part in el.text().collect::<String>().split(',') {
                let part = part.trim();
                if part.is_empty() || parse_year(part).is_some() {
                    continue;
                }
                if !genres.iter().any(|g| g == part) {
                    genres.push(part.to_owned());
                }
            }
        }
    }

    let stub = MediaStub {
        kind,
        title,
        slug: slug.to_owned(),
        poster_url,
        year,
        rating,
    };

    Ok(MediaDetail {
        stub,
        synopsis,
        genres,
        seasons: vec![],
        stream_url: None,
        streams: vec![],
        stream_note: None,
        episode_access: None,
    })
}

/// Find the play-page link on a detail page.
pub fn find_play_href(html: &str) -> Option<String> {
    let doc = Html::parse_document(html);
    let play_fragment = format!("/{PATH_PLAY}/");

    if let Ok(sel) = Selector::parse(SEL_DETAIL_PLAY) {
        if let Some(href) = doc
            .select(&sel)
            .filter_map(|e| e.value().attr("href"))
            .find(|h| h.contains(&play_fragment))
        {
            return Some(href.to_owned());
        }
    }

    // Fallback if the class changes: any href to movies/play or shows/play.
    let pattern = format!(r#"href="(/(?:movies|shows)/{PATH_PLAY}/[^"]+)""#);
    let re = regex::Regex::new(&pattern).ok()?;
    re.captures(html)?.get(1).map(|m| m.as_str().to_owned())
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn select_first<'a>(doc: &'a Html, selector: &str) -> Option<ElementRef<'a>> {
    Selector::parse(selector)
        .ok()
        .and_then(|sel| doc.select(&sel).next())
}

fn poster_url_from_element(el: &ElementRef<'_>) -> Option<String> {
    for attr in [ATTR_DETAIL_POSTER, "data-src", "src"] {
        if let Some(value) = el.value().attr(attr) {
            let value = value.trim();
            if !value.is_empty() && !value.starts_with("data:") {
                return Some(absolute_url(value));
            }
        }
    }

    let style = el.value().attr("style")?;
    let url = extract_css_url(style)?;
    Some(absolute_url(&url))
}

/// Extract the URL from `background-image: url(/images/foo.webp)`.
fn extract_css_url(style: &str) -> Option<String> {
    let start = style.find("url(")? + 4;
    let rest = &style[start..];
    let end = rest.find(')')?;
    let url = rest[..end].trim().trim_matches(['"', '\'']).trim();
    if url.is_empty() {
        None
    } else {
        Some(url.to_owned())
    }
}

fn normalize_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn strip_title_year(title: &str, year: Option<u16>) -> String {
    let mut out = title.trim().to_owned();
    if let Some(y) = year {
        let suffix = y.to_string();
        if let Some(stripped) = out.strip_suffix(&suffix) {
            if stripped.ends_with(char::is_whitespace) {
                out = stripped.trim_end().to_owned();
            }
        }
    }
    if out.is_empty() {
        title.trim().to_owned()
    } else {
        out
    }
}

// ---------------------------------------------------------------------------
// Tests — markup copied from the live site on 2026-11-27.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const MOVIE_DETAIL: &str = r#"
        <div class="watch-heading">
          <h1 class="bd-hd">Dark                                <span>2015</span></h1>
          <div class="movie-rate">
            <div class="rate"><p><span>3.5</span></p><p>IMDB</p></div>
          </div>
        </div>
        <div class="movie-description__header">
          <div class="genres"><span>2015</span><span>, Drama, Thriller</span></div>
        </div>
        <div class="description-wrapper">
          <p class="description ">A disturbed young woman must confront her worst fears.</p>
        </div>
        <p class="movie__poster lozad" data-background-image="/images/p/w500/def241413067a104c8f196a51c120624.webp"></p>
        <a href="/movies/play/1691983123-dark-2015" class="round-button" rel="nofollow">play</a>
    "#;

    const SHOW_DETAIL: &str = r#"
        <div class="watch-heading"><h1 class="bd-hd"> Breaking Bad <span>2008</span></h1></div>
        <div class="movie-description__header">
          <div class="genres"><span>2008</span><span>, Drama, Crime</span></div>
        </div>
        <div class="description-wrapper"><p class="description">Walter White, a chemistry teacher.</p></div>
        <p style="background-image: url(/images/p/w500/512b3d5f0ecfeed95f505bff2e2ce70a.webp);" class="movie__poster"></p>
        <a id="shows-external-player-link" href="/shows/play/1690660631-breaking-bad-2008" class="round-button">play</a>
    "#;

    #[test]
    fn parses_movie_metadata() {
        let d = parse_detail(MOVIE_DETAIL, "2226321-dark-2015", MediaKind::Movie).unwrap();
        assert_eq!(d.stub.title, "Dark");
        assert_eq!(d.stub.year, Some(2015));
        assert_eq!(d.stub.rating, Some(3.5));
        assert_eq!(d.genres, vec!["Drama", "Thriller"]);
        assert_eq!(
            d.stub.poster_url.as_deref(),
            Some("https://www.lookmovie2.to/images/p/w500/def241413067a104c8f196a51c120624.webp")
        );
        assert!(d.synopsis.unwrap().contains("worst fears"));
        assert_eq!(
            find_play_href(MOVIE_DETAIL).as_deref(),
            Some("/movies/play/1691983123-dark-2015")
        );
    }

    #[test]
    fn parses_show_metadata_and_css_poster() {
        let d = parse_detail(SHOW_DETAIL, "0903747-breaking-bad-2008", MediaKind::Show).unwrap();
        assert_eq!(d.stub.title, "Breaking Bad");
        assert_eq!(d.stub.year, Some(2008));
        assert_eq!(d.genres, vec!["Drama", "Crime"]);
        assert_eq!(
            d.stub.poster_url.as_deref(),
            Some("https://www.lookmovie2.to/images/p/w500/512b3d5f0ecfeed95f505bff2e2ce70a.webp")
        );
        assert_eq!(
            find_play_href(SHOW_DETAIL).as_deref(),
            Some("/shows/play/1690660631-breaking-bad-2008")
        );
    }

    #[tokio::test]
    #[ignore = "live network test"]
    async fn live_movie_detail_has_playable_stream() {
        let d = fetch_detail("2226321-dark-2015", MediaKind::Movie)
            .await
            .unwrap();
        assert_eq!(d.stub.title, "Dark");
        assert!(!d.genres.is_empty());
        assert!(!d.streams.is_empty(), "no stream: {:?}", d.stream_note);
        assert_eq!(d.stream_url.as_deref(), Some(d.streams[0].url.as_str()));
        assert!(d.streams[0].url.contains(".m3u8"));
    }

    #[tokio::test]
    #[ignore = "live network test"]
    async fn live_show_detail_has_episodes() {
        let d = fetch_detail("0903747-breaking-bad-2008", MediaKind::Show)
            .await
            .unwrap();
        assert_eq!(d.stub.title, "Breaking Bad");
        assert!(d.episode_access.is_some());
        assert!(
            d.seasons.len() >= 5,
            "expected all seasons, got {}",
            d.seasons.len()
        );
        let first = d.seasons[0]
            .episodes
            .first()
            .expect("season 1 has episodes");
        assert!(first.id_episode > 0);
    }

    #[tokio::test]
    #[ignore = "live network test"]
    async fn live_episode_resolves_to_streams() {
        let d = fetch_detail("0903747-breaking-bad-2008", MediaKind::Show)
            .await
            .unwrap();
        let access = d.episode_access.clone().expect("episode access");
        let first = d.seasons[0]
            .episodes
            .first()
            .expect("season 1 has episodes");

        let streams = crate::scraper::stream::fetch_episode_stream(&access, first.id_episode)
            .await
            .unwrap();
        assert!(!streams.is_empty(), "episode returned no streams");
        assert!(streams[0].url.contains(".m3u8"));
    }
}
