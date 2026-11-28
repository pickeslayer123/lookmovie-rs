// ui/player.rs
// Player screen. The native libmpv child lives only inside the central video
// panel; the top bar, episode side panel and bottom controls are real egui
// panels outside it, so nothing can be covered by the video surface.

use egui::{vec2, Align, Context, Layout, RichText, Ui};

use super::components::{
    error_banner, loading_spinner, nav_pill, quality_chip, seek_bar, volume_bar,
};
use super::icons;
use super::theme;
use crate::app::{AppState, Screen};
use crate::types::{
    imdb_id_from_slug, AspectMode, MediaKind, NowPlaying, PendingEpisode, PlayerState,
    StreamServer, StreamSource,
};

const TOP_H: f32 = 58.0;
const BOTTOM_H: f32 = 142.0;
const SIDE_W: f32 = 320.0;

pub fn show(ctx: &Context, state: &mut AppState) {
    keyboard_shortcuts(ctx, state);

    let chrome_visible = !state.player_ui_hidden;

    // Player notice (CineWave failures, stream errors, etc.).
    if chrome_visible {
        if let Some(message) = state.last_error.clone() {
            egui::TopBottomPanel::top("player_notice")
                .exact_height(36.0)
                .frame(
                    egui::Frame::none()
                        .fill(theme::ACCENT_SOFT)
                        .inner_margin(egui::Margin::symmetric(18.0, 4.0)),
                )
                .show(ctx, |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.colored_label(theme::TEXT_PRIMARY, format!("⚠  {message}"));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("Dismiss").clicked() {
                                state.last_error = None;
                            }
                        });
                    });
                });
        }
    }

    // Top bar: back, title/episode, server picker, episode changer.
    if chrome_visible {
        egui::TopBottomPanel::top("player_top")
            .exact_height(TOP_H)
            .frame(
                egui::Frame::none()
                    .fill(theme::SURFACE)
                    .inner_margin(egui::Margin::symmetric(16.0, 0.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    if icons::round_button(ui, 34.0, "Back", false, icons::paint_back).clicked() {
                        stop_and_home(state);
                        return;
                    }

                    ui.add_space(6.0);

                    let title = state
                        .now_playing
                        .as_ref()
                        .map(|n| n.title.clone())
                        .unwrap_or_else(|| "Now playing".to_owned());

                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(truncate(&title, 48))
                                .size(15.0)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        let subtitle = episode_subtitle(state);
                        if let Some(subtitle) = subtitle {
                            ui.label(RichText::new(subtitle).size(11.0).color(theme::TEXT_MUTED));
                        }
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let show_episodes = state
                            .detail
                            .as_ref()
                            .map(|d| d.stub.kind == MediaKind::Show && !d.seasons.is_empty())
                            .unwrap_or(false);

                        if show_episodes {
                            if nav_pill(ui, "Episodes", state.episodes_open).clicked() {
                                state.episodes_open = !state.episodes_open;
                            }
                            if icons::round_button(ui, 28.0, "Next episode", false, |p, r, c| {
                                icons::paint_chevron(p, r, c, true);
                            })
                            .clicked()
                            {
                                step_episode(state, 1);
                            }
                            if icons::round_button(
                                ui,
                                28.0,
                                "Previous episode",
                                false,
                                |p, r, c| {
                                    icons::paint_chevron(p, r, c, false);
                                },
                            )
                            .clicked()
                            {
                                step_episode(state, -1);
                            }
                            ui.add_space(6.0);
                        }

                        server_chip(ui, state, StreamServer::CineWave);
                        server_chip(ui, state, StreamServer::LookMovie);

                        if state.cinewave_loading {
                            loading_spinner(ui);
                            ui.label(
                                RichText::new("Fetching 4K…")
                                    .size(10.0)
                                    .color(theme::TEXT_MUTED),
                            );
                        }
                    });
                });

                let rect = ui.max_rect();
                ui.painter().hline(
                    rect.x_range(),
                    rect.bottom(),
                    egui::Stroke::new(1.0_f32, theme::BORDER),
                );
            });
    }

    // Bottom controls.
    if chrome_visible {
        egui::TopBottomPanel::bottom("player_controls")
            .exact_height(BOTTOM_H)
            .frame(
                egui::Frame::none()
                    .fill(theme::SURFACE)
                    .inner_margin(egui::Margin::symmetric(18.0, 10.0)),
            )
            .show(ctx, |ui| controls(ui, state));
    }

    // Episode changer side panel. It reserves its own space, so the native
    // video child never covers it.
    if chrome_visible && state.episodes_open && show_episodes(state) {
        egui::SidePanel::right("player_episodes")
            .exact_width(SIDE_W)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(theme::BG)
                    .inner_margin(egui::Margin::symmetric(14.0, 12.0)),
            )
            .show(ctx, |ui| episode_panel(ui, state));
    }

    // Video surface.
    egui::CentralPanel::default()
        .frame(egui::Frame::none().fill(egui::Color32::BLACK))
        .show(ctx, |ui| {
            if let PlayerState::Error(message) = &state.player_state {
                if let Some(player) = &mut state.player {
                    player.hide();
                }
                ui.add_space(32.0);
                ui.horizontal(|ui| {
                    ui.add_space(32.0);
                    ui.vertical(|ui| {
                        error_banner(ui, message);
                        ui.add_space(10.0);
                        ui.colored_label(
                            theme::TEXT_MUTED,
                            "Put libmpv-2.dll (or mpv-2.dll) next to lookmovie-rs.exe, \
                             add its folder to PATH, or set LMR_MPV_DLL to its full path.",
                        );
                    });
                });
                return;
            }

            if state.player.is_none() {
                ui.centered_and_justified(|ui| {
                    loading_spinner(ui);
                });
                return;
            }

            let (rect, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
            ui.painter().rect_filled(rect, 0.0, egui::Color32::BLACK);

            if let Some(player) = &mut state.player {
                let ppp = ui.ctx().pixels_per_point();
                player.set_video_rect(
                    (rect.min.x * ppp).round() as i32,
                    (rect.min.y * ppp).round() as i32,
                    (rect.width() * ppp).round() as i32,
                    (rect.height() * ppp).round() as i32,
                );
            }
        });

    ctx.request_repaint_after(std::time::Duration::from_millis(150));
}

