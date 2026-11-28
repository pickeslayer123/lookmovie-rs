// scraper/search.rs
// Fetches and parses listing pages: search results, latest releases and genres.
//
// The site renders these pages server-side. Card markup was verified live on
// 2026-11-27; the selectors live in config.rs.

use std::collections::HashSet;

use anyhow::{Context, Result};
use scraper::{Html, Selector};
use url::Url;

use super::{absolute_url, get_text};
use crate::config::{
    ATTR_POSTER_SRC, BASE_URL, PATH_GENRE, PATH_SEARCH, SEL_CARD_HREF, SEL_CARD_POSTER,
    SEL_CARD_RATING, SEL_CARD_TITLE, SEL_CARD_YEAR, SEL_SEARCH_CARD,
};
use crate::types::{MediaKind, MediaStub};

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Fetch and parse a listing page.
///
/// `query`  — user search string (empty = latest releases)
/// `genre`  — optional genre slug from config::GENRES
/// `kind`   — movies or shows
/// `page`   — 1-indexed page number
pub async fn fetch_results(
    query: &str,
    genre: Option<&str>,
    kind: MediaKind,
    page: u32,
) -> Result<Vec<MediaStub>> {
    let segment = kind.url_segment();

    // Confirmed live:
    //   /{segment}                      latest (empty query, no genre)
    //   /{segment}/search?q=...         search
    //   /{segment}/genre/{slug}         genre (path, not query)
    // All three accept ?page=N.
    let mut url = if let Some(g) = genre {
        Url::parse(&format!("{BASE_URL}/{segment}/{PATH_GENRE}/{g}"))?
    } else if !query.trim().is_empty() {
        Url::parse(&format!("{BASE_URL}/{segment}/{PATH_SEARCH}"))?
    } else {
        Url::parse(&format!("{BASE_URL}/{segment}"))?
    };

    {
        let mut q = url.query_pairs_mut();
        if !query.trim().is_empty() {
            q.append_pair("q", query.trim());
        }
        if page > 1 {
            q.append_pair("page", &page.to_string());
        }
    }

    let html = get_text(url.as_str()).await?;
    parse_results(&html, kind).with_context(|| format!("parse listing page {}", url.as_str()))
}

// ---------------------------------------------------------------------------
// Pure parser — takes raw HTML, returns stubs.
// Separated so it can be unit-tested without network.
// ---------------------------------------------------------------------------

