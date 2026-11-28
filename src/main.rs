// main.rs
// Entry point.  Initialises logging, then hands off to eframe.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")] // no console window in release

mod app;
mod cache;
mod config;
mod history;
mod player;
mod scraper;
mod types;
mod ui;

use eframe::NativeOptions;
use egui::ViewportBuilder;

fn main() -> eframe::Result<()> {
    // Optional developer/test entry: --stream <url> opens the player directly.
    let mut start_url = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--stream" => start_url = args.next(),
            "--help" | "-h" => {
                println!("lookmovie-rs [--stream <m3u8-url>]");
                return Ok(());
            }
            other => eprintln!("ignoring unknown argument: {other}"),
        }
    }

    // Structured logging — RUST_LOG=lookmovie_rs=debug to enable.
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "lookmovie_rs=info".parse().unwrap()),
        )
        .init();

    let options = NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("LookMovie")
            .with_inner_size([1200.0, 720.0])
            .with_min_inner_size([800.0, 500.0])
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
                    .unwrap_or_default(),
            ),
        ..Default::default()
    };

    eframe::run_native(
        "LookMovie",
        options,
        Box::new(move |cc| Box::new(app::App::new(cc, start_url))),
    )
}
