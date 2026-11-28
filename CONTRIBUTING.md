# Contributing to KOTODAMA

Thanks for taking the time to contribute.

## Before opening an issue

Search existing issues first. For bugs, include the KOTODAMA version, operating
system, steps to reproduce, expected behaviour, actual behaviour, and relevant
logs. Remove usernames, personal paths, manga/archive names, and other private
information from logs or screenshots.

For feature ideas, describe the problem the change would solve and the expected
user-facing behaviour.

## Development setup

Install a stable Rust toolchain with rustfmt, then clone the repository:

```sh
git clone https://github.com/raynottt/kotodama.git
cd kotodama
```

Build and test with the committed lockfile:

```sh
cargo fmt --all -- --check
cargo check --locked
cargo test --locked
cargo run --release --locked
```

For the alternative renderer experiment:

```sh
cargo build --release --locked --features glow-renderer
```

The default renderer remains WGPU. The alternative `glow-renderer` feature is
provided for A/B comparison.

## Pull requests

- Keep changes focused and explain the reason for the change.
- Add or update tests when behaviour changes.
- Keep `Cargo.lock` in sync when dependencies change.
- Do not commit build output, personal settings, private reading data, or
  credentials.
- Describe manual testing and the platforms tested. Do not claim a platform was
  tested unless it was.
- Be explicit about known limitations and any follow-up work.

By submitting a contribution, you agree that it may be distributed under the
repository's MIT licence, subject to the separate asset note in `ASSETS.md`.
