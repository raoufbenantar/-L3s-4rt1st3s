# Stage 1: build the SvelteKit single-page app
FROM node:22.22-slim AS web
WORKDIR /web
COPY web/package.json web/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY web/ ./
RUN npm run build

# Stage 2: Python API serving the built app. No outbound calls at runtime.
FROM python:3.12-slim
WORKDIR /app
ENV PYTHONDONTWRITEBYTECODE=1 PYTHONUNBUFFERED=1 MATCHPAY_DB=/app/data/matchpay.db
COPY requirements.txt ./
RUN pip install --no-cache-dir -r requirements.txt
COPY matchpay/ matchpay/
COPY eval/ eval/
COPY config/ config/
COPY models/ models/
COPY data/demo/ data/demo/
COPY data/demo2/ data/demo2/
COPY data/inbox/ data/inbox/
COPY data/vps-inbox/ data/vps-inbox/
COPY --from=web /web/build web/build
RUN useradd -m matchpay && chown -R matchpay /app
USER matchpay
EXPOSE 8000
CMD ["uvicorn", "matchpay.api:app", "--host", "0.0.0.0", "--port", "8000"]
