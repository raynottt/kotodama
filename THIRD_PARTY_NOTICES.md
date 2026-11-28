# Third-party notices

The KOTODAMA application code is distributed under the MIT License in [LICENSE](LICENSE). Third-party crates, platform components, and bundled media may carry separate copyright and licence terms. The project MIT licence does not automatically relicense those components.

## Direct Rust dependencies

The direct dependencies are declared in [Cargo.toml](Cargo.toml), with resolved versions recorded in [Cargo.lock](Cargo.lock).

| Crate | Purpose in KOTODAMA | Upstream project |
| --- | --- | --- |
| `bytemuck` | Typed data casting used by graphics/data code | [bytemuck](https://crates.io/crates/bytemuck) |
| `eframe` | Native desktop application framework and egui integration | [egui / eframe](https://github.com/emilk/egui) |
| `image` | Raster image decoding | [image-rs](https://github.com/image-rs/image) |
| `memmap2` | Memory-mapped file access | [memmap2](https://github.com/RazrFalcon/memmap2) |
| `mimalloc` | Optional application allocator integration | [mimalloc-rust](https://github.com/purpleprotocol/mimalloc_rust) |
| `rfd` | Native file and folder dialogs | [rfd](https://github.com/PolyMeilex/rfd) |
| `rodio` | Local audio playback | [rodio](https://github.com/RustAudio/rodio) |
| `serde` / `serde_json` | Serialization and JSON persistence | [Serde](https://github.com/serde-rs/serde) |
| `zip` | CBZ / ZIP archive access | [zip-rs](https://github.com/zip-rs/zip) |

This is a direct-dependency index, not a complete bill of materials. The resolved dependency graph also includes transitive crates and platform-specific components. Before redistributing a build, review the applicable licence metadata and notice files for every dependency resolved by the corresponding `Cargo.lock`.

## Bundled media

The repository includes `assets/page-flip-sound.mp3`. Its original source, author attribution, and redistribution licence were not included with the supplied asset. See [ASSETS.md](ASSETS.md). Do not assume that the MIT licence for the Rust source grants redistribution rights for this audio file.

## Redistribution checklist

- Preserve the copyright and licence notices required by each dependency.
- Include third-party notices in packaged distributions where the relevant licences require them.
- Review platform-specific libraries and runtime components included in a release.
- Confirm the provenance and redistribution terms of bundled fonts, icons, artwork, and audio.
- Do not describe third-party assets as MIT-licensed unless their own licence grants that permission.

This document is a maintenance summary, not legal advice. The exact versions and licensing obligations of a release must be checked against the packages actually shipped.
