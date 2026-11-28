// config.rs
// Every site-dependent value lives here.
//
// PROVENANCE: all values below were read from the live lookmovie2.to pages on
// 2026-11-27. They are not guesses. If the site changes its markup, fix the
// selector here and leave the rest of the app alone.
//
// Flow discovered on the live site:
//   1. Listing/search pages are server-rendered HTML with `.movie-item-style-2` cards.
//   2. A detail page contains a play button link: /movies/play/{slug} or /shows/play/{slug}.
//   3. The play page embeds `movie_storage` or `show_storage` with a short-lived
//      per-playback `hash` + `expires` pair.
//   4. GET /api/v1/security/movie-access   (movies)
//      GET /api/v1/security/episode-access (show episodes)
//      returns `streams` with direct HLS (.m3u8) URLs. These play in libmpv.
//
// There is no m3u8 URL in the detail-page HTML; the two-step API is required.

/// Base URL. Adjust if the domain migrates.
pub const BASE_URL: &str = "https://www.lookmovie2.to";

/// User-agent sent with every request.
pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) \
     AppleWebKit/537.36 (KHTML, like Gecko) \
     Chrome/124.0.0.0 Safari/537.36";

/// HTTP request timeout in seconds.
pub const REQUEST_TIMEOUT_SECS: u64 = 25;

/// Maximum concurrent poster image fetches.
pub const MAX_POSTER_CONCURRENCY: usize = 6;

// ---------------------------------------------------------------------------
// Search / browse card selectors
// Source: GET {BASE_URL}/movies, /shows, /movies/search?q=, /shows/search?q=,
//         /movies/genre/{slug}, /shows/genre/{slug}
//
// Real card (2026-11-27):
//   <div class="movie-item-style-2 movie-item-style-1 tw-relative">
//     <div class="image__placeholder">
//       <a href="/movies/view/0493430-jackass-number-two-2006">
//         <img class="lozad" src="data:..." data-src="/images/p/w400/....webp">
//         <p class="rate"><span>7.0</span>/10</p>
//         <p class="year">2006</p>
//       </a>
//     </div>
//     <div class="mv-item-infor"><h6><a href="...">Jackass Number Two</a></h6></div>
//   </div>
// ---------------------------------------------------------------------------

/// Each result card wrapper.
pub const SEL_SEARCH_CARD: &str = ".movie-item-style-2";

/// Title text inside a card.
pub const SEL_CARD_TITLE: &str = ".mv-item-infor h6 a";

/// Poster <img> inside a card.
pub const SEL_CARD_POSTER: &str = "img";

/// Attribute on the poster element that holds the real image URL.
/// The site uses a base64 data URI in `src` and lazy-loads `data-src`.
pub const ATTR_POSTER_SRC: &str = "data-src";

/// <a> inside the card that carries the detail-page href.
pub const SEL_CARD_HREF: &str = "a";

/// Release year text inside a card.
pub const SEL_CARD_YEAR: &str = "p.year";

/// Rating text inside a card (`<p class="rate"><span>7.0</span>`).
pub const SEL_CARD_RATING: &str = "p.rate span";

// ---------------------------------------------------------------------------
// Listing path layout (confirmed live)
// ---------------------------------------------------------------------------

/// GET /{segment}/{PATH_VIEW}/{slug}
pub const PATH_VIEW: &str = "view";
/// GET /{segment}/{PATH_PLAY}/{slug}
pub const PATH_PLAY: &str = "play";
/// GET /{segment}/{PATH_SEARCH}?q={query}&page={page}
pub const PATH_SEARCH: &str = "search";
/// GET /{segment}/{PATH_GENRE}/{slug}?page={page}
/// The genre is a path segment, NOT a query parameter.
pub const PATH_GENRE: &str = "genre";

// ---------------------------------------------------------------------------
// Detail page selectors
// Source: GET {BASE_URL}/movies/view/{slug} and /shows/view/{slug}
//
// Real title:  <h1 class="bd-hd">Dark <span>2015</span></h1>
// Real year:   <div class="genres"><span>2015</span><span>, Drama, Thriller</span></div>
// Real poster: <p class="movie__poster lozad" data-background-image="/images/...">
//              or <p style="background-image: url(/images/...)" class="movie__poster">
// Real stream: <a href="/movies/play/1691983123-dark-2015" class="round-button">
// ---------------------------------------------------------------------------

