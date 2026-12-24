use crate::cache::TtlCache;
use crate::config::Config;
use crate::models::{ExtractedStream, UserSession};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use hmac::{Hmac, Mac};
use reqwest::Client;
use sha2::Sha256;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{RwLock, Semaphore};

type HmacSha256 = Hmac<Sha256>;

pub const SESSION_COOKIE_NAME: &str = "youtoo_session";

pub struct AppState {
    pub config: Config,
    pub http: Client,
    pub stream_http: Client,
    pub feed_cache: TtlCache<serde_json::Value>,
    pub stream_cache: TtlCache<ExtractedStream>,
    pub sessions: RwLock<HashMap<String, UserSession>>,
    pub oauth_states: RwLock<HashMap<String, Instant>>,
    pub ytdlp_semaphore: Semaphore,
}

impl AppState {
    pub fn new(config: Config) -> Arc<Self> {
        let ua = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
        let http = Client::builder()
            .user_agent(ua)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(20))
            .build()
            .expect("Failed to initialize HTTP client");

        let stream_http = Client::builder()
            .user_agent(ua)
            .local_address(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
            .connect_timeout(Duration::from_secs(10))
            .pool_max_idle_per_host(16)
            .build()
            .expect("Failed to initialize streaming HTTP client");

        Arc::new(Self {
            config,
            http,
            stream_http,
            feed_cache: TtlCache::new(Duration::from_secs(480)),
            stream_cache: TtlCache::new(Duration::from_secs(3600)),
            sessions: RwLock::new(HashMap::new()),
            oauth_states: RwLock::new(HashMap::new()),
            ytdlp_semaphore: Semaphore::new(1),
        })
    }

    pub fn encode_session_cookie(&self, session: &UserSession) -> Option<String> {
        let json_bytes = serde_json::to_vec(session).ok()?;
        let payload = URL_SAFE_NO_PAD.encode(json_bytes);
        let mut mac = HmacSha256::new_from_slice(self.config.session_secret.as_bytes()).ok()?;
        mac.update(payload.as_bytes());
        let signature = hex::encode(mac.finalize().into_bytes());
        Some(format!("{}.{}", payload, signature))
    }

    pub fn decode_session_cookie(&self, cookie_val: &str) -> Option<UserSession> {
        let (payload, sig_hex) = cookie_val.split_once('.')?;
        let sig_bytes = hex::decode(sig_hex).ok()?;
        let mut mac = HmacSha256::new_from_slice(self.config.session_secret.as_bytes()).ok()?;
        mac.update(payload.as_bytes());
        mac.verify_slice(&sig_bytes).ok()?;
        let json_bytes = URL_SAFE_NO_PAD.decode(payload).ok()?;
        serde_json::from_slice::<UserSession>(&json_bytes).ok()
    }

    pub async fn get_session_from_headers(
        &self,
        headers: &axum::http::HeaderMap,
    ) -> Option<UserSession> {
        let cookie_header = headers.get(axum::http::header::COOKIE)?.to_str().ok()?;
        for part in cookie_header.split(';') {
            let trimmed = part.trim();
            if let Some(val) = trimmed.strip_prefix(&format!("{}=", SESSION_COOKIE_NAME)) {
                if let Some(session) = self.decode_session_cookie(val) {
                    let sessions = self.sessions.read().await;
                    if let Some(refreshed) = sessions.get(&session.id) {
                        if refreshed.expires_at > session.expires_at {
                            return Some(refreshed.clone());
                        }
                    }
                    return Some(session);
                }
            }
        }
        None
    }
}
