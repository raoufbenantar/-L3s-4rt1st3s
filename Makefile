# MatchPay — one-command demo. Requires Python 3.11+ and Node 22.17+ (or only Docker: `make docker`).
PY      ?= python3
VENV    := .venv
BIN     := $(VENV)/bin
PORT    ?= 8000
CARGO   ?= cargo

.PHONY: help setup data train eval all-eval test web demo serve docker rust-test rust-serve rust-demo docker-rust jury

help:
	@echo "make demo      install, build and start MatchPay on http://localhost:$(PORT)"
	@echo "make test      run the test suite"
	@echo "make eval      re-run the held-out evaluation (writes eval/results.md)"
	@echo "make all-eval  regenerate data, retrain on set A, evaluate on set B"
	@echo "make docker    same demo, inside Docker"
	@echo "make rust-demo build the web app and start the Rust backend"
	@echo "make rust-test run the complete Rust workspace tests"
	@echo "make docker-rust run the Rust backend + web app inside Docker"
	@echo "make jury        build and package the clean binary + source jury ZIP"

$(BIN)/python:
	$(PY) -m venv $(VENV)
	$(BIN)/pip install -q --upgrade pip
	$(BIN)/pip install -q -r requirements.txt

web/node_modules:
	cd web && npm ci --no-audit --no-fund

setup: $(BIN)/python web/node_modules

data: $(BIN)/python
	$(BIN)/python -m eval.generate --set dev_A  --out data/dev_A
	$(BIN)/python -m eval.generate --set test_B --out data/test_B
	$(BIN)/python -m eval.generate --set demo   --out data/demo
	$(BIN)/python -m eval.generate --set demo2  --out data/demo2 --profile semicolon_fr
	$(BIN)/python -m eval.generate --set test_C --out data/test_C
	$(BIN)/python -m eval.make_inbox

train: $(BIN)/python
	$(BIN)/python -m eval.train

eval: $(BIN)/python
	$(BIN)/python -m eval.evaluate > /dev/null && echo "wrote eval/results.md"

all-eval: data train eval

test: $(BIN)/python
	MATCHPAY_DB=$$(mktemp -d)/test.db $(BIN)/python -m pytest -q tests

web: web/node_modules
	cd web && npm run build

serve: $(BIN)/python
	@echo "MatchPay on http://localhost:$(PORT)  (Ctrl-C to stop)"
	$(BIN)/uvicorn matchpay.api:app --host 127.0.0.1 --port $(PORT)

demo: setup web serve

docker:
	docker build -t matchpay .
	docker run --rm -p $(PORT):8000 matchpay

rust-test:
	cd backend && $(CARGO) test --workspace

rust-serve:
	@echo "MatchPay Rust backend on http://localhost:$(PORT)  (Ctrl-C to stop)"
	cd backend && MATCHPAY_ROOT=$(CURDIR) MATCHPAY_PORT=$(PORT) $(CARGO) run -p matchpay-server

rust-demo: web rust-serve

docker-rust:
	docker build -f Dockerfile.rust -t matchpay-rust .
	docker run --rm -p $(PORT):8000 matchpay-rust

jury: web
	cd backend && $(CARGO) build --release -p matchpay-server
	$(PY) scripts/package_jury.py
