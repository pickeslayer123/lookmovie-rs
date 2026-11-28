# Contributing

Thanks for taking a look.

## Development

```powershell
cargo check
cargo test
cargo build --release
```

Live site tests are opt-in and ignored by default:

```powershell
cargo test -- --ignored
```

## Guidelines

- Keep provider-specific URLs, selectors and API paths in `src/config.rs`.
- Keep parsers as pure functions where possible and add tests for new markup.
- Keep the UI native and minimal.
- Do not commit `target/`, local DLLs or generated release archives.

## Pull requests

Small, focused changes are easiest to review. Describe what changed, how it was
tested, and whether it needs a live-site check.
