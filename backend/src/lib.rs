pub mod api;
pub mod auth;
pub mod config;
pub mod date_util;
pub mod db;
pub mod error;
pub mod parsers;
pub mod providers;
pub mod rules;
pub mod services;
pub mod watcher;

use std::sync::Arc;

use sqlx::SqlitePool;
use tokio::sync::RwLock;

use crate::config::AppConfig;
use crate::services::ai::gemini::GeminiModelCache;

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub config: AppConfig,
    pub http_client: reqwest::Client,
    pub gemini_cache: Arc<RwLock<Option<GeminiModelCache>>>,
}

impl AppState {
    pub fn new(pool: SqlitePool, config: AppConfig) -> Self {
        let http_client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(120))
            .build()
            .expect("building reqwest client");
        Self {
            pool,
            config,
            http_client,
            gemini_cache: Arc::new(RwLock::new(None)),
        }
    }
}
