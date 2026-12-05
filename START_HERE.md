# MatchPay — jury package

## Run now

**Linux x86-64 with glibc ≥ 2.38, no development tools or Internet required:**

```bash
./run.sh
```

Open **http://127.0.0.1:8000**, choose **Charger la démo**, then **Démo guidée**. Stop with `Ctrl-C`.

The complete exploration script, architecture and test maps, API commands, AI-review prompt, limitations and troubleshooting are in **`README.md`**. AI-assisted reviewers should begin with **`AGENTS.md`**, then verify the linked source and tests.

## Other systems

The included executable is not a Windows/macOS binary. From this extracted source, use:

```bash
make docker-rust
```

## Integrity and validation

```bash
sha256sum -c RELEASE_MANIFEST.sha256
python3 scripts/smoke_jury.py   # stdlib only; uses a fresh temporary database
```

All supplied data is **synthetic**. No cloud AI, external API or CDN is required. Optional LAN inference is disabled. MatchPay proposes matches; a human approves them before ERP export.

The archive intentionally contains no Git metadata, dependency folders, compiler output, caches, runtime database/WAL files, generated keys or private samples. The compiled web app, Linux binary, source, tests, demo/evaluation data and VPS text/JSON evidence are included.
