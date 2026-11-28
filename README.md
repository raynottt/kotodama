<!-- KOTODAMA README -->

<div align="center">

# KOTODAMA (言霊)

### Every story has a soul.

**A native, Rust-first manga reading environment built for immersion, image fidelity, and a personal library that remembers where you stopped.**

<br/>

<p align="center">
  <img src="docs/badges/rust.svg" alt="Rust 1.95 and 2024 edition" width="120" height="32" />
  <img src="docs/badges/egui.svg" alt="egui 0.37" width="112" height="32" />
  <img src="docs/badges/desktop.svg" alt="Desktop platform targets" width="140" height="32" />
  <img src="docs/badges/wgpu.svg" alt="WGPU default renderer" width="132" height="32" />
</p>
<p align="center">
  <img src="docs/badges/formats.svg" alt="CBZ, ZIP and image folders" width="160" height="32" />
  <img src="docs/badges/local.svg" alt="Local first" width="116" height="32" />
  <img src="docs/badges/languages.svg" alt="Russian and English" width="86" height="32" />
  <img src="docs/badges/webview.svg" alt="No WebView" width="122" height="32" />
</p>
<p align="center">
  <img src="docs/badges/version.svg" alt="Version 0.3.9" width="86" height="32" />
  <img src="docs/badges/mit.svg" alt="MIT License" width="116" height="32" />
  <img src="docs/badges/development.svg" alt="Active development" width="168" height="32" />
</p>

**Japanese editorial design · Local-first · No WebView**

<br/>

*A quiet place for stories.*

</div>

---

## Contents

