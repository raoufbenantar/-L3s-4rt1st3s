#![forbid(unsafe_code)]

use matchpay_server::{app_with, repo_root};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "matchpay=info,tower_http=info".into()),
        )
        .init();
    let root = repo_root();
    let database = std::env::var_os("MATCHPAY_DB")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| root.join("data/matchpay.db"));
    let host = std::env::var("MATCHPAY_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let port = std::env::var("MATCHPAY_PORT")
        .or_else(|_| std::env::var("PORT"))
        .unwrap_or_else(|_| "8000".into());
    let address = format!("{host}:{port}");
    let listener = tokio::net::TcpListener::bind(&address).await?;
    tracing::info!(%address, ?database, "MatchPay local backend listening");
    let platform =
        matchpay_core::platform::PlatformConfig::load(&root.join("config/platform.yaml"))?;
    let (router, state) = app_with(root, database, platform)?;
    let system1 = state.enterprise.inference.system1.clone();
    if system1.enabled() {
        // Warm System 1 at boot so the first real decision does not hit a cold start.
        tokio::spawn(async move {
            match system1.warmup().await {
                Ok(()) => tracing::info!("System 1 warmed up"),
                Err(e) => {
                    tracing::warn!(error = %e, "System 1 warmup failed; rules fallback active")
                }
            }
        });
    }
    axum::serve(listener, router).await?;
    Ok(())
}
