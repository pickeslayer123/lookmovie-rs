# lookmovie-rs

[![CI](https://github.com/boblox670-glitch/lookmovie-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/boblox670-glitch/lookmovie-rs/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

A minimal, native desktop streaming client written in Rust.

**Download:** [Latest Windows release](https://github.com/boblox670-glitch/lookmovie-rs/releases/latest)

The UI is built with `egui`/`eframe`, HTTP with `reqwest`, catalog parsing with
`scraper`, and playback with a dynamically loaded libmpv. It is Windows-first,
lightweight, and designed to stay out of the way while you watch.

## Features

- Clean catalog browser with search, categories and paging
- Movie and show detail pages with posters, metadata and episode lists
- Native player with large controls, 5-second skip buttons and a slim seek bar
- Fullscreen, keyboard shortcuts and auto-hiding controls
- Aspect modes: Auto, Fit, Crop and Stretch
- Quality selection and multiple playback providers, up to 4K when available
- Episode changer with a current-episode display and side panel
- Recently watched list, persisted between launches
- Poster caching and a compact, responsive dark theme

## Download

Use the repository's **Releases** page and grab the latest `windows-x64` zip.

1. Extract the zip.
2. Run `start.ps1`.
3. On first launch the helper downloads a compatible libmpv build and starts
   the app.

You can also run `lookmovie-rs.exe` directly once `libmpv-2.dll` is next to it.

## Build from source

Requirements:

- Windows 10/11 x64
- Rust stable
- Visual Studio 2022 Build Tools with the C++ workload (MSVC linker)

```powershell
cargo build --release
```

The binary is written to `target\release\lookmovie-rs.exe`.

`rust-toolchain.toml` pins the MSVC toolchain so a plain `cargo build` works
without a separate MinGW/GCC installation.

### libmpv

Playback loads libmpv at runtime. It is not linked at build time.

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\fetch-mpv.ps1
```

The script places `libmpv-2.dll` next to the debug/release executable. You can
also set `LMR_MPV_DLL` to a DLL path, or put the DLL on `PATH`.

libmpv is a separate upstream project and is not bundled in this repository or
in the release zip.

## Run

```powershell
cargo run --release
```

Keyboard:

- `Space` play / pause
- `←` / `→` seek 5 seconds
- `F` / `F11` fullscreen
- `Esc` exit fullscreen, close the episode panel, or leave playback

## Configuration

Provider-specific values live in `src/config.rs`. If a source changes its
markup or endpoints, update that file and rerun the parser tests.

## Tests

```powershell
cargo test
```

Live integration tests are ignored by default and require network access:

```powershell
cargo test -- --ignored
```

## Project layout

```
src/
├── app.rs        application state and async bridge
├── config.rs     provider-dependent constants
├── history.rs    recently watched persistence
├── cache/        poster cache
├── player/       libmpv embedding
├── scraper/      catalog, detail, episode and stream parsing
└── ui/           theme, widgets, screens and player
```

## Contributing

Small, focused pull requests are welcome. Keep provider-dependent constants in
`src/config.rs`, keep parsing functions pure where possible, and run
`cargo test` before opening a PR.

## License

MIT. See [LICENSE](LICENSE).