pub fn parse_results(html: &str, kind: MediaKind) -> Result<Vec<MediaStub>> {
    let doc = Html::parse_document(html);
    let card_sel = Selector::parse(SEL_SEARCH_CARD)
        .map_err(|e| anyhow::anyhow!("bad SEL_SEARCH_CARD: {e:?}"))?;
    let title_s = Selector::parse(SEL_CARD_TITLE)
        .map_err(|e| anyhow::anyhow!("bad SEL_CARD_TITLE: {e:?}"))?;
    let poster_s = Selector::parse(SEL_CARD_POSTER)
        .map_err(|e| anyhow::anyhow!("bad SEL_CARD_POSTER: {e:?}"))?;
    let href_s =
        Selector::parse(SEL_CARD_HREF).map_err(|e| anyhow::anyhow!("bad SEL_CARD_HREF: {e:?}"))?;
    let year_s =
        Selector::parse(SEL_CARD_YEAR).map_err(|e| anyhow::anyhow!("bad SEL_CARD_YEAR: {e:?}"))?;
    let rating_s = Selector::parse(SEL_CARD_RATING)
        .map_err(|e| anyhow::anyhow!("bad SEL_CARD_RATING: {e:?}"))?;

    let mut results = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for card in doc.select(&card_sel) {
        // --- title ---
        let title = card
            .select(&title_s)
            .next()
            .map(|e| e.text().collect::<String>())
            .or_else(|| {
                // Poster alt text is a reliable fallback.
                card.select(&poster_s)
                    .next()
                    .and_then(|e| e.value().attr("alt"))
                    .map(str::to_owned)
            })
            .map(|t| t.trim().to_owned())
            .unwrap_or_default();

        if title.is_empty() {
            continue;
        }

        // --- detail href ---
        let href = card
            .select(&href_s)
            .filter_map(|e| e.value().attr("href"))
            .find(|h| h.contains("/view/"))
            .or_else(|| {
                card.select(&href_s)
                    .next()
                    .and_then(|e| e.value().attr("href"))
            })
            .map(str::to_owned);

        let Some(href) = href else { continue };
        let slug = slug_from_href(&href);
        if slug.is_empty() || !seen.insert(slug.clone()) {
            continue;
        }

        // --- poster ---
        let poster_url = card
            .select(&poster_s)
            .next()
            .and_then(|e| {
                e.value()
                    .attr(ATTR_POSTER_SRC)
                    .filter(|s| is_usable_image_src(s))
                    .or_else(|| e.value().attr("src").filter(|s| is_usable_image_src(s)))
                    .or_else(|| {
                        e.value()
                            .attr("data-original")
                            .filter(|s| is_usable_image_src(s))
                    })
            })
            .map(absolute_url);

        // --- year ---
        let year = card
            .select(&year_s)
            .next()
            .map(|e| e.text().collect::<String>())
            .and_then(|t| parse_year(&t))
            .or_else(|| extract_year_from_title(&title));

        // --- rating ---
        let rating = card
            .select(&rating_s)
            .next()
            .map(|e| e.text().collect::<String>())
            .and_then(|t| t.trim().parse::<f32>().ok())
            .filter(|r| (0.0..=10.0).contains(r));

        results.push(MediaStub {
            kind,
            title: clean_title(&title),
            slug,
            poster_url,
            year,
            rating,
        });
    }

    Ok(results)
}

// ---------------------------------------------------------------------------
// Helpers (kept pure and independent of the network)
// ---------------------------------------------------------------------------

fn is_usable_image_src(src: &str) -> bool {
    let s = src.trim();
    !s.is_empty() && !s.starts_with("data:")
}

/// Pull the last path segment from an href, ignoring query/fragment.
/// Works for "/movies/view/slug", "/shows/view/slug?season=1&episode=2" and
/// absolute URLs.
pub fn slug_from_href(href: &str) -> String {
    let path = href.split(['?', '#']).next().unwrap_or(href);
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_owned()
}

/// Parse a year from a string like "2006" or "2006-07-14".
pub fn parse_year(text: &str) -> Option<u16> {
    let digits: String = text
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if digits.len() != 4 {
        return None;
    }
    let year: u16 = digits.parse().ok()?;
    (1900..=2100).contains(&year).then_some(year)
}

/// Try to parse "(2021)" at the end of a title string.
fn extract_year_from_title(title: &str) -> Option<u16> {
    let re = regex::Regex::new(r"\((\d{4})\)\s*$").ok()?;
    re.captures(title)?.get(1)?.as_str().parse().ok()
}

/// Strip a trailing "(year)" from the display title.
fn clean_title(title: &str) -> String {
    let re = regex::Regex::new(r"\s*\(\d{4}\)\s*$").unwrap();
    re.replace(title, "").trim().to_owned()
}