- [Vision](#vision)
- [Project status](#project-status)
- [What is KOTODAMA?](#what-is-kotodama)
- [Current capabilities](#current-capabilities)
- [The reading experience](#the-reading-experience)
- [Technology and architecture](#technology-and-architecture)
- [Roadmap](#roadmap)
- [Privacy and ownership](#privacy-and-ownership)
- [Performance and memory](#performance-and-memory)
- [Build from source](#build-from-source)
- [Controls](#controls)
- [Contributing and security](#contributing-and-security)
- [Development tools and AI assistance](#development-tools-and-ai-assistance)
- [Accessibility](ACCESSIBILITY.md)
- [AI assistance disclosure](AI_DISCLOSURE.md)
- [Third-party notices](THIRD_PARTY_NOTICES.md)
- [Changelog](CHANGELOG.md)
- [License](#license)

---

## Vision

KOTODAMA (言霊) takes its name from the Japanese concept of the spiritual power carried by words. The product applies that idea to visual storytelling: a manga volume is more than a folder of images — it is a sequence, a rhythm, and an atmosphere.

KOTODAMA is being built to make reading digital manga feel deliberate and immersive without sacrificing speed, image quality, or control over a personal collection.

The product is guided by five principles:

| Principle | What it means |
|---|---|
| **Immersion** | The reader should disappear when it is not needed. The pages remain the focus. |
| **Fidelity** | Original artwork should not be silently recompressed or needlessly downscaled. |
| **Continuity** | KOTODAMA remembers the reading position and restores it reliably. |
| **Ownership** | The library is local-first. Manga files remain on the user's device. |
| **Craft** | Typography, motion, sound, layout, and lighting should feel like parts of one considered product. |

> The goal is not to build another image viewer. The goal is to build a complete reading environment for manga.

## Project status

KOTODAMA is under active development. Version numbers are development milestones — they are not a claim that every planned subsystem is production-ready.

| Area | Status | Notes |
|---|---|---|
| Native desktop shell | **Implemented** | Rust + eframe/egui; no browser engine or WebView |
| Library and local import | **Implemented / evolving** | CBZ, ZIP, image folders, and local progress catalogue |
| Manga page layout | **Implemented / evolving** | Cover-aware single pages and double-page spreads |
| Reading progress | **Implemented** | Local persistence of the last reading position |
| RU / EN interface | **Implemented** | Russian and English UI strings |
| Dark / Light themes | **Implemented** | Sumi and Washi palettes |
| Motion system | **Implemented / evolving** | Interruptible transitions and Reduce Motion support |
| Cover loading | **Implemented** | Background decoding with a bounded number of workers |
| Page prefetch and page-turn experience | **In development** | Forward preloading, animated page turn, optional audio |
| High-fidelity image pipeline | **In development** | Better downscaling, DPI-aware sizing, texture lifecycle |
| KOTODAMA GLOW | **Planned** | Live ambient lighting derived from page colours |
| PDF / RAR / 7z / EPUB adapters | **Planned** | Format-by-format integration and validation |
| Telegram Companion | **Planned** | Bot access to synced reading metadata |
| AI Agent integration | **Planned** | Permissioned assistant for library and reading workflows |
| Cross-device Sync Service | **Planned** | Optional metadata synchronisation |

**Status key:** *Implemented* means present in the current project; *In development* means still evolving and subject to compatibility, performance, and real-device testing; *Planned* means a product goal, not an available feature.

## What is KOTODAMA?

KOTODAMA is a native desktop application for reading manga and organising a personal collection. It is designed around a local library, a book-like reader, and optional companion services that can be added without making the core reader dependent on the network.

It is intentionally not designed as:

- an ad-supported manga website;
- a mandatory cloud catalogue;
- a social network;
- an Electron application;
- a web page wrapped in a desktop window.

The desktop reader should remain useful offline. Network-connected features are optional extensions.

## Current capabilities

### Library

- Import a `.cbz` or `.zip` volume.
- Open a directory containing page images.
- Drag and drop supported files into the application.
- Generate a local cover preview from a volume or folder.
- Browse recently opened titles and filter by reading status.
- Search the local catalogue.
- Change a title's status: Reading, On Hold, Completed, or Dropped.
- Keep original files in their existing locations.

### Reader

- Read pages from CBZ / ZIP archives and image folders.
- Navigate Japanese right-to-left or Western left-to-right.
- Display the first cover and opening page separately.
- Display the main body as book-like double-page spreads.
- Keep the penultimate page and back cover separate according to manga-volume layout rules.
- Fit to page, width, or height; zoom and pan.
- Navigate with keyboard, mouse, and page controls.
- Use fullscreen and immersive reading modes.
- Restore the last locally saved reading position.

The page-layout engine is intended to handle short or uneven volumes without dropping pages. Manual correction for unusual scan layouts will evolve alongside the reader.

### Motion and appearance

- Sumi-inspired dark theme and Washi-inspired light theme.
- Russian and English interface.
- Animated hover, pressed, selected, and navigation states.
- Interruptible transitions rather than one-shot animations that snap when interrupted.
- A `Reduce Motion` preference for a quieter interface.
- Background cover decoding to keep the interface responsive.

## The reading experience

The reader is the centre of the product. All surrounding systems exist to make the next page immediate, clear, and comfortable.

### Page Turn Engine

The page-turn experience is being developed around three parts:

- **Prefetch** — decode upcoming pages ahead of the current spread so navigation does not expose a loading frame.
- **Paper Sweep** — a restrained page transition with a moving edge and subtle page shadow. It must never delay keyboard navigation.
- **Page audio** — an optional paper-turn sound, controlled independently in settings.

The prefetch queue must remain bounded. It should prioritise the current spread and nearby pages, discard stale work when a different volume is opened, and avoid unbounded memory growth.

`Reduce Motion` disables page-turn animation and page-turn sound. Users can also disable sound separately.

### KOTODAMA Image Engine

The image pipeline is being developed around one rule: **do not trade original manga detail for convenience without making that trade-off explicit.**

Target behaviour:

- Decode from the original file or archive entry; never rewrite the source image.
- Keep source dimensions distinct from GPU texture dimensions.
- Select rendering resolution based on viewport, display scale, and zoom level.
- Use high-quality resampling when downscaling large scans.
- Avoid unnecessary resampling when a page can be displayed at native resolution.
- Preserve screentones, fine hatching, small text, and thin ink lines as carefully as possible.
- Keep page textures in a bounded cache and release textures that are no longer useful.
- Decode pages away from the UI thread and show a clear loading state while a page is prepared.

The quality pipeline needs validation against real manga scans: high-frequency screentones, fine line art, grayscale pages, and small dialogue text. Sharpening should remain subtle and must not create halos or amplify compression artefacts.

## Technology and architecture

### Rust-first by design

KOTODAMA is built primarily in Rust, with a native desktop interface and no Electron or WebView application layer. Small supporting assets and build resources sit alongside the Rust application code.

### Current technology stack

| Layer | Technology | Responsibility |
|---|---|---|
| Language | Rust 2024 Edition | Application and systems logic |
| Desktop UI | `eframe` / `egui 0.37` | Native immediate-mode desktop interface |
| Image decoding | `image 0.25` | Raster image decoding and transformations |
| Archive access | `zip` | CBZ / ZIP archive reading |
| Local persistence | `serde` / `serde_json` | Preferences and reading progress |
| Native dialogs | `rfd` | File and folder selection |
| Motion | Project motion module + egui animation APIs | Timed, interruptible UI transitions |
| Audio | `rodio` integration | Optional local page-turn playback |

Dependencies may change as the project evolves. `Cargo.toml` and `Cargo.lock` are the source of truth for the exact versions used by a checkout.

### Target architecture

The codebase is intended to move toward clearer boundaries while retaining the current UI framework and existing behaviour.

```text
KOTODAMA/
├── Cargo.toml
├── Cargo.lock
├── assets/
│   ├── audio/
│   ├── fonts/
│   └── icons/
├── shaders/                       # planned GPU effects
└── src/
    ├── main.rs                    # application entry and composition root
    ├── motion.rs                  # shared motion primitives
    ├── app/                       # app state, navigation, commands
    ├── domain/                    # books, pages, progress, sessions
    ├── ui/
    │   ├── shell.rs               # titlebar, sidebar, app shell
    │   ├── theme.rs               # semantic design tokens and themes
    │   ├── components/            # buttons, cards, dialogs, controls
    │   ├── library/               # collection, filters, manga cards
    │   ├── reader/                # canvas, HUD, thumbnails, page controls
    │   ├── history/               # reading activity views
    │   └── settings/              # user preferences
    ├── reader/                    # page layout, navigation, sessions
    ├── formats/                   # archive and document adapters
    ├── image_engine/              # decoding, resampling, texture cache
    ├── glow/                      # KOTODAMA GLOW pipeline
    ├── library/                   # local catalogue and collections
    ├── activity/                  # history, sessions, reading statistics
    ├── storage/                   # persistence and migrations
    ├── sync/                      # sync protocol and outbound queue
    ├── agent/                     # permissioned AI tool interface
    └── platform/                  # OS-specific integration
```

This is the **target module map**, not a description of the current directory tree. Modules will be extracted as their responsibilities become stable.

## Roadmap

The roadmap is intentionally ambitious. Each milestone must be integrated into the existing application, tested, and documented before it is called complete.

### 1. Reader Foundation

- [x] Native desktop shell.
- [x] CBZ / ZIP and image-folder reading.
- [x] Single-page and double-page manga layout rules.
- [x] Right-to-left and left-to-right navigation.
- [x] Local last-position persistence.
- [ ] Background page decoding and robust forward prefetch.
- [ ] Fully verified page-turn animation and audio on supported platforms.
- [ ] Per-volume manual spread correction and layout overrides.

### 2. KOTODAMA Image Engine

A dedicated high-fidelity pipeline for manga scans.

- [ ] Viewport- and DPI-aware texture sizing.
- [ ] High-quality Lanczos downscaling with manga-specific validation.
- [ ] Native-resolution viewing when viewport and zoom allow it.
- [ ] Independent texture budgets for reader pages, covers, and thumbnails.
- [ ] Predictive texture prefetch and cache eviction.
- [ ] Image quality presets: Auto, Original, Sharp Manga, and Smooth.
- [ ] Real-scan comparison suite for screentones, line art, grayscale, and dialogue text.

### 3. KOTODAMA GLOW

**The signature visual feature of KOTODAMA.** GLOW will analyse the visible page or spread and create a soft ambient light field around the book, extending the artwork's palette into the surrounding reader canvas.

Planned pipeline:

1. Sample a low-resolution copy of the currently visible page textures.
2. Analyse colour regions and edge zones while reducing the influence of blank paper and deep black borders.
3. Treat left and right pages as separate light sources where appropriate.
4. Generate blurred gradients and bloom layers on the GPU.
5. Composite the light behind the page surfaces, never over the manga artwork.
6. Interpolate between palettes as the reader turns pages.

Planned controls:

- Adaptive, Cinematic, Subtle, Ink, Custom, and Off modes.
- Intensity, spread, saturation, blur, brightness, and transition speed.
- Quality scaling for different GPUs and display sizes.
- Optional reduced-motion behaviour.

GLOW is planned as a local effect. Page images should not be uploaded to a remote service for colour analysis.

### 4. Library Intelligence

- [ ] Better metadata extraction, including `ComicInfo.xml`.
- [ ] Volumes, chapters, series, authors, tags, and collections.
- [ ] Manual metadata editing and cover selection.
- [ ] Duplicate detection and missing-file handling.
- [ ] Recently read, favourites, reading lists, and custom shelves.
- [ ] Library import scan with a preview before changes are committed.
- [ ] Virtualised browsing and bounded cover caches for very large libraries.

### 5. Format Expansion

The format system will use adapters so the reader does not need to know how a book is stored.

| Format | Status |
|---|---|
| CBZ / ZIP | Current support |
| Image folders | Current support |
| PDF | Planned |
| CBR / RAR | Planned |
| CB7 / 7z | Planned |
| CBT / TAR | Planned |
| EPUB (without DRM) | Planned |
| Additional image codecs | Evaluated individually |

Each adapter must be tested against malformed archives, unusual filenames, large images, and interrupted reads. Encrypted or DRM-protected content is not assumed to be supported.

### 6. Activity and Reading Analytics

- [x] Remember the last page for a title.
- [ ] Reliable session start/stop tracking.
- [ ] Reading history grouped by day.
- [ ] Volumes and chapters completed, where metadata is available.
- [ ] Time spent reading with idle detection.
- [ ] Calendar and trend views.
- [ ] Export and backup of reading data.

Statistics must distinguish a page being opened from a page being genuinely read. KOTODAMA should not invent completion percentages when the necessary metadata is absent.

### 7. Telegram Companion

An optional Telegram bot for checking reading progress from a chat.

Planned capabilities:

- One-time account linking from desktop to the bot.
- `/status` — current title, volume, chapter, and last page.
- `/last` — most recently opened title.
- `/history` — recent reading activity.
- `/library` — a concise library overview.
- `/stats` — reading statistics.
- Optional notifications for completed chapters or volumes.
- Unlinking and revoking access at any time.

The bot will read synchronised metadata, not local manga files. It cannot show a live state when the desktop is offline; it will report the last successfully synchronised state.

### 8. Sync Service and Multi-device Library

Telegram integration requires a small synchronisation layer if progress should remain available while the desktop application is closed.

Planned design:

- Optional Rust-based HTTPS service.
- Device/account linking with short-lived tokens.
- A local outbound queue so offline reading never blocks on network access.
- Conflict handling using timestamps and explicit merge rules.
- Selective sync of library metadata, bookmarks, and progress.
- No manga image or archive upload by default.
- User-controlled disconnect, export, and deletion.

The local database remains the primary source of truth for offline use.

### 9. AI Agent Integration

A permissioned assistant layer designed around the user's own library and reading workflow — not an uncontrolled chatbot embedded in the interface.

Potential capabilities:

- Find a title in the local library using natural language.
- Answer “Where did I stop?” and “What was I reading last?”
- Open a selected title or jump to a confirmed page after user approval.
- Organise titles into collections and edit tags with confirmation.
- Summarise reading activity and produce library reports.
- Help identify missing metadata and suggest corrections without silently changing files.
- Explain reader settings and assist with troubleshooting.

Architecture goals:

- A Rust tool interface with a strict allowlist of actions.
- Read-only tools by default; destructive or modifying actions require confirmation.
- Provider-agnostic model connector so users are not locked to one AI provider.
- Optional local-model support if practical.
- No transmission of manga page images, archive contents, or private library metadata without explicit user consent.
- Clear activity log showing what the agent accessed and changed.

The agent is planned as an optional layer. Core reading, import, and progress tracking must work without an AI connection.

### 10. Desktop Polish and Platform Support

- [ ] Finalise the Japanese editorial design system across every screen.
- [ ] Native-feeling window chrome and reliable DPI handling.
- [ ] Accessibility and keyboard navigation audit.
- [ ] Windows installer and portable build.
- [ ] Linux packaging.
- [ ] macOS packaging and native integration.
- [ ] Crash recovery, diagnostics, and update strategy.
- [ ] Performance profiling on large collections and high-resolution scans.

A mobile companion may be considered after the desktop reader and synchronisation protocol are stable.

## Privacy and ownership

KOTODAMA follows a local-first model:

- Manga files stay where the user stores them.
- Reading progress and preferences are stored locally by default.
- Internet access is not required for ordinary reading.
- Remote sync and Telegram are optional.
- AI integrations must use explicit permissions and transparent data disclosure.
- Page images are not sent to GLOW, Telegram, or the sync service by default.
- Users should be able to export or back up their library metadata.

Third-party services, model providers, and Telegram have their own privacy policies. Any future integration must explain what metadata leaves the device before the user enables it.

## Performance and memory

Memory use is an active optimisation area. The reader is designed around bounded queues and caches so large volumes and libraries do not cause unbounded memory growth.

| Measurement | Value |
|---|---:|
| **Current reported RAM usage** | **58.6 MB** |
| **Planned optimisation target** | **30 MB or less** |

The 30 MB figure is a **future target**, not a result already achieved. Actual memory use depends on the operating system, renderer, display, open volume, image dimensions, and measurement method. See [PERFORMANCE_TESTING_0.3.9.md](PERFORMANCE_TESTING_0.3.9.md) for a repeatable comparison protocol.

## Build from source

### Requirements

- Rust stable toolchain with the 2024 Edition.
- Windows 10/11, Linux, or macOS.
- On Windows with the MSVC toolchain: Microsoft C++ Build Tools and a Windows SDK.
- Git.

Install Rust using [rustup](https://rustup.rs/).

### Clone the source

Clone the repository and build the application directly from the tracked Rust source tree:

    git clone https://github.com/raynottt/kotodama.git
    cd kotodama
    cargo build --release

### Format, check, test, and run

```bash
# Verify formatting
cargo fmt --all -- --check

# Check compilation and run tests
cargo check --locked
cargo test --locked

# Run in development mode
cargo run --locked

# Build an optimised release binary
cargo build --release --locked
```

The first build downloads dependencies. Subsequent builds reuse Cargo's build cache and only rebuild changed crates and project code.

The release executable is located at:

- **Windows:** `target/release/kotodama.exe`
- **Linux / macOS:** `target/release/kotodama`

### Alternative renderer

For the renderer A/B build:

```bash
cargo build --release --locked --features glow-renderer
```

The default build remains WGPU. The optional `glow-renderer` feature is provided for comparison.

### Platform support

Windows, Linux, and macOS are target desktop platforms. Packaging, native integration, and release verification are still evolving; listing a target platform does not mean that every platform build has been independently certified for production.

## Controls

| Action | Shortcut |
|---|---|
| Next page / spread | `Right Arrow`, `Space`, `Page Down` |
| Previous page / spread | `Left Arrow`, `Page Up` |
| Toggle reader HUD | Mouse click / middle click |
| Zoom | `Ctrl` + mouse wheel |
| Exit reader / back | `Escape` |
| Fullscreen | `F11` |

Exact shortcuts may evolve; the in-app shortcut reference is authoritative for a given build.

## Contributing and security

Contributions, reproducible bug reports, and thoughtful feature suggestions are welcome.

- Read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request.
- Use the repository's issue templates for [bug reports](https://github.com/raynottt/kotodama/issues/new/choose) and feature requests.
- Read [SECURITY.md](SECURITY.md) before reporting a vulnerability. Please do not post exploit details in public issues.
- See [SUPPORT.md](SUPPORT.md) for help and troubleshooting.
- See [ACCESSIBILITY.md](ACCESSIBILITY.md) for the current accessibility notes and feedback process.

## Development tools and AI assistance

KOTODAMA is developed with assistance from **Antigravity** and **OpenAI Codex**. These tools are used as part of the development workflow and may assist with implementation, refactoring, debugging, testing, and documentation.

**Some code and documentation in this repository may be AI-generated or AI-assisted.** Codex is also used to prepare and create commits for the repository.

AI assistance does not replace review, testing, or responsibility for the code. Tool-assisted changes should be validated like any other contribution. See [AI_DISCLOSURE.md](AI_DISCLOSURE.md) for the project's AI-assistance disclosure.

## License

KOTODAMA source code is distributed under the **MIT License**. See [LICENSE](LICENSE) for the full text.

Third-party libraries, fonts, artwork, and audio assets may have separate terms. The MIT licence for the code should not be assumed to cover bundled media; see [ASSETS.md](ASSETS.md) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) before redistributing those files.

---

<div align="center">

**KOTODAMA — 言霊**

*Every story has a soul.*

A quiet place for stories.

</div>