// ---------------------------------------------------------------------------
// Keyboard
// ---------------------------------------------------------------------------

fn keyboard_shortcuts(ctx: &Context, state: &mut AppState) {
    let space = ctx.input(|i| i.key_pressed(egui::Key::Space));
    let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let fs_key = ctx.input(|i| i.key_pressed(egui::Key::F) || i.key_pressed(egui::Key::F11));
    let right = ctx.input(|i| i.key_pressed(egui::Key::ArrowRight));
    let left = ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft));

    if fs_key {
        set_fullscreen(ctx, state, !state.fullscreen);
    }
    if escape {
        if state.fullscreen {
            set_fullscreen(ctx, state, false);
        } else if state.episodes_open {
            state.episodes_open = false;
        } else {
            stop_and_home(state);
            return;
        }
    }
    if space {
        toggle_play(state);
    }
    if left || right {
        seek_relative(state, if right { 5.0 } else { -5.0 });
    }
}

// ---------------------------------------------------------------------------
// Controls
// ---------------------------------------------------------------------------

fn controls(ui: &mut Ui, state: &mut AppState) {
    let (pos, dur) = state
        .player
        .as_ref()
        .map(|p| (p.position().unwrap_or(0.0), p.duration().unwrap_or(0.0)))
        .unwrap_or((0.0, 0.0));

    let shown = state.scrub.unwrap_or(pos) as f32;
    let max = dur.max(1.0) as f32;

    // Row 1: time and seek bar.
    ui.horizontal(|ui| {
        ui.add_space(2.0);
        ui.label(
            RichText::new(format_time(pos))
                .size(11.0)
                .monospace()
                .color(theme::TEXT_SECONDARY),
        );
        let width = (ui.available_width() - 100.0).max(120.0);
        let (resp, new_value) = seek_bar(ui, shown, max, width);

        if resp.dragged() {
            if let Some(value) = new_value {
                state.scrub = Some(value as f64);
            }
        }
        if resp.drag_stopped() {
            if let Some(value) = state.scrub.take() {
                if let Some(player) = &mut state.player {
                    player.seek(value).ok();
                }
            }
        } else if resp.clicked() {
            if let Some(value) = new_value {
                state.scrub = None;
                if let Some(player) = &mut state.player {
                    player.seek(value as f64).ok();
                }
            }
        }

        ui.label(
            RichText::new(format_time(dur))
                .size(11.0)
                .monospace()
                .color(theme::TEXT_MUTED),
        );
    });

    ui.add_space(4.0);

    // Row 2: transport, volume, quality, fullscreen.
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.add_space(2.0);
        if icons::round_button(ui, 38.0, "Back 5 seconds", false, |p, r, c| {
            icons::paint_skip(p, r, c, false);
        })
        .clicked()
        {
            seek_relative(state, -5.0);
        }

        let playing = matches!(
            state.player_state,
            PlayerState::Playing | PlayerState::Paused
        );
        let label = if playing { "Pause" } else { "Play" };
        if icons::primary_button(ui, 46.0, label, |p, r, c| {
            if playing {
                icons::paint_pause(p, r, c);
            } else {
                icons::paint_play(p, r, c);
            }
        })
        .clicked()
        {
            toggle_play(state);
        }

        if icons::round_button(ui, 38.0, "Forward 5 seconds", false, |p, r, c| {
            icons::paint_skip(p, r, c, true);
        })
        .clicked()
        {
            seek_relative(state, 5.0);
        }

        ui.add_space(10.0);

        // Volume.
        let (icon_rect, _) = ui.allocate_exact_size(vec2(26.0, 26.0), egui::Sense::hover());
        icons::paint_volume(ui.painter(), icon_rect, theme::TEXT_SECONDARY);
        if let Some(volume) = volume_bar(ui, state.volume as f32, 72.0) {
            state.volume = volume.round() as i64;
            if let Some(player) = &mut state.player {
                player.set_volume(state.volume).ok();
            }
        }

        ui.add_space(8.0);

        // Quality chips (never a popup, so the native video cannot cover them).
        if !state.streams.is_empty() {
            let streams = state.streams.clone();
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                for source in &streams {
                    let active = state.current_quality.as_deref() == Some(source.label.as_str());
                    if quality_chip(ui, &source.label, active).clicked() && !active {
                        switch_quality(state, source);
                    }
                }
            });
        } else {
            ui.label(
                RichText::new("No streams")
                    .size(11.0)
                    .color(theme::TEXT_MUTED),
            );
        }

        // Push fullscreen to the right edge.
        let remaining = ui.available_width();
        if remaining > 44.0 {
            ui.add_space(remaining - 40.0);
        }
        if icons::round_button(ui, 32.0, "Fullscreen (F)", state.fullscreen, |p, r, c| {
            icons::paint_fullscreen(p, r, c, state.fullscreen);
        })
        .clicked()
        {
            set_fullscreen(ui.ctx(), state, !state.fullscreen);
        }
    });

    // Row 3: aspect / scaling modes.
    ui.add_space(1.0);
    ui.horizontal(|ui| {
        ui.add_space(2.0);
        ui.label(RichText::new("Aspect").size(10.0).color(theme::TEXT_MUTED));
        ui.add_space(2.0);
        for mode in AspectMode::ALL {
            let active = state.aspect == mode;
            if quality_chip(ui, mode.label(), active)
                .on_hover_text(mode.tooltip())
                .clicked()
                && !active
            {
                state.aspect = mode;
                if let Some(player) = &mut state.player {
                    if let Err(e) = player.set_aspect_mode(mode) {
                        state.player_state = PlayerState::Error(e.to_string());
                    }
                }
            }
        }
    });
}

