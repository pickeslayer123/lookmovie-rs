// ui/detail.rs
// Detail page: poster, metadata, synopsis, watch action and episode list.

use egui::{vec2, RichText, ScrollArea, Ui};

use super::components::{divider, error_banner, loading_spinner};
use super::theme;
use crate::app::{AppState, Screen};
use crate::cache::PosterCache;
use crate::types::{imdb_id_from_slug, MediaKind, NowPlaying, PendingEpisode, StreamSource};

pub fn show(ui: &mut Ui, state: &mut AppState, cache: &PosterCache) {
    // Back to whichever screen opened this page.
    if ui
        .add(
            egui::Button::new(
                RichText::new("<  Back")
                    .size(12.0)
                    .color(theme::TEXT_SECONDARY),
            )
            .frame(false),
        )
        .clicked()
    {
        let target = if state.detail_origin == Screen::Search {
            Screen::Search
        } else {
            Screen::Home
        };
        state.nav_target = Some(target);
        state.detail = None;
        state.last_error = None;
    }

    ui.add_space(10.0);

    if state.loading {
        ui.horizontal(|ui| {
            loading_spinner(ui);
            ui.label(
                RichText::new("Loading detail…")
                    .size(12.0)
                    .color(theme::TEXT_SECONDARY),
            );
        });
        return;
    }

    if let Some(err) = &state.last_error.clone() {
        error_banner(ui, err);
        ui.add_space(8.0);
    }

    if state.episode_loading {
        ui.horizontal(|ui| {
            loading_spinner(ui);
            ui.label(
                RichText::new("Resolving episode stream…")
                    .size(12.0)
                    .color(theme::TEXT_SECONDARY),
            );
        });
        ui.add_space(6.0);
    }

    let Some(detail) = state.detail.clone() else {
        ui.label(
            RichText::new("No detail loaded.")
                .size(12.0)
                .color(theme::TEXT_MUTED),
        );
        return;
    };

    let imdb_id = imdb_id_from_slug(&detail.stub.slug);

    ScrollArea::vertical()
        .id_source("detail_scroll")
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                // Poster.
                let poster_size = vec2(220.0, 330.0);
                let (rect, _) = ui.allocate_exact_size(poster_size, egui::Sense::hover());
                if let Some(tex) = cache.get(&detail.stub.slug) {
                    egui::Image::new(egui::load::SizedTexture::new(tex.id(), poster_size))
                        .rounding(theme::CARD_ROUNDING)
                        .paint_at(ui, rect);
                } else {
                    ui.painter()
                        .rect_filled(rect, theme::CARD_ROUNDING, theme::SURFACE_2);
                }

                ui.add_space(28.0);

                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(&detail.stub.title)
                            .size(30.0)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.add_space(6.0);

                    let kind_label = match detail.stub.kind {
                        MediaKind::Movie => "Movie",
                        MediaKind::Show => "Series",
                    };
                    ui.horizontal(|ui| {
                        if let Some(year) = detail.stub.year {
                            meta_pill(ui, &year.to_string());
                        }
                        meta_pill(ui, kind_label);
                        if let Some(rating) = detail.stub.rating {
                            meta_pill(ui, &format!("★ {rating:.1}"));
                        }
                        if imdb_id.is_some() {
                            ui.label(
                                RichText::new("4K")
                                    .size(10.0)
                                    .strong()
                                    .color(theme::GOLD),
                            )
                            .on_hover_text("CineWave 4K is available inside the player.");
                        }
                    });

                    if !detail.genres.is_empty() {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(detail.genres.join("  ·  "))
                                .size(12.0)
                                .color(theme::TEXT_MUTED),
                        );
                    }

                    ui.add_space(14.0);

                    if let Some(synopsis) = &detail.synopsis {
                        ui.add(
                            egui::Label::new(
                                RichText::new(synopsis)
                                    .size(13.0)
                                    .color(theme::TEXT_SECONDARY),
                            )
                            .wrap(true),
                        );
                    }

                    ui.add_space(18.0);

                    match detail.stub.kind {
                        MediaKind::Movie => {
                            if let Some(uri) = &detail.stream_url {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("▶   Watch").size(14.0).strong(),
                                        )
                                        .fill(theme::ACCENT)
                                        .min_size(vec2(150.0, 42.0))
                                        .rounding(8.0),
                                    )
                                    .clicked()
                                {
                                    state.pending_streams = detail.streams.clone();
                                    if state.pending_streams.is_empty() {
                                        state.pending_streams.push(StreamSource {
                                            label: "Auto".into(),
                                            url: uri.clone(),
                                        });
                                    }
                                    state.pending_now_playing = Some(NowPlaying {
                                        title: detail.stub.title.clone(),
                                        imdb_id: imdb_id.clone(),
                                        kind: MediaKind::Movie,
                                        season: None,
                                        episode: None,
                                        episode_title: None,
                                    });
                                    state.nav_target = Some(Screen::Player);
                                }
                                if imdb_id.is_some() {
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(
                                            "Switch to CineWave 4K in the player for the highest quality.",
                                        )
                                        .size(11.0)
                                        .color(theme::TEXT_MUTED),
                                    );
                                }
                            } else {
                                let note = detail
                                    .stream_note
                                    .as_deref()
                                    .unwrap_or("No playable stream is available for this title.");
                                ui.label(
                                    RichText::new(note)
                                        .size(12.0)
                                        .color(theme::TEXT_MUTED),
                                );
                            }
                        }
                        MediaKind::Show => {
                            if let Some(first) = detail
                                .seasons
                                .first()
                                .and_then(|s| s.episodes.first())
                            {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("▶   Play S1E1")
                                                .size(14.0)
                                                .strong(),
                                        )
                                        .fill(theme::ACCENT)
                                        .min_size(vec2(170.0, 42.0))
                                        .rounding(8.0),
                                    )
                                    .clicked()
                                {
                                    start_episode(
                                        state,
                                        &detail.stub.title,
                                        imdb_id.clone(),
                                        first.season,
                                        first.number,
                                        first.id_episode,
                                        first.title.clone(),
                                    );
                                }
                                if imdb_id.is_some() {
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(
                                            "4K via CineWave is available inside the player.",
                                        )
                                        .size(11.0)
                                        .color(theme::TEXT_MUTED),
                                    );
                                }
                            }
                        }
                    }
                });
            });

            if detail.stub.kind == MediaKind::Show {
                ui.add_space(24.0);
                divider(ui);
                ui.add_space(14.0);

                let total: usize = detail.seasons.iter().map(|s| s.episodes.len()).sum();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Episodes")
                            .size(19.0)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(format!("{total} episodes"))
                            .size(11.0)
                            .color(theme::TEXT_MUTED),
                    );
                });
                ui.add_space(8.0);

                if detail.seasons.is_empty() {
                    let note = detail
                        .stream_note
                        .as_deref()
                        .unwrap_or("The site did not return an episode list for this show.");
                    ui.label(
                        RichText::new(note)
                            .size(12.0)
                            .color(theme::TEXT_MUTED),
                    );
                } else {
                    for season in &detail.seasons {
                        let header = season
                            .title
                            .clone()
                            .unwrap_or_else(|| format!("Season {}", season.number));
                        egui::CollapsingHeader::new(
                            RichText::new(header)
                                .size(13.0)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        )
                        .default_open(season.number == 1)
                        .show(ui, |ui| {
                            for ep in &season.episodes {
                                ui.horizontal(|ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("▶").size(10.0),
                                            )
                                            .fill(theme::SURFACE_2)
                                            .min_size(vec2(28.0, 26.0))
                                            .rounding(13.0),
                                        )
                                        .clicked()
                                    {
                                        start_episode(
                                            state,
                                            &detail.stub.title,
                                            imdb_id.clone(),
                                            ep.season,
                                            ep.number,
                                            ep.id_episode,
                                            ep.title.clone(),
                                        );
                                    }

                                    let label = match &ep.title {
                                        Some(title) => format!(
                                            "S{:02}E{:02}   {}",
                                            ep.season, ep.number, title
                                        ),
                                        None => {
                                            format!("S{:02}E{:02}", ep.season, ep.number)
                                        }
                                    };
                                    ui.label(
                                        RichText::new(label)
                                            .size(12.0)
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                });
                            }
                        });
                    }
                }
            }

            ui.add_space(28.0);
        });
}

fn meta_pill(ui: &mut Ui, text: &str) {
    egui::Frame::none()
        .fill(theme::SURFACE_2)
        .rounding(theme::CHIP_ROUNDING)
        .inner_margin(egui::Margin::symmetric(9.0, 3.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.0).color(theme::TEXT_SECONDARY));
        });
}

fn start_episode(
    state: &mut AppState,
    show_title: &str,
    imdb_id: Option<String>,
    season: u32,
    episode: u32,
    id_episode: u64,
    episode_title: Option<String>,
) {
    if state.episode_loading {
        return;
    }
    state.pending_episode = Some(PendingEpisode {
        season,
        episode,
        id_episode,
        title: episode_title.clone(),
    });
    state.pending_now_playing = Some(NowPlaying {
        title: show_title.to_owned(),
        imdb_id,
        kind: MediaKind::Show,
        season: Some(season),
        episode: Some(episode),
        episode_title,
    });
    state.episode_loading = true;
    state.last_error = None;
}
