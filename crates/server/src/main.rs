mod api;
mod db;
mod state;

use anyhow::Context;
use std::net::SocketAddr;
use tracing_subscriber::EnvFilter;

use crate::{db::Db, state::AppState};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,janus_server=debug")))
        .init();

    let db_url = std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite:./data/janus-swarm.db?mode=rwc".to_string());
    if let Some(parent) = std::path::Path::new(db_url.trim_start_matches("sqlite:").trim_end_matches("?mode=rwc")).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).ok();
        }
    }
    let db = Db::connect(&db_url).await?;
    db.migrate().await.context("migrations")?;

    let admin_token = std::env::var("ADMIN_TOKEN").ok().filter(|s| !s.is_empty());
    if admin_token.is_none() {
        tracing::warn!("ADMIN_TOKEN not set; API auth is disabled (local dev only)");
    }
    let state = AppState::new(db, admin_token);

    let app = api::router(state.clone());

    let host = std::env::var("HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
    let port: u16 = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8080);
    let addr: SocketAddr = format!("{host}:{port}").parse().context("parse addr")?;
    tracing::info!("janus-swarm listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).with_graceful_shutdown(shutdown()).await?;
    Ok(())
}

async fn shutdown() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutdown signal received");
}
