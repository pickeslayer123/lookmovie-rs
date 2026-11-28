// app.rs
// Central App struct: owns all state, routes screens, bridges async tasks to the UI.

use std::sync::Arc;
use std::time::Duration;

use egui::Context;
use tokio::{
    runtime::Runtime,
    sync::{mpsc, Semaphore},
};

use crate::cache::PosterCache;
use crate::config::MAX_POSTER_CONCURRENCY;
use crate::player::mpv::MpvPlayer;
use crate::types::{
    imdb_id_from_slug, AppMsg, AspectMode, MediaDetail, MediaKind, MediaStub, NowPlaying,
    PendingEpisode, PlayerState, StreamServer, StreamSource,
};

// ---------------------------------------------------------------------------
// Screen enum
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum Screen {
    Home,
    Search,
    Detail { slug: String, kind: MediaKind },
    Player,
}

// ---------------------------------------------------------------------------
// App-wide mutable state (UI thread only)
// ---------------------------------------------------------------------------

pub struct AppState {
    // Navigation
    pub screen: Screen,
    pub nav_target: Option<Screen>,
    pub detail_origin: Screen,

    // Browse / search
    pub search_query: String,
    pub browse_kind: MediaKind,
    pub active_genre: Option<String>,
    pub page: u32,
    pub results: Vec<MediaStub>,
    pub trigger_search: bool,

    // Detail
    pub detail: Option<Box<MediaDetail>>,
    pub pending_episode: Option<PendingEpisode>,
    pub pending_now_playing: Option<NowPlaying>,
    pub episode_loading: bool,

    // Player
    pub player: Option<MpvPlayer>,
    pub player_state: PlayerState,
    pub now_playing: Option<NowPlaying>,
    pub pending_streams: Vec<StreamSource>, // set before transitioning to Player screen
    pub streams: Vec<StreamSource>,         // qualities of the active server
    pub lookmovie_streams: Vec<StreamSource>,
    pub cinewave_streams: Vec<StreamSource>,
    pub server: StreamServer,
    pub preferred_server: StreamServer,
    pub pending_server: Option<StreamServer>,
    pub cinewave_loading: bool,
    pub current_quality: Option<String>,
    pub aspect: AspectMode,
    pub episodes_open: bool,
    pub player_ui_hidden: bool,
    pub fullscreen: bool,
    pub volume: i64,
    pub scrub: Option<f64>, // seek-bar position while dragging

    // Recently watched
    pub recent: Vec<MediaStub>,

    // Status
    pub loading: bool,
    pub last_error: Option<String>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            screen: Screen::Home,
            nav_target: None,
            detail_origin: Screen::Home,
            search_query: String::new(),
            browse_kind: MediaKind::Movie,
            active_genre: None,
            page: 1,
            results: vec![],
            trigger_search: true, // load initial results on startup
            detail: None,
            pending_episode: None,
            pending_now_playing: None,
            episode_loading: false,
            player: None,
            player_state: PlayerState::Idle,
            now_playing: None,
            pending_streams: vec![],
            streams: vec![],
            lookmovie_streams: vec![],
            cinewave_streams: vec![],
            server: StreamServer::LookMovie,
            preferred_server: StreamServer::LookMovie,
            pending_server: None,
            cinewave_loading: false,
            current_quality: None,
            aspect: AspectMode::Auto,
            episodes_open: false,
            player_ui_hidden: false,
            fullscreen: false,
            volume: 80,
            scrub: None,
            recent: vec![],
            loading: false,
            last_error: None,
        }
    }
}

// ---------------------------------------------------------------------------
// App — the eframe::App implementation
// ---------------------------------------------------------------------------