// ---------------------------------------------------------------------------
// Tests — HTML snippets copied from the live site on 2026-11-27.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const MOVIE_CARDS: &str = r#"
        <div class="flex-wrap-movielist">
          <div class="movie-item-style-2 movie-item-style-1 tw-relative">
            <div class="hvr-inner">
              <a href="/movies/view/0493430-jackass-number-two-2006"> WATCH NOW <i class="ion-play"></i></a>
            </div>
            <div class="image__placeholder">
              <a href="/movies/view/0493430-jackass-number-two-2006">
                <img class="lozad" src="data:image/png;base64,AAAA"
                     data-src="/images/p/w400/08361a55878727aa215e75d77227a2c2.webp"
                     alt="Jackass Number Two">
                <p class="rate"><i class="ion-android-star"></i><span>7.0</span> /10</p>
                <p class="year">2006</p>
              </a>
            </div>
            <div class="mv-item-infor"><h6><a href="/movies/view/0493430-jackass-number-two-2006">Jackass Number Two</a></h6></div>
          </div>
          <div class="movie-item-style-2 movie-item-style-1 tw-relative">
            <div class="image__placeholder">
              <a href="/movies/view/1600413-jackass-the-lost-tapes-2009">
                <img class="lozad" src="data:image/png;base64,AAAA"
                     data-src="/images/p/w400/85cf06d99d171a8a6e7e6edbefb2b40b.webp"
                     alt="Jackass: The Lost Tapes">
                <p class="rate"><span>6.7</span>/10</p>
                <p class="year">2009</p>
              </a>
            </div>
            <div class="mv-item-infor"><h6><a href="/movies/view/1600413-jackass-the-lost-tapes-2009">Jackass: The Lost Tapes</a></h6></div>
          </div>
        </div>
    "#;

    #[test]
    fn parses_movie_cards() {
        let results = parse_results(MOVIE_CARDS, MediaKind::Movie).unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].title, "Jackass Number Two");
        assert_eq!(results[0].slug, "0493430-jackass-number-two-2006");
        assert_eq!(results[0].year, Some(2006));
        assert_eq!(results[0].rating, Some(7.0));
        assert_eq!(
            results[0].poster_url.as_deref(),
            Some("https://www.lookmovie2.to/images/p/w400/08361a55878727aa215e75d77227a2c2.webp")
        );
        assert_eq!(results[1].rating, Some(6.7));
    }

    const SHOW_EPISODE_CARD: &str = r#"
        <div class="movie-item-style-2 movie-item-style-list episode-item">
          <a href="/shows/view/38992068-awkwafina-the-unlikely-cook-2026?season=1&episode=5&id_episode=472631"></a>
          <img src="data:image/png;base64,AAAA"
               data-src="/images/p/w300/ae8a018eff9fcc01c605f47910374fd6.webp"
               alt="Awkwafina: The Unlikely Cook" class="lozad">
          <div class="mv-item-infor">
            <h6>Awkwafina: The Unlikely Cook</h6>
            <h5>Season 1, Episode 5</h5>
          </div>
        </div>
    "#;

    #[test]
    fn strips_query_from_episode_links_and_dedupes() {
        // The real /shows page repeats the same show for each recent episode.
        let html = format!("{SHOW_EPISODE_CARD}{SHOW_EPISODE_CARD}");
        let results = parse_results(&html, MediaKind::Show).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].slug, "38992068-awkwafina-the-unlikely-cook-2026");
        assert_eq!(results[0].title, "Awkwafina: The Unlikely Cook");
    }

    #[test]
    fn slug_helper_handles_absolute_and_query_urls() {
        assert_eq!(slug_from_href("/movies/view/abc-2020"), "abc-2020");
        assert_eq!(
            slug_from_href("/shows/view/abc-2020?season=2&episode=4"),
            "abc-2020"
        );
        assert_eq!(
            slug_from_href("https://www.lookmovie2.to/movies/view/abc-2020/"),
            "abc-2020"
        );
    }

    #[test]
    fn year_helper_is_bounded() {
        assert_eq!(parse_year("2006-07-14"), Some(2006));
        assert_eq!(parse_year("1050"), None);
        assert_eq!(parse_year("n/a"), None);
    }

    #[tokio::test]
    #[ignore = "live network test"]
    async fn live_search_returns_results() {
        let results = fetch_results("dark", None, MediaKind::Movie, 1)
            .await
            .unwrap();
        assert!(!results.is_empty(), "live search returned no cards");
        assert!(results
            .iter()
            .any(|r| r.title.to_lowercase().contains("dark")));
    }

    #[tokio::test]
    #[ignore = "live network test"]
    async fn live_genre_browse_returns_results() {
        let results = fetch_results("", Some("action"), MediaKind::Movie, 1)
            .await
            .unwrap();
        assert!(results.len() >= 10, "genre page returned too few cards");
    }
}
