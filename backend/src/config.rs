use std::env;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub host: String,
    pub port: u16,
    pub data_dir: PathBuf,
    pub frontend_dir: PathBuf,
    pub cookie_secure: bool,
    pub watch_interval_secs: u64,
    /// Optional explicit AI provider ("disabled" | "gemini" | "openai_compatible")
    pub ai_provider: Option<String>,
    pub gemini_api_key: Option<String>,
    /// Optional explicit override; None = auto-select newest recommended Gemini model per task.
    pub gemini_model_override: Option<String>,
    /// OpenAI-compatible inference base URL (e.g. http://localhost:11434/v1 for Ollama)
    pub openai_base_url: Option<String>,
    /// Optional Bearer API key for OpenAI-compatible servers (empty allowed for local servers)
    pub openai_api_key: Option<String>,
    /// Optional model name for OpenAI-compatible servers (auto-discovered via /models if unset)
    pub openai_model: Option<String>,
}

impl AppConfig {
    pub fn from_env() -> Self {
        let host = env::var("HOMEBUDGET_HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
        let port = env::var("HOMEBUDGET_PORT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(8080);
        let data_dir = env::var("HOMEBUDGET_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("./data"));
        let frontend_dir = env::var("HOMEBUDGET_FRONTEND_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("./frontend/dist"));
        let cookie_secure = env::var("HOMEBUDGET_COOKIE_SECURE")
            .map(|v| matches!(v.to_lowercase().as_str(), "1" | "true" | "yes"))
            .unwrap_or(false);
        let watch_interval_secs = env::var("HOMEBUDGET_WATCH_INTERVAL_SECS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(5);
        let ai_provider = env::var("AI_PROVIDER")
            .ok()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty() && s != "auto");
        let gemini_api_key = env::var("GEMINI_API_KEY")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let gemini_model_override = env::var("GEMINI_MODEL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"));
        let openai_base_url = env::var("OPENAI_BASE_URL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let openai_api_key = env::var("OPENAI_API_KEY")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let openai_model = env::var("OPENAI_MODEL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"));

        Self {
            host,
            port,
            data_dir,
            frontend_dir,
            cookie_secure,
            watch_interval_secs,
            ai_provider,
            gemini_api_key,
            gemini_model_override,
            openai_base_url,
            openai_api_key,
            openai_model,
        }
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("homebudget.db")
    }

    pub fn inbox_dir(&self) -> PathBuf {
        self.data_dir.join("inbox")
    }

    pub fn archive_dir(&self) -> PathBuf {
        self.data_dir.join("archive")
    }
}
