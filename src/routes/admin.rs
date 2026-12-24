use crate::error::AppError;
use crate::services::ytdlp;
use crate::state::AppState;
use axum::{extract::State, Json};
use serde_json::{json, Value};
use std::sync::Arc;

pub async fn update_ytdlp(State(state): State<Arc<AppState>>) -> Result<Json<Value>, AppError> {
    let output = ytdlp::update_ytdlp(&state.config.ytdlp_path).await?;
    Ok(Json(json!({
        "ok": true,
        "output": output
    })))
}

pub async fn health(State(state): State<Arc<AppState>>) -> Json<Value> {
    let ytdlp_version = ytdlp::check_version(&state.config.ytdlp_path).await.ok();
    Json(json!({
        "status": "ok",
        "ytdlp": ytdlp_version,
        "youtube_api_configured": state.config.youtube_api_configured(),
        "oauth_configured": state.config.oauth_configured(),
        "region": state.config.default_region
    }))
}