fn switch_quality(state: &mut AppState, source: &StreamSource) {
    if let Some(player) = &mut state.player {
        match player.open_uri(&source.url) {
            Ok(()) => {
                player.set_aspect_mode(state.aspect).ok();
                state.current_quality = Some(source.label.clone());
                state.player_state = PlayerState::Loading;
                state.scrub = None;
            }
            Err(e) => state.player_state = PlayerState::Error(e.to_string()),
        }
    }
}

fn toggle_play(state: &mut AppState) {
    if state.player_state == PlayerState::Ended {
        if let Some(player) = &mut state.player {
            player.restart().ok();
        }
        return;
    }
    if let Some(player) = &mut state.player {
        player.toggle_pause().ok();
    }
}

fn seek_relative(state: &mut AppState, delta: f64) {
    if let Some(player) = &mut state.player {
        let pos = player.position().unwrap_or(0.0);
        let dur = player.duration().unwrap_or(0.0);
        let target = (pos + delta).clamp(0.0, dur.max(0.0));
        player.seek(target).ok();
        state.scrub = None;
    }
}

fn set_fullscreen(ctx: &Context, state: &mut AppState, on: bool) {
    if state.fullscreen == on {
        return;
    }
    state.fullscreen = on;
    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
}

fn stop_and_home(state: &mut AppState) {
    if let Some(mut player) = state.player.take() {
        player.stop();
    }
    state.player_state = PlayerState::Idle;
    state.scrub = None;
    state.nav_target = Some(Screen::Home);
}

