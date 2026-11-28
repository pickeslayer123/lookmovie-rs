// ui/search.rs
// Search results screen. The search field itself lives in the top nav.

use egui::{ScrollArea, Ui};

use super::components::{error_banner, loading_spinner, media_card, pagination, section_header};
use super::theme;
use crate::app::{AppState, Screen};
use crate::cache::PosterCache;

pub fn show(ui: &mut Ui, state: &mut AppState, cache: &PosterCache) {
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new("Search")
            .size(28.0)
            .strong()
            .color(theme::TEXT_PRIMARY),
    );
    ui.label(
        egui::RichText::new(format!(
            "Results for “{}”",
            if state.search_query.trim().is_empty() {
                "everything"
            } else {
                state.search_query.trim()
            }
        ))
        .size(12.0)
        .color(theme::TEXT_MUTED),
    );
    ui.add_space(10.0);

    if state.loading {
        ui.horizontal(|ui| {
            loading_spinner(ui);
            ui.label(
                egui::RichText::new("Searching…")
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

    if state.results.is_empty() && !state.loading {
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            ui.label(
                egui::RichText::new("No matches")
                    .size(16.0)
                    .color(theme::TEXT_SECONDARY),
            );
            ui.label(
                egui::RichText::new("Try a shorter title or switch Movies / Shows.")
                    .size(12.0)
                    .color(theme::TEXT_MUTED),
            );
        });
        if state.page > 1 {
            ui.add_space(12.0);
            if let Some(page) = pagination(ui, state.page, state.loading) {
                state.page = page;
                state.trigger_search = true;
            }
        }
        return;
    }

    ScrollArea::vertical()
        .id_source("search_scroll")
        .show(ui, |ui| {
            section_header(ui, "Results", None);
            ui.add_space(6.0);

            let card_w = theme::CARD_W + 16.0;
            let cols = ((ui.available_width() / card_w).floor() as usize).max(1);

            egui::Grid::new("search_grid")
                .num_columns(cols)
                .spacing([16.0, 18.0])
                .show(ui, |ui| {
                    for (i, stub) in state.results.iter().enumerate() {
                        if media_card(ui, stub, cache).clicked() {
                            state.detail_origin = Screen::Search;
                            state.nav_target = Some(Screen::Detail {
                                slug: stub.slug.clone(),
                                kind: stub.kind,
                            });
                        }
                        if (i + 1) % cols == 0 {
                            ui.end_row();
                        }
                    }
                });

            ui.add_space(14.0);
            if let Some(page) = pagination(ui, state.page, state.loading) {
                state.page = page;
                state.trigger_search = true;
            }
            ui.add_space(20.0);
        });
}
