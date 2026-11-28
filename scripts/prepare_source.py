#!/usr/bin/env python3
"""Expand the allow-listed files from the supplied KOTODAMA source archive."""
from pathlib import Path
from zipfile import ZipFile
import shutil
import sys

ROOT = Path(__file__).resolve().parents[1]
ARCHIVE = ROOT / "KOTODAMA-source.zip"
ALLOWED = (
    "Cargo.toml",
    "Cargo.lock",
    "src/main.rs",
    "src/motion.rs",
    "assets/page-flip-sound.mp3",
)


def main() -> int:
    if not ARCHIVE.is_file():
        print(f"Source archive not found: {ARCHIVE}", file=sys.stderr)
        return 1

    ROOT_RESOLVED = ROOT.resolve()
    with ZipFile(ARCHIVE) as archive:
        entries = {item.filename: item for item in archive.infolist()}
        missing = sorted(set(ALLOWED) - entries.keys())
        if missing:
            print("Archive is missing required files: " + ", ".join(missing), file=sys.stderr)
            return 1

        for name in ALLOWED:
            target = (ROOT / name).resolve()
            if not target.is_relative_to(ROOT_RESOLVED):
                print(f"Refusing to write outside repository: {name}", file=sys.stderr)
                return 1
            target.parent.mkdir(parents=True, exist_ok=True)
            with archive.open(entries[name]) as source, target.open("wb") as destination:
                shutil.copyfileobj(source, destination)
            print(f"Prepared {name}")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
