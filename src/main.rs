mod cache;
mod config;
mod error;
mod models;
mod routes;
mod services;
mod state;

use crate::config::Config;
use crate::state::AppState;
use axum::{
    routing::{get, post},
    Router,
};
use std::net::SocketAddr;
use tower_http::{
    compression::CompressionLayer,
    cors::CorsLayer,
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};
use tracing::{info, warn};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() {
    let _ = dotenvy::dotenv();

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "youtoo=info,tower_http=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let config = Config::from_env();
    let port = config.port;

    match services::ytdlp::check_version(&config.ytdlp_path).await {
        Ok(ver) => info!("yt-dlp ready: {}", ver),
        Err(err) => warn!("yt-dlp check warning: {}", err),
    }

    if let Some(ref cookies) = config.ytdlp_cookies_path {
        info!("yt-dlp cookies loaded from {}", cookies);
    }

    if !config.youtube_api_configured() {
        warn!("YOUTUBE_API_KEY is not set; search will fall back to yt-dlp");
    }
    if !config.oauth_configured() {
        warn!("Google OAuth2 is not set; running in guest mode");
    }

    let app_state = AppState::new(config);

    let api_routes = Router::new()
        .route("/api/me", get(routes::auth::me))
        .route("/api/health", get(routes::admin::health))
        .route("/api/admin/update-ytdlp", post(routes::admin::update_ytdlp))
        .route("/api/feed/home", get(routes::feed::home))
        .route("/api/feed/trending", get(routes::feed::trending))
        .route("/api/feed/subscriptions", get(routes::feed::subscriptions))
        .route("/api/search", get(routes::feed::search))
        .route("/api/suggest", get(routes::feed::suggest))
        .route("/api/video/{id}", get(routes::feed::video_detail))
        .route("/api/library", get(routes::feed::library))
        .route("/api/stream/{id}", get(routes::stream::get_stream))
        .route("/api/proxy/{id}", get(routes::stream::proxy_stream));

    let auth_routes = Router::new()
        .route("/auth/login", get(routes::auth::login))
        .route("/auth/callback", get(routes::auth::callback))
        .route("/auth/logout", post(routes::auth::logout));

    let static_service = ServeDir::new("static")
        .append_index_html_on_directories(true)
        .fallback(ServeFile::new("static/index.html"));

    let app = Router::new()
        .merge(api_routes)
        .merge(auth_routes)
        .fallback_service(static_service)
        .layer(CompressionLayer::new())
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(app_state);

    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    info!("YouToo server listening on http://{}", addr);

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("Failed to bind TCP listener");

    axum::serve(listener, app)
        .await
        .expect("Server error");
}
