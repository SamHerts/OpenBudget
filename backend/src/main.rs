use std::net::SocketAddr;

use tracing_subscriber::EnvFilter;

use homebudget::api::build_router;
use homebudget::config::AppConfig;
use homebudget::db::init_db;
use homebudget::watcher::spawn_inbox_watcher;
use homebudget::AppState;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = dotenvy::dotenv();

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("homebudget=info,tower_http=info")),
        )
        .init();

    let config = AppConfig::from_env();
    let pool = init_db(&config).await?;

    spawn_inbox_watcher(pool.clone(), config.clone());

    let addr: SocketAddr = format!("{}:{}", config.host, config.port).parse()?;
    let state = AppState::new(pool, config.clone());
    let app = build_router(state);

    tracing::info!(
        address = %addr,
        data_dir = %config.data_dir.display(),
        inbox_dir = %config.inbox_dir().display(),
        "HomeBudget server listening"
    );

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}