pub struct App {
    state: AppState,
    cache: PosterCache,
    rt: Arc<Runtime>,
    tx: mpsc::UnboundedSender<AppMsg>,
    rx: mpsc::UnboundedReceiver<AppMsg>,
    parent_hwnd: Option<isize>,
    poster_sem: Arc<Semaphore>,
    /// Dev aid: LMR_START_URL opens a stream immediately on launch.
    start_url: Option<String>,
    cinewave_request: u64,
    player_last_activity: f64,
    player_cursor: Option<(i32, i32)>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, start_url: Option<String>) -> Self {
        crate::ui::theme::apply(&cc.egui_ctx);

        let rt = Arc::new(Runtime::new().expect("tokio runtime"));
        let (tx, rx) = mpsc::unbounded_channel::<AppMsg>();
        let parent_hwnd = parent_hwnd(cc);
        let poster_sem = Arc::new(Semaphore::new(MAX_POSTER_CONCURRENCY));
        let start_url = start_url
            .or_else(|| std::env::var("LMR_START_URL").ok())
            .filter(|s| !s.trim().is_empty());

        let state = AppState {
            recent: crate::history::load(),
            ..AppState::default()
        };

        let mut app = App {
            state,
            cache: PosterCache::new(),
            rt,
            tx,
            rx,
            parent_hwnd,
            poster_sem,
            start_url,
            cinewave_request: 0,
            player_last_activity: 0.0,
            player_cursor: None,
        };
        app.spawn_recent_posters(cc.egui_ctx.clone());
        app
    }

    fn spawn_recent_posters(&mut self, ctx: Context) {
        let items: Vec<(String, String)> = self
            .state
            .recent
            .iter()
            .filter(|s| !self.cache.is_pending(&s.slug) && self.cache.get(&s.slug).is_none())
            .filter_map(|s| {
                s.poster_url
                    .as_ref()
                    .map(|url| (s.slug.clone(), url.clone()))
            })
            .collect();

        for (slug, url) in items {
            self.cache.mark_pending(&slug);
            self.spawn_poster(slug, url, ctx.clone());
        }
    }

    fn remember_watched(&mut self, ctx: &Context) {
        let Some(detail) = self.state.detail.as_ref() else {
            return;
        };
        let stub = detail.stub.clone();

        crate::history::remember(&mut self.state.recent, stub.clone());
        crate::history::save(&self.state.recent);

        if !self.cache.is_pending(&stub.slug) && self.cache.get(&stub.slug).is_none() {
            if let Some(url) = stub.poster_url {
                self.cache.mark_pending(&stub.slug);
                self.spawn_poster(stub.slug.clone(), url, ctx.clone());
            }
        }
    }

    // -----------------------------------------------------------------------
    // Async task launchers
    // -----------------------------------------------------------------------

    fn spawn_search(&self, ctx: Context) {
        let tx = self.tx.clone();
        let query = self.state.search_query.clone();
        let genre = self.state.active_genre.clone();
        let kind = self.state.browse_kind;
        let page = self.state.page;

        self.rt.spawn(async move {
            match crate::scraper::search::fetch_results(&query, genre.as_deref(), kind, page).await
            {
                Ok(results) => {
                    let _ = tx.send(AppMsg::SearchResults(results));
                }
                Err(e) => {
                    let _ = tx.send(AppMsg::Error(e.to_string()));
                }
            }
            ctx.request_repaint();
        });
    }

    fn spawn_detail(&self, slug: String, kind: MediaKind, ctx: Context) {
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            match crate::scraper::detail::fetch_detail(&slug, kind).await {
                Ok(d) => {
                    let _ = tx.send(AppMsg::DetailLoaded(Box::new(d)));
                }
                Err(e) => {
                    let _ = tx.send(AppMsg::Error(e.to_string()));
                }
            }
            ctx.request_repaint();
        });
    }

    fn spawn_poster(&self, slug: String, url: String, ctx: Context) {
        let tx = self.tx.clone();
        let sem = self.poster_sem.clone();
        self.rt.spawn(async move {
            let _permit = match sem.acquire_owned().await {
                Ok(p) => p,
                Err(_) => return,
            };
            match crate::scraper::get_bytes(&url).await {
                Ok(b) => {
                    let _ = tx.send(AppMsg::PosterReady {
                        slug,
                        bytes: b.to_vec(),
                    });
                }
                Err(_) => {
                    let _ = tx.send(AppMsg::PosterFailed { slug });
                }
            }
            ctx.request_repaint();
        });
    }

    fn spawn_episode_stream(
        &self,
        pending: PendingEpisode,
        access: crate::types::EpisodeAccess,
        ctx: Context,
    ) {
        let tx = self.tx.clone();
        tracing::debug!(
            season = pending.season,
            episode = pending.episode,
            id_episode = pending.id_episode,
            "resolving episode stream"
        );
        self.rt.spawn(async move {
            match crate::scraper::stream::fetch_episode_stream(&access, pending.id_episode).await {
                Ok(streams) if !streams.is_empty() => {
                    let _ = tx.send(AppMsg::EpisodeStreamReady { streams });
                }
                Ok(_) => {
                    let _ = tx.send(AppMsg::EpisodeStreamFailed {
                        message: "The site returned no playable stream for that episode.".into(),
                    });
                }
                Err(e) => {
                    let _ = tx.send(AppMsg::EpisodeStreamFailed {
                        message: e.to_string(),
                    });
                }
            }
            ctx.request_repaint();
        });
    }

    fn spawn_cinewave(&mut self, ctx: Context) {
        let Some(now) = self.state.now_playing.clone() else {
            self.state.cinewave_loading = false;
            self.state.last_error = Some("No title is selected for CineWave.".into());
            return;
        };
        let Some(imdb_id) = now.imdb_id.clone() else {
            self.state.cinewave_loading = false;
            self.state.last_error =
                Some("CineWave needs an IMDb id; this title's slug does not contain one.".into());
            return;
        };

        self.cinewave_request = self.cinewave_request.wrapping_add(1);
        let request = self.cinewave_request;
        self.state.cinewave_loading = true;
        self.state.last_error = None;

        let tx = self.tx.clone();
        tracing::debug!(
            imdb_id,
            kind = ?now.kind,
            season = now.season,
            episode = now.episode,
            "fetching CineWave streams"
        );
        self.rt.spawn(async move {
            match crate::scraper::cinewave::fetch_streams(
                &imdb_id,
                now.kind,
                now.season,
                now.episode,
            )
            .await
            {
                Ok(streams) if !streams.is_empty() => {
                    let _ = tx.send(AppMsg::CinewaveStreamsReady { request, streams });
                }
                Ok(_) => {
                    let _ = tx.send(AppMsg::CinewaveStreamsFailed {
                        request,
                        message: "CineWave returned no playable streams for this title.".into(),
                    });
                }
                Err(e) => {
                    let _ = tx.send(AppMsg::CinewaveStreamsFailed {
                        request,
                        message: e.to_string(),
                    });
                }
            }
            ctx.request_repaint();
        });
    }

    fn switch_to_server(&mut self, server: StreamServer) {
        let streams = match server {
            StreamServer::LookMovie => self.state.lookmovie_streams.clone(),
            StreamServer::CineWave => self.state.cinewave_streams.clone(),
        };

        let Some(best) = streams.first().cloned() else {
            self.state.last_error = Some(format!(
                "{} returned no streams for this title.",
                server.label()
            ));
            return;
        };

        self.state.server = server;
        self.state.streams = streams;
        self.state.current_quality = Some(best.label.clone());
        self.state.scrub = None;
        self.state.last_error = None;

        if let Some(player) = &mut self.state.player {
            match player.open_uri(&best.url) {
                Ok(()) => {
                    player.set_aspect_mode(self.state.aspect).ok();
                    self.state.player_state = PlayerState::Loading;
                }
                Err(e) => self.state.player_state = PlayerState::Error(e.to_string()),
            }
        }
    }

    fn service_pending_server(&mut self, ctx: &Context) {
        let Some(target) = self.state.pending_server.take() else {
            return;
        };
        self.state.preferred_server = target;

        match target {
            StreamServer::LookMovie => {
                if self.state.lookmovie_streams.is_empty() {
                    self.state.last_error =
                        Some("LookMovie streams are not available for this title.".into());
                    return;
                }
                self.switch_to_server(StreamServer::LookMovie);
            }
            StreamServer::CineWave => {
                if !self.state.cinewave_streams.is_empty() {
                    self.switch_to_server(StreamServer::CineWave);
                } else {
                    self.spawn_cinewave(ctx.clone());
                }
            }
        }
    }

    fn maybe_auto_cinewave(&mut self) {
        if self.state.preferred_server == StreamServer::CineWave
            && self.state.server != StreamServer::CineWave
            && self.state.pending_server.is_none()
        {
            self.state.pending_server = Some(StreamServer::CineWave);
        }
    }

    // -----------------------------------------------------------------------
    // Message drain — called once per frame
    // -----------------------------------------------------------------------

    fn drain_messages(&mut self, ctx: &Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                AppMsg::SearchResults(results) => {
                    // Kick off poster fetches for newly arrived stubs.
                    for stub in &results {
                        if !self.cache.is_pending(&stub.slug)
                            && self.cache.get(&stub.slug).is_none()
                        {
                            if let Some(url) = &stub.poster_url {
                                self.cache.mark_pending(&stub.slug);
                                self.spawn_poster(stub.slug.clone(), url.clone(), ctx.clone());
                            }
                        }
                    }
                    self.state.results = results;
                    self.state.loading = false;
                    self.state.last_error = None;
                }
                AppMsg::DetailLoaded(detail) => {
                    // Drop a response for a detail page the user already left.
                    let still_wanted = matches!(
                        &self.state.screen,
                        Screen::Detail { slug, .. } if slug == &detail.stub.slug
                    );
                    if !still_wanted {
                        continue;
                    }

                    // Poster for detail page
                    if !self.cache.is_pending(&detail.stub.slug)
                        && self.cache.get(&detail.stub.slug).is_none()
                    {
                        if let Some(url) = &detail.stub.poster_url {
                            self.cache.mark_pending(&detail.stub.slug);
                            self.spawn_poster(detail.stub.slug.clone(), url.clone(), ctx.clone());
                        }
                    }
                    self.state.detail = Some(detail);
                    self.state.loading = false;
                    self.state.last_error = None;
                }
                AppMsg::PosterReady { slug, bytes } => {
                    self.cache.insert_bytes(ctx, &slug, &bytes);
                }
                AppMsg::PosterFailed { slug } => {
                    self.cache.clear_pending(&slug);
                }
                AppMsg::EpisodeStreamReady { streams } => {
                    if !self.state.episode_loading
                        || !matches!(self.state.screen, Screen::Detail { .. } | Screen::Player)
                    {
                        self.state.episode_loading = false;
                        self.state.pending_now_playing = None;
                        continue;
                    }

                    self.state.episode_loading = false;
                    if streams.is_empty() {
                        self.state.last_error =
                            Some("The site returned no playable stream for that episode.".into());
                        self.state.pending_now_playing = None;
                        continue;
                    }

                    self.state.last_error = None;
                    match self.state.screen {
                        Screen::Detail { .. } => {
                            self.state.pending_streams = streams;
                            self.state.nav_target = Some(Screen::Player);
                        }
                        Screen::Player => {
                            let first = streams[0].clone();
                            self.cinewave_request = self.cinewave_request.wrapping_add(1);
                            self.state.lookmovie_streams = streams.clone();
                            self.state.cinewave_streams.clear();
                            self.state.streams = streams;
                            self.state.server = StreamServer::LookMovie;
                            self.state.current_quality = Some(first.label.clone());
                            self.state.scrub = None;
                            self.state.player_state = PlayerState::Loading;

                            if let Some(player) = &mut self.state.player {
                                if let Err(e) = player.open_uri(&first.url) {
                                    self.state.player_state = PlayerState::Error(e.to_string());
                                } else {
                                    player.set_aspect_mode(self.state.aspect).ok();
                                }
                            }
                            if let Some(now) = self.state.pending_now_playing.take() {
                                self.state.now_playing = Some(now);
                            }
                            self.remember_watched(ctx);
                            self.maybe_auto_cinewave();
                        }
                        _ => {}
                    }
                }
                AppMsg::EpisodeStreamFailed { message } => {
                    if !matches!(self.state.screen, Screen::Detail { .. } | Screen::Player) {
                        self.state.episode_loading = false;
                        self.state.pending_now_playing = None;
                        continue;
                    }
                    self.state.episode_loading = false;
                    self.state.pending_now_playing = None;
                    self.state.last_error = Some(message);
                }
                AppMsg::CinewaveStreamsReady { request, streams } => {
                    if request != self.cinewave_request {
                        continue;
                    }
                    self.state.cinewave_loading = false;

                    if streams.is_empty() {
                        self.state.last_error =
                            Some("CineWave 4K returned no playable streams.".into());
                        continue;
                    }

                    self.state.cinewave_streams = streams;
                    self.state.last_error = None;

                    if self.state.preferred_server == StreamServer::CineWave
                        && self.state.screen == Screen::Player
                    {
                        self.switch_to_server(StreamServer::CineWave);
                    }
                }
                AppMsg::CinewaveStreamsFailed { request, message } => {
                    if request != self.cinewave_request {
                        continue;
                    }
                    self.state.cinewave_loading = false;
                    self.state.last_error = Some(format!("CineWave 4K: {message}"));
                }
                AppMsg::Error(e) => {
                    self.state.loading = false;
                    self.state.last_error = Some(e);
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Pending actions
    // -----------------------------------------------------------------------

    fn service_pending_episode(&mut self, ctx: &Context) {
        let Some(pending) = self.state.pending_episode.take() else {
            return;
        };

        let Some(access) = self
            .state
            .detail
            .as_ref()
            .and_then(|d| d.episode_access.clone())
        else {
            self.state.episode_loading = false;
            self.state.last_error =
                Some("Episode credentials are missing; reopen the show detail page.".into());
            return;
        };

        if self.state.pending_now_playing.is_none() {
            if let Some(detail) = self.state.detail.as_ref() {
                self.state.pending_now_playing = Some(NowPlaying {
                    title: detail.stub.title.clone(),
                    imdb_id: imdb_id_from_slug(&detail.stub.slug),
                    kind: MediaKind::Show,
                    season: Some(pending.season),
                    episode: Some(pending.episode),
                    episode_title: pending.title.clone(),
                });
            }
        }

        self.state.episode_loading = true;
        self.state.last_error = None;
        self.spawn_episode_stream(pending, access, ctx.clone());
    }

    // -----------------------------------------------------------------------
    // Navigation
    // -----------------------------------------------------------------------

    fn apply_navigation(&mut self, ctx: &Context) {
        let Some(target) = self.state.nav_target.take() else {
            return;
        };

        // A windowed app again before leaving the player.
        if self.state.fullscreen && !matches!(target, Screen::Player) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            self.state.fullscreen = false;
        }

        // Leaving the detail/player flow cancels any lookup in flight.
        if !matches!(target, Screen::Detail { .. } | Screen::Player) {
            self.state.episode_loading = false;
            self.state.pending_episode = None;
            self.state.pending_now_playing = None;
        }

        // Leaving the player screen always releases the video output.
        if !matches!(target, Screen::Player) {
            if let Some(mut player) = self.state.player.take() {
                player.stop();
            }
            self.cinewave_request = self.cinewave_request.wrapping_add(1);
            if self.state.player_ui_hidden {
                ctx.send_viewport_cmd(egui::ViewportCommand::CursorVisible(true));
            }
            self.state.player_ui_hidden = false;
            self.player_last_activity = 0.0;
            self.player_cursor = None;
            self.state.player_state = PlayerState::Idle;
            self.state.now_playing = None;
            self.state.pending_now_playing = None;
            self.state.streams.clear();
            self.state.lookmovie_streams.clear();
            self.state.cinewave_streams.clear();
            self.state.server = StreamServer::LookMovie;
            self.state.cinewave_loading = false;
            self.state.episodes_open = false;
            self.state.current_quality = None;
            self.state.scrub = None;
        }

        match &target {
            Screen::Home => {
                self.state.detail = None;
                self.state.last_error = None;
                self.state.trigger_search = true;
            }
            Screen::Search => {}
            Screen::Detail { slug, kind } => {
                self.state.loading = true;
                self.state.last_error = None;
                self.state.detail = None;
                self.spawn_detail(slug.clone(), *kind, ctx.clone());
            }
            Screen::Player => {
                if !self.state.pending_streams.is_empty() {
                    let streams = std::mem::take(&mut self.state.pending_streams);
                    let best = streams[0].clone();

                    // Only one video output at a time.
                    if let Some(mut old) = self.state.player.take() {
                        old.stop();
                    }
                    self.cinewave_request = self.cinewave_request.wrapping_add(1);

                    if let Some(now) = self.state.pending_now_playing.take() {
                        self.state.now_playing = Some(now);
                    } else if self.state.now_playing.is_none() {
                        self.state.now_playing = Some(self.fallback_now_playing());
                    }

                    self.state.lookmovie_streams = streams.clone();
                    self.state.cinewave_streams.clear();
                    self.state.server = StreamServer::LookMovie;
                    self.state.cinewave_loading = false;
                    self.state.streams = streams;
                    self.state.current_quality = Some(best.label.clone());
                    self.state.episodes_open = false;
                    self.state.scrub = None;

                    match MpvPlayer::new(self.parent_hwnd) {
                        Ok(mut player) => {
                            if let Err(e) = player.open_uri(&best.url) {
                                player.hide();
                                self.state.player_state = PlayerState::Error(e.to_string());
                            } else {
                                player.set_aspect_mode(self.state.aspect).ok();
                            }
                            player.set_volume(self.state.volume).ok();
                            self.state.player = Some(player);
                        }
                        Err(e) => {
                            self.state.player = None;
                            self.state.player_state = PlayerState::Error(e.to_string());
                        }
                    }

                    self.state.player_ui_hidden = false;
                    self.player_last_activity = ctx.input(|i| i.time);
                    self.player_cursor = None;
                    ctx.send_viewport_cmd(egui::ViewportCommand::CursorVisible(true));

                    self.remember_watched(ctx);
                    self.maybe_auto_cinewave();
                } else {
                    self.state.last_error = Some("No stream was selected for playback.".into());
                }
            }
        }

        self.state.screen = target;
    }

    fn update_player_chrome(&mut self, ctx: &Context) {
        if self.state.screen != Screen::Player {
            if self.state.player_ui_hidden {
                ctx.send_viewport_cmd(egui::ViewportCommand::CursorVisible(true));
                self.state.player_ui_hidden = false;
            }
            return;
        }

        let now = ctx.input(|i| i.time);
        let key_activity = ctx.input(|i| {
            i.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Key { .. }
                        | egui::Event::Text(_)
                        | egui::Event::PointerButton { .. }
                        | egui::Event::PointerMoved(_)
                )
            })
        });

        let cursor = client_cursor_pos(self.parent_hwnd);
        let moved = cursor != self.player_cursor;
        let ppp = ctx.pixels_per_point();
        let window = ctx.screen_rect().size() * ppp;
        let inside = cursor
            .map(|(x, y)| x >= 0 && y >= 0 && (x as f32) < window.x && (y as f32) < window.y)
            .unwrap_or(false);
        let over_chrome = cursor
            .map(|(_, y)| {
                let y = y as f32;
                y < 58.0 * ppp || y > window.y - 142.0 * ppp
            })
            .unwrap_or(false);

        let busy = self.state.episodes_open
            || self.state.last_error.is_some()
            || self.state.cinewave_loading
            || self.state.episode_loading
            || self.state.player.is_none()
            || matches!(
                self.state.player_state,
                PlayerState::Loading | PlayerState::Error(_) | PlayerState::Ended
            );

        if self.state.player_ui_hidden {
            if busy || (moved && inside) || key_activity {
                self.state.player_ui_hidden = false;
                self.player_last_activity = now;
                ctx.send_viewport_cmd(egui::ViewportCommand::CursorVisible(true));
            }
        } else {
            if moved || key_activity {
                self.player_last_activity = now;
            }

            if !busy && !over_chrome && now - self.player_last_activity > 2.5 {
                self.state.player_ui_hidden = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::CursorVisible(false));
            }
        }

        self.player_cursor = cursor;
        ctx.request_repaint_after(Duration::from_millis(100));
    }

    fn fallback_now_playing(&self) -> NowPlaying {
        let Some(detail) = self.state.detail.as_ref() else {
            return NowPlaying {
                title: "Direct stream".into(),
                imdb_id: None,
                kind: MediaKind::Movie,
                season: None,
                episode: None,
                episode_title: None,
            };
        };

        let (season, episode, episode_title) = if detail.stub.kind == MediaKind::Show {
            detail
                .seasons
                .first()
                .and_then(|s| s.episodes.first())
                .map(|ep| (Some(ep.season), Some(ep.number), ep.title.clone()))
                .unwrap_or((None, None, None))
        } else {
            (None, None, None)
        };

        NowPlaying {
            title: detail.stub.title.clone(),
            imdb_id: imdb_id_from_slug(&detail.stub.slug),
            kind: detail.stub.kind,
            season,
            episode,
            episode_title,
        }
    }

    fn poll_player(&mut self, ctx: &Context) {
        if self.state.screen != Screen::Player {
            return;
        }

        let state = self.state.player.as_mut().map(|p| p.state());
        if let Some(state) = state {
            self.state.player_state = state;
        }

        // Keep the control bar and position readout live.
        ctx.request_repaint_after(Duration::from_millis(150));
    }
}

