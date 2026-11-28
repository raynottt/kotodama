# Source bundle

The original KOTODAMA 0.3.9 source package supplied for this repository is
preserved as `KOTODAMA-source.zip`. This keeps the supplied project files and
their binary asset intact.

To expand the buildable source tree at the repository root, run:

```sh
python scripts/prepare_source.py
```

The script extracts only the expected project files: `Cargo.toml`,
`Cargo.lock`, `src/main.rs`, `src/motion.rs`, and
`assets/page-flip-sound.mp3`. It does not overwrite the repository README or
metadata files.

Then follow the normal Rust commands in [CONTRIBUTING.md](CONTRIBUTING.md).