// ---------------------------------------------------------------------------
// Top bar helpers
// ---------------------------------------------------------------------------

fn server_chip(ui: &mut Ui, state: &mut AppState, server: StreamServer) {
    let active = state.server == server;
    let enabled = match server {
        StreamServer::LookMovie => true,
        StreamServer::CineWave => state
            .now_playing
            .as_ref()
            .and_then(|n| n.imdb_id.as_ref())
            .is_some(),
    };

    let resp = ui
        .add_enabled_ui(enabled, |ui| nav_pill(ui, server.label(), active))
        .inner;

    if resp.clicked() && !active {
        state.pending_server = Some(server);
    }

    if !enabled {
        resp.on_hover_text("CineWave needs an IMDb id (the title slug has none).");
    } else if server == StreamServer::CineWave {
        resp.on_hover_text("CineWave/HdHub — 4K, 1080p and 720p when available.");
    }
}

fn episode_subtitle(state: &AppState) -> Option<String> {
    if state.episode_loading {
        if let Some(pending) = &state.pending_now_playing {
            if let Some(label) = pending.episode_label() {
                return Some(format!("Loading {label}…"));
            }
        }
    }

    state
        .now_playing
        .as_ref()
        .and_then(|now| now.episode_label())
        .or_else(|| {
            state.now_playing.as_ref().map(|now| match now.kind {
                MediaKind::Movie => "Movie".to_owned(),
                MediaKind::Show => "Series".to_owned(),
            })
        })
}