// ---------------------------------------------------------------------------
// eframe::App impl
// ---------------------------------------------------------------------------

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_messages(ctx);

        // Developer aid: jump straight into the player with a known stream URL.
        if let Some(url) = self.start_url.take() {
            self.state.trigger_search = false;
            self.state.pending_streams = vec![StreamSource {
                label: "Direct".into(),
                url,
            }];
            self.state.nav_target = Some(Screen::Player);
        }

        // Trigger a search if requested (initial load, genre change, pagination).
        if self.state.trigger_search {
            self.state.trigger_search = false;
            self.state.loading = true;
            self.state.last_error = None;
            self.spawn_search(ctx.clone());
        }

        self.service_pending_episode(ctx);
        self.update_player_chrome(ctx);

        if self.state.screen == Screen::Player {
            // The player owns the whole viewport: video surface + bottom controls.
            crate::ui::player::show(ctx, &mut self.state);
        } else {
            // Top navigation bar.
            egui::TopBottomPanel::top("top_nav")
                .exact_height(64.0)
                .frame(
                    egui::Frame::none()
                        .fill(crate::ui::theme::SURFACE)
                        .inner_margin(egui::Margin::symmetric(20.0, 0.0)),
                )
                .show(ctx, |ui| {
                    top_nav(ui, &mut self.state);
                });

            // Main content
            egui::CentralPanel::default().show(ctx, |ui| match self.state.screen.clone() {
                Screen::Home => crate::ui::home::show(ui, &mut self.state, &self.cache),
                Screen::Search => crate::ui::search::show(ui, &mut self.state, &self.cache),
                Screen::Detail { .. } => crate::ui::detail::show(ui, &mut self.state, &self.cache),
                Screen::Player => {}
            });
        }

        self.apply_navigation(ctx);
        self.service_pending_server(ctx);
        self.poll_player(ctx);
    }
}

