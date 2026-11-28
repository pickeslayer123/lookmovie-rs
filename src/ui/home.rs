// ui/home.rs
// Browse screen: recently watched strip, genre filters and the media grid.

use egui::{ScrollArea, Ui};

use super::components::{
    divider, error_banner, genre_chip, loading_spinner, media_card, media_card_sized, pagination,
    section_header,
};
use super::theme;
use crate::app::{AppState, Screen};
use crate::cache::PosterCache;
use crate::config::GENRES;
use crate::types::{MediaKind, MediaStub};

pub fn show(ui: &mut Ui, state: &mut AppState, cache: &PosterCache) {
    let title = match state.browse_kind {
        MediaKind::Movie => "Movies",
        MediaKind::Show => "TV Shows",
    };
    let subtitle = state
        .active_genre
        .as_ref()
        .and_then(|slug| {
            GENRES
                .iter()
                .find(|(_, s)| *s == slug.as_str())
                .map(|(label, _)| *label)
        })
        .unwrap_or("Latest releases");

    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(title)
            .size(28.0)
            .strong()
            .color(theme::TEXT_PRIMARY),
    );
    ui.label(
        egui::RichText::new(subtitle)
            .size(12.0)
            .color(theme::TEXT_MUTED),
    );
    ui.add_space(10.0);

    // Genre row.
    ScrollArea::horizontal()
        .id_source("genre_chips")
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let all_active = state.active_genre.is_none();
                if genre_chip(ui, "All", all_active) && !all_active {
                    state.active_genre = None;
                    state.search_query.clear();
                    state.page = 1;
                    state.trigger_search = true;
                }
                for (label, slug) in GENRES {
                    let active = state.active_genre.as_deref() == Some(slug);
                    if genre_chip(ui, label, active) {
                        state.active_genre = if active { None } else { Some(slug.to_string()) };
                        state.search_query.clear();
                        state.page = 1;
                        state.trigger_search = true;
                    }
                }
            });
        });

    ui.add_space(8.0);

    if state.loading {
        ui.horizontal(|ui| {
            loading_spinner(ui);
            ui.label(
                egui::RichText::new("Loading…")
                    .size(12.0)
                    .color(theme::TEXT_SECONDARY),
            );
        });
        ui.add_space(6.0);
    }
    if let Some(err) = &state.last_error.clone() {
        error_banner(ui, err);
        ui.add_space(8.0);
    }

    // Recently watched gets a fixed-height block so it can never overlap the
    // Browse library. On short windows it is hidden instead of crowding the grid.
    if !state.recent.is_empty() && ui.available_height() > 500.0 {
        let block_h = 242.0;
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), block_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                section_header(ui, "Recently watched", Some("Jump back in"));
                ui.add_space(4.0);
                ScrollArea::horizontal()
                    .id_source("recent_row")
                    .max_height(210.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let recent = state.recent.clone();
                            for stub in &recent {
                                if media_card_sized(ui, stub, cache, 108.0).clicked() {
                                    state.detail_origin = Screen::Home;
                                    state.nav_target = Some(Screen::Detail {
                                        slug: stub.slug.clone(),
                                        kind: stub.kind,
                                    });
                                }
                            }
                        });
                    });
            },
        );
        ui.add_space(8.0);
        divider(ui);
        ui.add_space(10.0);
    }

    ScrollArea::vertical()
        .id_source("home_scroll")
        .show(ui, |ui| {
            if state.results.is_empty() && !state.loading {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new("Nothing here yet")
                            .size(16.0)
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.label(
                        egui::RichText::new("Pick a genre or search for a title.")
                            .size(12.0)
                            .color(theme::TEXT_MUTED),
                    );
                });
                return;
            }

            section_header(ui, "Browse", None);
            ui.add_space(6.0);
            media_grid(
                ui,
                &state.results,
                cache,
                &mut state.nav_target,
                &mut state.detail_origin,
            );

            ui.add_space(14.0);
            if let Some(page) = pagination(ui, state.page, state.loading) {
                state.page = page;
                state.trigger_search = true;
            }
            ui.add_space(20.0);
        });
}

fn media_grid(
    ui: &mut Ui,
    results: &[MediaStub],
    cache: &PosterCache,
    nav_target: &mut Option<Screen>,
    origin: &mut Screen,
) {
    let card_w = theme::CARD_W + 16.0;
    let cols = ((ui.available_width() / card_w).floor() as usize).max(1);

    egui::Grid::new("media_grid")
        .num_columns(cols)
        .spacing([16.0, 18.0])
        .show(ui, |ui| {
            for (i, stub) in results.iter().enumerate() {
                if media_card(ui, stub, cache).clicked() {
                    *origin = Screen::Home;
                    *nav_target = Some(Screen::Detail {
                        slug: stub.slug.clone(),
                        kind: stub.kind,
                    });
                }
                if (i + 1) % cols == 0 {
                    ui.end_row();
                }
            }
        });
}
