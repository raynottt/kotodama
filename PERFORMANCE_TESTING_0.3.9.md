# KOTODAMA 0.3.9 — Performance test protocol

This document describes a repeatable way to compare the default WGPU renderer
with the optional `glow-renderer` build and to record memory use. Results are
meaningful only when the machine, operating system, workload, and measurement
method are recorded.

## Build variants

From the repository root, use the same Rust toolchain and lockfile for both
builds:

```sh
cargo build --release --locked
cargo build --release --locked --features glow-renderer
```

The first command uses the default WGPU renderer. The second enables the
alternative OpenGL renderer.

## Test conditions to record

For each run, record:

- KOTODAMA commit and Rust toolchain version.
- Operating system and version.
- CPU, GPU, and installed memory.
- Renderer variant (WGPU or glow).
- Whether the test is a cold launch or a warm launch.
- The same book/archive and page sequence for every comparison.
- The measurement tool and whether it reports resident memory (RSS), working
  set, or another metric.

## Suggested measurement sequence

1. Close other KOTODAMA instances and start the selected release build.
2. Record idle memory after the main window has settled.
3. Open the same book and wait for the initial spread to finish decoding.
4. Record memory after opening, then while moving forward and backward through
   the same sequence of spreads.
5. Scroll the thumbnail strip and record the peak memory observed.
6. Close the book, return to the library, and record memory again.
7. Repeat the sequence for the other renderer under the same conditions.

Run each variant more than once and report the range as well as the typical
result. Do not compare measurements taken with different workloads or memory
metrics.

## Current project memory note

The project currently reports **58.6 MB** of RAM usage. The planned
optimization target is **30 MB or less**; that target has not been reported as
achieved. The original source archive did not include the measurement machine,
workload, or measurement tool, so 58.6 MB should be treated as a reported
reference value rather than a universal benchmark.
