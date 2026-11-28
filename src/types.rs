// types.rs
// Shared data types.  Pure data — no reqwest, no egui, no mpv here.

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Media kind
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MediaKind {
    Movie,
    Show,
}

impl MediaKind {
    /// URL segment used by the site.
    pub fn url_segment(self) -> &'static str {
        match self {
            MediaKind::Movie => "movies",
            MediaKind::Show => "shows",
        }
    }
}

// ---------------------------------------------------------------------------
// Stub — what a search result card carries
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaStub {
    pub kind: MediaKind,
    pub title: String,
    /// URL slug, e.g. "0493430-jackass-number-two-2006"
    pub slug: String,
    /// Absolute poster image URL.
    pub poster_url: Option<String>,
    pub year: Option<u16>,
    pub rating: Option<f32>,
}

// ---------------------------------------------------------------------------
// Stream qualities
// ---------------------------------------------------------------------------

/// One playable quality returned by a server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StreamSource {
    /// Display label, e.g. "4K", "1080p", "720p", "480p".
    pub label: String,
    /// Direct HLS / MP4 / MKV URL.
    pub url: String,
}

/// Video scaling modes exposed in the player, similar to Stremio's aspect menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AspectMode {
    Auto,
    Fit,
    Crop,
    Stretch,
}

impl AspectMode {
    pub const ALL: [AspectMode; 4] = [
        AspectMode::Auto,
        AspectMode::Fit,
        AspectMode::Crop,
        AspectMode::Stretch,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AspectMode::Auto => "Auto",
            AspectMode::Fit => "Fit",
            AspectMode::Crop => "Crop",
            AspectMode::Stretch => "Stretch",
        }
    }

    pub fn tooltip(self) -> &'static str {
        match self {
            AspectMode::Auto => "Automatic fit; switch to Crop to fill the screen.",
            AspectMode::Fit => "Preserve the source aspect ratio (letterbox / pillarbox).",
            AspectMode::Crop => "Fill the screen and crop the overflowing edges.",
            AspectMode::Stretch => "Fill the screen and stretch the picture.",
        }
    }
}

/// Playback sources exposed by the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamServer {
    /// lookmovie2.to security API.
    LookMovie,
    /// CineWave's HdHub backend, including 4K qualities.
    CineWave,
}

impl StreamServer {
    pub fn label(self) -> &'static str {
        match self {
            StreamServer::LookMovie => "LookMovie",
            StreamServer::CineWave => "CineWave 4K",
        }
    }
}

/// What the player is currently showing, including episode context.
#[derive(Debug, Clone)]
pub struct NowPlaying {
    pub title: String,
    pub imdb_id: Option<String>,
    pub kind: MediaKind,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub episode_title: Option<String>,
}

impl NowPlaying {
    pub fn episode_label(&self) -> Option<String> {
        let season = self.season?;
        let episode = self.episode?;
        Some(match self.episode_title.as_deref() {
            Some(title) if !title.is_empty() => {
                format!("S{season:02}E{episode:02}  ·  {title}")
            }
            _ => format!("S{season:02}E{episode:02}"),
        })
    }
}

/// lookmovie slugs start with the title's IMDb numeric id:
/// `0493430-jackass-number-two-2006` -> `tt0493430`.
pub fn imdb_id_from_slug(slug: &str) -> Option<String> {
    let first = slug.split('-').next()?;
    if (7..=10).contains(&first.len()) && first.chars().all(|c| c.is_ascii_digit()) {
        Some(format!("tt{first}"))
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Full detail — loaded on card click
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaDetail {
    pub stub: MediaStub,
    pub synopsis: Option<String>,
    pub genres: Vec<String>,
    /// Only populated for shows.
    pub seasons: Vec<Season>,
    /// Best stream, populated for movies.
    pub stream_url: Option<String>,
    /// All available qualities, highest first.
    pub streams: Vec<StreamSource>,
    /// Human-readable reason the stream is missing, if it is.
    pub stream_note: Option<String>,
    /// Required to resolve an episode's stream lazily when the user clicks it.
    pub episode_access: Option<EpisodeAccess>,
}

// ---------------------------------------------------------------------------
// Show structure
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Season {
    pub number: u32,
    pub title: Option<String>,
    pub episodes: Vec<Episode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Episode {
    pub season: u32,
    pub number: u32,
    pub title: Option<String>,
    /// Site episode id used by /api/v1/security/episode-access.
    pub id_episode: u64,
    /// Stream URL, filled in lazily when the user presses play on the episode.
    pub stream_url: Option<String>,
}

/// Per-playback credentials embedded in the show play page.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EpisodeAccess {
    pub hash: String,
    pub expires: u64,
    pub play_url: String,
}

/// A click on an episode that still needs its stream URL resolved.
#[derive(Debug, Clone)]
pub struct PendingEpisode {
    pub season: u32,
    pub episode: u32,
    pub id_episode: u64,
    pub title: Option<String>,
}

// ---------------------------------------------------------------------------
// App-level async messages sent from worker tasks to the UI thread
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub enum AppMsg {
    /// Search results arrived (replaces current results list)
    SearchResults(Vec<MediaStub>),
    /// Detail page parsed
    DetailLoaded(Box<MediaDetail>),
    /// Poster image bytes ready for texture upload
    PosterReady { slug: String, bytes: Vec<u8> },
    /// Poster fetch failed; clear the in-flight marker.
    PosterFailed { slug: String },
    /// Episode stream qualities resolved; app should transition to the player.
    EpisodeStreamReady { streams: Vec<StreamSource> },
    /// Episode stream lookup failed.
    EpisodeStreamFailed { message: String },
    /// CineWave/HdHub streams resolved for the current title.
    CinewaveStreamsReady {
        request: u64,
        streams: Vec<StreamSource>,
    },
    /// CineWave/HdHub stream lookup failed.
    CinewaveStreamsFailed { request: u64, message: String },
    /// Non-fatal error to show in the UI
    Error(String),
}

// ---------------------------------------------------------------------------
// Player state reported back to the UI
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum PlayerState {
    Idle,
    Loading,
    Playing,
    Paused,
    Ended,
    Error(String),
}
