use std::env;

#[derive(Clone, Debug)]
pub struct Config {
    pub port: u16,
    pub youtube_api_key: String,
    pub google_client_id: String,
    pub google_client_secret: String,
    pub google_redirect_uri: String,
    pub session_secret: String,
    pub default_region: String,
    pub ytdlp_path: String,
    pub ytdlp_cookies_path: Option<String>,
}

impl Config {
    pub fn from_env() -> Self {
        let port = env::var("PORT")
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .unwrap_or(3000);
        let youtube_api_key = env::var("YOUTUBE_API_KEY").unwrap_or_default();
        let google_client_id = env::var("GOOGLE_CLIENT_ID").unwrap_or_default();
        let google_client_secret = env::var("GOOGLE_CLIENT_SECRET").unwrap_or_default();
        let google_redirect_uri = env::var("GOOGLE_REDIRECT_URI")
            .unwrap_or_else(|_| format!("http://localhost:{}/auth/callback", port));
        let session_secret = env::var("SESSION_SECRET")
            .unwrap_or_else(|_| "youtoo-dev-session-secret-change-me".to_string());
        let default_region = env::var("DEFAULT_REGION").unwrap_or_else(|_| "VN".to_string());
        let ytdlp_path = resolve_ytdlp_path(env::var("YTDLP_PATH").unwrap_or_else(|_| "yt-dlp".to_string()));
        let ytdlp_cookies_path = resolve_cookies_path();

        Self {
            port,
            youtube_api_key,
            google_client_id,
            google_client_secret,
            google_redirect_uri,
            session_secret,
            default_region,
            ytdlp_path,
            ytdlp_cookies_path,
        }
    }

    pub fn oauth_configured(&self) -> bool {
        !self.google_client_id.is_empty() && !self.google_client_secret.is_empty()
    }

    pub fn youtube_api_configured(&self) -> bool {
        !self.youtube_api_key.is_empty()
    }
}

fn resolve_ytdlp_path(configured: String) -> String {
    if configured != "yt-dlp" {
        return configured;
    }
    if let Ok(local_app_data) = env::var("LOCALAPPDATA") {
        let winget_root = std::path::Path::new(&local_app_data)
            .join("Microsoft")
            .join("WinGet")
            .join("Packages");
        if let Ok(entries) = std::fs::read_dir(&winget_root) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                if name.to_string_lossy().starts_with("yt-dlp.yt-dlp") {
                    let candidate = entry.path().join("yt-dlp.exe");
                    if candidate.exists() {
                        return candidate.to_string_lossy().to_string();
                    }
                }
            }
        }
    }
    configured
}

fn resolve_cookies_path() -> Option<String> {
    use base64::Engine;

    if let Ok(b64) = env::var("YTDLP_COOKIES_B64") {
        let trimmed = b64.trim();
        if !trimmed.is_empty() {
            if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(trimmed) {
                let target = env::temp_dir().join("youtoo_cookies.txt");
                if std::fs::write(&target, bytes).is_ok() {
                    return Some(target.to_string_lossy().to_string());
                }
            }
        }
    }

    if let Ok(path) = env::var("YTDLP_COOKIES_PATH") {
        let trimmed = path.trim();
        if !trimmed.is_empty() && std::path::Path::new(trimmed).exists() {
            return Some(trimmed.to_string());
        }
    }

    for candidate in ["/etc/secrets/cookies.txt", "cookies.txt"] {
        if std::path::Path::new(candidate).exists() {
            return Some(candidate.to_string());
        }
    }

    None
}