/// Title heading on the detail page. The year is stripped from the text.
pub const SEL_DETAIL_TITLE: &str = ".watch-heading h1.bd-hd";

/// Synopsis / description text block.
pub const SEL_DETAIL_SYNOPSIS: &str = ".description-wrapper p.description";

/// Year element. The first `<span>` inside `.genres` is the year on both
/// movie and show detail pages.
pub const SEL_DETAIL_YEAR: &str = ".movie-description__header .genres span";

/// Full-size poster element. It is a background-image div, not an <img>.
pub const SEL_DETAIL_POSTER: &str = ".movie__poster";

/// Attribute that holds the poster URL when present.
pub const ATTR_DETAIL_POSTER: &str = "data-background-image";

/// IMDB score element.
pub const SEL_DETAIL_RATING: &str = ".movie-rate .rate p span";

/// Genre list. First span is the year; the second span is ", Drama, Thriller".
pub const SEL_DETAIL_GENRES: &str = ".movie-description__header .genres span";

/// Play button link on the detail page.
pub const SEL_DETAIL_PLAY: &str = "a.round-button";

// ---------------------------------------------------------------------------
// Playback page + security API
// Source: GET {BASE_URL}/movies/play/{slug} and /shows/play/{slug}
//
// Movie play page:
//   window['movie_storage'] = {
//       id_movie: 112116, ..., hash: "j9gzFJcBtbWIbqIzMesdBg", expires: 1795793508
//   };
//
// Show play page:
//   window['show_storage'] = {
//       id_show: 21, ..., hash: '81MZ8KRZIbEMAYU8v5LJQQ', expires: 1795793597,
//       seasons: [ { title: 'Pilot', index: '0', episode: '1',
//                    id_episode: 35691, season: '1' }, ... ]
//   };
// ---------------------------------------------------------------------------

/// Inline JS object on a movie play page.
pub const JS_MOVIE_STORAGE: &str = "movie_storage";

/// Inline JS object on a show play page.
pub const JS_SHOW_STORAGE: &str = "show_storage";

/// Security API that returns the HLS URL for a movie.
pub const API_MOVIE_ACCESS: &str = "/api/v1/security/movie-access";

/// Security API that returns the HLS URL for one episode.
pub const API_EPISODE_ACCESS: &str = "/api/v1/security/episode-access";

// ---------------------------------------------------------------------------
// CineWave 4K streams (HdHub addon backend)
//
// CineWave's HdHub player calls a Stremio-compatible addon. The config segment
// below is the base64 JSON used by the live CineWave player on 2026-11-27:
//   {"torbox":"unset","qualities":"2160p,1080p,720p","sort":"desc"}
//
// The addon returns signed R2 URLs for FSL files. Their `/hax/{id}` file ids
// are also served by HdHub's public HubCDN bucket without a signature, which is
// what makes direct 4K playback possible in libmpv.
// ---------------------------------------------------------------------------

pub const HDHUB_BASE: &str = "https://hdhub.thevolecitor.qzz.io";

pub const HDHUB_CONFIG: &str =
    "eyJ0b3Jib3giOiJ1bnNldCIsInF1YWxpdGllcyI6IjIxNjBwLDEwODBwLDcyMHAiLCJzb3J0IjoiZGVzYyJ9";

pub const HDHUB_PUBLIC_BUCKET: &str = "https://pub-0be00833ff0b4efbae63822bdf570da8.r2.dev";

// ---------------------------------------------------------------------------
// Genre list (confirmed from the site's /movies/genres page, 2026-11-27)
// ---------------------------------------------------------------------------

/// (display label, genre slug used in /{segment}/genre/{slug})
pub const GENRES: &[(&str, &str)] = &[
    ("Action", "action"),
    ("Adventure", "adventure"),
    ("Animation", "animation"),
    ("Comedy", "comedy"),
    ("Crime", "crime"),
    ("Documentary", "documentary"),
    ("Drama", "drama"),
    ("Family", "family"),
    ("Fantasy", "fantasy"),
    ("History", "history"),
    ("Horror", "horror"),
    ("Music", "music"),
    ("Mystery", "mystery"),
    ("Romance", "romance"),
    ("Sci-Fi", "science-fiction"),
    ("Thriller", "thriller"),
    ("War", "war"),
    ("Western", "western"),
];