// ---------------------------------------------------------------------------
// Top navigation bar
// ---------------------------------------------------------------------------

fn top_nav(ui: &mut egui::Ui, state: &mut AppState) {
    use egui::{pos2, vec2, Align2, FontId, Layout, Rect};

    ui.horizontal_centered(|ui| {
        // Logo + wordmark, one clickable group.
        let (rect, logo_resp) = ui.allocate_exact_size(vec2(152.0, 32.0), egui::Sense::click());
        let logo_rect =
            Rect::from_center_size(pos2(rect.left() + 15.0, rect.center().y), vec2(28.0, 28.0));
        crate::ui::icons::logo(ui.painter(), logo_rect);
        ui.painter().text(
            pos2(rect.left() + 36.0, rect.center().y),
            Align2::LEFT_CENTER,
            "LOOKMOVIE",
            FontId::proportional(17.0),
            crate::ui::theme::TEXT_PRIMARY,
        );
        if logo_resp.clicked() {
            state.nav_target = Some(Screen::Home);
            state.search_query.clear();
        }

        ui.add_space(28.0);

        let resp = ui.add_sized(
            vec2(360.0, 34.0),
            egui::TextEdit::singleline(&mut state.search_query)
                .hint_text("Search movies & shows")
                .margin(vec2(10.0, 7.0))
                .vertical_align(egui::Align::Center),
        );
        let submitted = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if submitted && !state.search_query.trim().is_empty() {
            state.active_genre = None;
            state.page = 1;
            state.loading = true;
            state.trigger_search = true;
            state.nav_target = Some(Screen::Search);
        }

        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            if matches!(state.screen, Screen::Home | Screen::Search) {
                // Add in reverse for the right-to-left layout.
                for (kind, label) in [(MediaKind::Show, "Shows"), (MediaKind::Movie, "Movies")] {
                    let active = state.browse_kind == kind;
                    if crate::ui::components::nav_pill(ui, label, active).clicked() && !active {
                        state.browse_kind = kind;
                        state.active_genre = None;
                        if state.screen == Screen::Home {
                            state.search_query.clear();
                        }
                        state.page = 1;
                        state.trigger_search = true;
                    }
                    ui.add_space(2.0);
                }
            }
        });
    });

    let rect = ui.max_rect();
    ui.painter().hline(
        rect.x_range(),
        rect.bottom(),
        egui::Stroke::new(1.0_f32, crate::ui::theme::BORDER),
    );
}

// ---------------------------------------------------------------------------
// HWND for embedding libmpv's video output
// ---------------------------------------------------------------------------

/// Current mouse position in the app's client area, in physical pixels.
#[cfg(windows)]
fn client_cursor_pos(hwnd: Option<isize>) -> Option<(i32, i32)> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

    let hwnd = hwnd?;
    let mut point = POINT { x: 0, y: 0 };
    unsafe {
        if GetCursorPos(&mut point) == 0 {
            return None;
        }
        if ScreenToClient(hwnd as _, &mut point) == 0 {
            return None;
        }
    }
    Some((point.x, point.y))
}

#[cfg(not(windows))]
fn client_cursor_pos(_hwnd: Option<isize>) -> Option<(i32, i32)> {
    None
}

fn parent_hwnd(cc: &eframe::CreationContext<'_>) -> Option<isize> {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};

        let handle = cc.window_handle().ok()?;
        match handle.as_raw() {
            RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
            _ => None,
        }
    }
    #[cfg(not(windows))]
    {
        let _ = cc;
        None
    }
}
