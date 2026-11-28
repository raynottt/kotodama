# KOTODAMA 0.3.9 — Performance & Reader Resource Lifecycle

## Changes
- Three page-decoder workers are created lazily on first book open; prefetch covers the current spread, two spreads ahead, and one behind.
- Page decoding and pixel conversion no longer run on the UI thread.
- Per-book generations and per-request IDs reject stale results; queued stale jobs are skipped when possible.
- A bounded spread cache retains one spread behind and two ahead; the thumbnail strip uses the same cache window.
- A paper-sweep transition overlays the old spread and reveals the prepared new spread.
- The supplied page-turn MP3 is embedded in `assets/page-flip-sound.mp3` and played through Rodio.
- The sound is enabled by default, can be disabled in Settings, and is always muted when Reduce Motion is enabled.
- Existing preferences remain compatible; older preference files default page-turn sound to enabled.

## Build
Run `cargo fmt --check`, `cargo check`, `cargo test`, then `cargo run --release`. The first build downloads the application dependencies. If this source copy does not contain `Cargo.lock`, run `cargo generate-lockfile` once, review the generated file, and commit it before using `--locked` CI commands.

The audio device is optional: if no output device is available, the reader silently continues without sound. The output stream is opened only when the first page-turn sound is played.

For a renderer A/B build, use `cargo build --release --features glow-renderer`. The default build remains WGPU. See `PERFORMANCE_TESTING_0.3.9.md` for a repeatable comparison protocol.

## Memory usage
- Current RAM usage: **58.6 MB**.
- Planned optimization target: **30 MB or less**. This is a goal for future optimization, not a claim that the target has already been reached.
