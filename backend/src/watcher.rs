use std::time::Duration;

use sqlx::SqlitePool;
use tokio::time;

use crate::config::AppConfig;
use crate::error::AppError;
use crate::services::ingestion::ingest_file_bytes;

const SUPPORTED_EXTS: &[&str] = &["pdf", "csv", "ofx", "qfx", "txt"];

/// Scan `<data_dir>/inbox` once and stage any newly dropped documents.
pub async fn scan_inbox_once(pool: &SqlitePool, config: &AppConfig) -> anyhow::Result<usize> {
    let inbox_dir = config.inbox_dir();
    if !inbox_dir.exists() {
        return Ok(0);
    }

    let mut entries = tokio::fs::read_dir(&inbox_dir).await?;
    let mut processed = 0usize;

    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(filename) = path.file_name().and_then(|n| n.to_str()).map(ToString::to_string)
        else {
            continue;
        };
        if filename.starts_with('.') {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_lowercase)
            .unwrap_or_default();
        if !SUPPORTED_EXTS.contains(&ext.as_str()) {
            continue;
        }

        let bytes = match tokio::fs::read(&path).await {
            Ok(b) if !b.is_empty() => b,
            _ => continue,
        };

        match ingest_file_bytes(pool, config, &filename, &bytes, "watched_folder", None).await {
            Ok(doc) => {
                tracing::info!(
                    doc_id = %doc.id,
                    filename = %filename,
                    kind = %doc.document_kind,
                    "Ingested file from watched inbox folder"
                );
                let _ = tokio::fs::remove_file(&path).await;
                processed += 1;
            }
            Err(AppError::Conflict(_)) => {
                tracing::info!(filename = %filename, "Duplicate file in watched inbox; removing");
                let _ = tokio::fs::remove_file(&path).await;
            }
            Err(err) => {
                tracing::warn!(filename = %filename, error = %err, "Failed ingesting watched inbox file");
                let err_dir = inbox_dir.join("_errors");
                let _ = tokio::fs::create_dir_all(&err_dir).await;
                let _ = tokio::fs::rename(&path, err_dir.join(&filename)).await;
            }
        }
    }

    Ok(processed)
}

pub fn spawn_inbox_watcher(pool: SqlitePool, config: AppConfig) {
    let interval_secs = config.watch_interval_secs.max(2);
    tokio::spawn(async move {
        let mut ticker = time::interval(Duration::from_secs(interval_secs));
        loop {
            ticker.tick().await;
            if let Err(err) = scan_inbox_once(&pool, &config).await {
                tracing::warn!(error = %err, "Watched inbox folder scan failed");
            }
        }
    });
}
