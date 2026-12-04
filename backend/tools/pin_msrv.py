#!/usr/bin/env python3
"""Pin transitive crates to versions that build with the system toolchain (rustc/cargo 1.75).

Cargo 1.75 has no rust-version-aware resolver, so `cargo generate-lockfile` picks the newest
crates, some of which need Cargo features or a rustc newer than 1.75. This loop asks cargo to
fetch; on each failure it reads the offending crate from the error, looks up the sparse-index
cache for the newest version of that crate whose `rust_version` is <= 1.75 (same major line),
and runs `cargo update -p name@ver --precise <older>`. Repeat until `cargo fetch` succeeds.
"""
import json
import pathlib
import re
import subprocess
import sys

MSRV = (1, 75)
INDEX = next(pathlib.Path.home().glob(".cargo/registry/index/index.crates.io-*")) / ".cache"


def index_entries(name: str) -> list[dict]:
    n = name.lower()
    sub = {1: "1", 2: "2", 3: f"3/{n[0]}"}.get(len(n), f"{n[:2]}/{n[2:4]}")
    p = INDEX / sub / n
    if not p.exists():
        subprocess.run(["cargo", "search", name, "--limit", "1"], capture_output=True)
    raw = p.read_bytes() if p.exists() else b""
    out = []
    for chunk in raw.split(b"\x00"):
        chunk = chunk.strip()
        if chunk.startswith(b"{"):
            try:
                out.append(json.loads(chunk))
            except ValueError:
                pass
    return out


def vtuple(v: str):
    core = v.split("+")[0].split("-")[0]
    return tuple(int(x) for x in core.split("."))


def line_key(v):
    t = vtuple(v)
    return t[:2] if t[0] == 0 else t[:1]


def best(name: str, bad: str) -> str | None:
    cands = []
    for e in index_entries(name):
        v = e.get("vers", "")
        if "-" in v or e.get("yanked"):
            continue
        if line_key(v) != line_key(bad) or vtuple(v) >= vtuple(bad):
            continue
        rv = e.get("rust_version")
        if rv and vtuple(rv)[:2] > MSRV:
            continue
        cands.append(v)
    return max(cands, key=vtuple) if cands else None


def main():
    for _ in range(80):
        r = subprocess.run(["cargo", "fetch"], capture_output=True, text=True)
        if r.returncode == 0:
            r2 = subprocess.run(["cargo", "check", "--workspace", "--all-targets"], capture_output=True, text=True)
            m = re.search(r"package `([\w-]+) v([\d.]+)` cannot be built because it requires rustc", r2.stderr)
            if not m:
                print("dependencies resolve and check on rustc 1.75" if r2.returncode == 0 else r2.stderr[-3000:])
                return
            name, ver = m.groups()
        else:
            m = re.search(r"registry/src/[^/]+/([A-Za-z0-9_-]+)-(\d+\.\d+\.\d+[^/]*)/Cargo.toml", r.stderr)
            if not m:
                print(r.stderr[-3000:])
                sys.exit(1)
            name, ver = m.groups()
        target = best(name, ver)
        if not target:
            print(f"no compatible version for {name} {ver}; pin its dependent instead")
            print(r.stderr[-1500:])
            sys.exit(1)
        u = subprocess.run(["cargo", "update", "-p", f"{name}@{ver}", "--precise", target], capture_output=True, text=True)
        print(f"{name} {ver} -> {target}", "" if u.returncode == 0 else u.stderr.strip().splitlines()[-1])
        if u.returncode != 0:
            sys.exit(1)
    print("gave up after 80 rounds")


if __name__ == "__main__":
    main()
