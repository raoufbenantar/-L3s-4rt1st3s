#!/usr/bin/env python3
"""Build a clean, self-contained MatchPay jury ZIP from the current working tree."""

from __future__ import annotations

import argparse
import hashlib
import os
from pathlib import Path, PurePosixPath
import stat
import zipfile

ROOT = Path(__file__).resolve().parents[1]
ARCHIVE_ROOT = "matchpay-jury"
DEFAULT_OUTPUT = ROOT / "release" / "matchpay-jury-linux-x86_64.zip"

TOP_LEVEL_FILES = {
    "AGENTS.md",
    ".dockerignore",
    ".gitignore",
    "Dockerfile",
    "Dockerfile.rust",
    "Makefile",
    "README.md",
    "START_HERE.md",
    "Technical_project_file.pdf",
    "requirements.txt",
    "run.sh",
}
SOURCE_DIRS = ("backend", "config", "data", "docs", "eval", "matchpay", "models", "scripts", "tests", "web")
EXCLUDED_PARTS = {
    ".git",
    ".pytest_cache",
    ".slim",
    ".svelte-kit",
    ".superpowers",
    ".venv",
    "__pycache__",
    "node_modules",
    "release",
    "target",
}
EXCLUDED_SUFFIXES = {".db", ".db-shm", ".db-wal", ".key", ".pyc", ".pyo"}
REQUIRED_RUNTIME = (
    "bin/matchpay",
    "config/company_demo.yaml",
    "config/platform.yaml",
    "data/demo/statement.csv",
    "data/demo/truth.csv",
    "data/demo2/statement.csv",
    "data/vps-inbox/Banque/releve_decembre_compte001.csv",
    "README.md",
    "eval/results.json",
    "eval/vps/build/truth_remote.json",
    "eval/vps/logs/live-test-20261205-021145.log",
    "models/bank_match.json",
    "run.sh",
    "scripts/smoke_jury.py",
    "web/build/200.html",
)


def included(path: Path) -> bool:
    rel = path.relative_to(ROOT)
    if any(part in EXCLUDED_PARTS for part in rel.parts):
        return False
    if rel.parts[:2] == ("data", "generated") or rel.parts[:2] == ("docs", "brand"):
        return False
    if path.suffix in EXCLUDED_SUFFIXES or any(str(path).endswith(s) for s in EXCLUDED_SUFFIXES):
        return False
    if path.is_symlink() or not path.is_file():
        return False
    return True


def source_files() -> list[tuple[Path, str]]:
    files: list[tuple[Path, str]] = []
    for name in sorted(TOP_LEVEL_FILES):
        path = ROOT / name
        if included(path):
            files.append((path, name))
    for directory in SOURCE_DIRS:
        for path in sorted((ROOT / directory).rglob("*")):
            if included(path):
                files.append((path, path.relative_to(ROOT).as_posix()))
    binary = ROOT / "backend/target/release/matchpay"
    if not binary.is_file():
        raise SystemExit("Missing release binary; run `make jury` or `cargo build --release -p matchpay-server` in backend/")
    files.append((binary, "bin/matchpay"))
    return files


def digest(path: Path) -> str:
    hasher = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1024 * 1024), b""):
            hasher.update(block)
    return hasher.hexdigest()


def validate_names(names: set[str]) -> None:
    missing = sorted(set(REQUIRED_RUNTIME) - names)
    if missing:
        raise SystemExit("Archive would be incomplete: " + ", ".join(missing))
    for name in names:
        path = PurePosixPath(name)
        if path.is_absolute() or ".." in path.parts:
            raise SystemExit(f"Unsafe archive path: {name}")
        lowered = name.lower()
        if any(part in EXCLUDED_PARTS for part in path.parts) or lowered.endswith(tuple(EXCLUDED_SUFFIXES)):
            raise SystemExit(f"Excluded artifact in archive: {name}")


def build(output: Path) -> None:
    files = source_files()
    names = {arcname for _, arcname in files}
    validate_names(names)
    if len(names) != len(files):
        raise SystemExit("Duplicate archive paths detected")

    output.parent.mkdir(parents=True, exist_ok=True)
    manifest = "".join(f"{digest(path)}  {arcname}\n" for path, arcname in sorted(files, key=lambda item: item[1]))
    with zipfile.ZipFile(output, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for path, arcname in sorted(files, key=lambda item: item[1]):
            info = zipfile.ZipInfo.from_file(path, f"{ARCHIVE_ROOT}/{arcname}")
            mode = stat.S_IMODE(path.stat().st_mode)
            if arcname in {"run.sh", "bin/matchpay", "scripts/package_jury.py", "scripts/smoke_jury.py"}:
                mode |= stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH
            info.external_attr = (mode & 0xFFFF) << 16
            info.compress_type = zipfile.ZIP_DEFLATED
            info._compresslevel = 9
            archive.writestr(info, path.read_bytes())
        archive.writestr(f"{ARCHIVE_ROOT}/RELEASE_MANIFEST.sha256", manifest)

    with zipfile.ZipFile(output) as archive:
        bad = archive.testzip()
        if bad:
            raise SystemExit(f"ZIP CRC validation failed: {bad}")
        archived = {name.removeprefix(f"{ARCHIVE_ROOT}/") for name in archive.namelist()}
        validate_names(archived - {"RELEASE_MANIFEST.sha256"})
        launcher = archive.getinfo(f"{ARCHIVE_ROOT}/run.sh")
        if not (launcher.external_attr >> 16) & stat.S_IXUSR:
            raise SystemExit("run.sh lost its executable bit")

    checksum = digest(output)
    output.with_suffix(output.suffix + ".sha256").write_text(f"{checksum}  {output.name}\n", encoding="utf-8")
    print(f"Archive: {output}")
    print(f"Files: {len(files) + 1}")
    print(f"Size: {output.stat().st_size / (1024 * 1024):.1f} MiB")
    print(f"SHA-256: {checksum}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=DEFAULT_OUTPUT)
    args = parser.parse_args()
    os.chdir(ROOT)
    build(args.output.resolve())


if __name__ == "__main__":
    main()