fn show_episodes(state: &AppState) -> bool {
    state
        .detail
        .as_ref()
        .map(|d| d.stub.kind == MediaKind::Show && !d.seasons.is_empty())
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// Episode changer
// ---------------------------------------------------------------------------

fn episode_panel(ui: &mut Ui, state: &mut AppState) {
    let Some(detail) = state.detail.as_ref() else {
        return;
    };
    let seasons = detail.seasons.clone();
    let show_title = detail.stub.title.clone();

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new("Episodes")
                    .size(17.0)
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
            ui.label(
                RichText::new(truncate(&show_title, 30))
                    .size(11.0)
                    .color(theme::TEXT_MUTED),
            );
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.small_button("Close").clicked() {
                state.episodes_open = false;
            }
        });
    });
    ui.add_space(6.0);

    if state.episode_loading {
        ui.horizontal(|ui| {
            loading_spinner(ui);
            ui.label(
                RichText::new("Switching episode…")
                    .size(11.0)
                    .color(theme::TEXT_SECONDARY),
            );
        });
        ui.add_space(4.0);
    }

    let current = state.now_playing.clone();
    let loading = state.episode_loading;

    egui::ScrollArea::vertical()
        .id_source("episode_side_list")
        .show(ui, |ui| {
            for season in &seasons {
                let open = current
                    .as_ref()
                    .map(|n| n.season == Some(season.number))
                    .unwrap_or(season.number == 1);

                egui::CollapsingHeader::new(
                    RichText::new(format!("Season {}", season.number))
                        .size(12.0)
                        .color(theme::TEXT_SECONDARY),
                )
                .default_open(open)
                .show(ui, |ui| {
                    for ep in &season.episodes {
                        let active = current
                            .as_ref()
                            .map(|n| n.season == Some(ep.season) && n.episode == Some(ep.number))
                            .unwrap_or(false);

                        let title = ep
                            .title
                            .clone()
                            .unwrap_or_else(|| format!("Episode {}", ep.number));
                        let label = format!("S{:02}E{:02}   {}", ep.season, ep.number, title);

                        let resp = ui.add_enabled(
                            !loading,
                            egui::Button::new(
                                RichText::new(truncate(&label, 34))
                                    .size(11.0)
                                    .color(if active {
                                        theme::TEXT_PRIMARY
                                    } else {
                                        theme::TEXT_SECONDARY
                                    }),
                            )
                            .fill(if active {
                                theme::ACCENT_SOFT
                            } else {
                                egui::Color32::TRANSPARENT
                            })
                            .frame(false)
                            .min_size(vec2(ui.available_width(), 32.0)),
                        );

                        if active {
                            let r = resp.rect;
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(r.min, vec2(3.0, r.height())),
                                1.0,
                                theme::ACCENT,
                            );
                        }

                        if resp.clicked() && !active {
                            request_episode(
                                state,
                                ep.season,
                                ep.number,
                                ep.id_episode,
                                ep.title.clone(),
                            );
                        }
                    }
                });
            }
        });
}

fn step_episode(state: &mut AppState, delta: i32) {
    if state.episode_loading {
        return;
    }
    let Some(detail) = state.detail.as_ref() else {
        return;
    };
    let Some(current) = state.now_playing.as_ref() else {
        return;
    };

    let mut episodes: Vec<(u32, u32, u64, Option<String>)> = Vec::new();
    for season in &detail.seasons {
        for ep in &season.episodes {
            episodes.push((ep.season, ep.number, ep.id_episode, ep.title.clone()));
        }
    }
    let index = episodes
        .iter()
        .position(|(s, e, _, _)| Some(*s) == current.season && Some(*e) == current.episode);
    let Some(index) = index else { return };
    let next = index as i32 + delta;
    if next < 0 || next as usize >= episodes.len() {
        return;
    }
    let (season, episode, id_episode, title) = episodes[next as usize].clone();
    request_episode(state, season, episode, id_episode, title);
}

fn request_episode(
    state: &mut AppState,
    season: u32,
    episode: u32,
    id_episode: u64,
    episode_title: Option<String>,
) {
    if state.episode_loading {
        return;
    }
    let (title, imdb_id) = {
        let Some(detail) = state.detail.as_ref() else {
            return;
        };
        (
            detail.stub.title.clone(),
            imdb_id_from_slug(&detail.stub.slug),
        )
    };

    state.pending_episode = Some(PendingEpisode {
        season,
        episode,
        id_episode,
        title: episode_title.clone(),
    });
    state.pending_now_playing = Some(NowPlaying {
        title,
        imdb_id,
        kind: MediaKind::Show,
        season: Some(season),
        episode: Some(episode),
        episode_title,
    });
    state.episode_loading = true;
    state.last_error = None;
}

fn format_time(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let s = s % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_owned()
    } else {
        format!(
            "{}…",
            s.chars()
                .take(max_chars.saturating_sub(1))
                .collect::<String>()
        )
    }
}
