use crate::error::AppError;
use crate::models::{FeedResponse, LibraryResponse, SubscriptionsResponse, VideoDetailResponse};
use crate::routes::auth::get_valid_access_token;
use crate::services::youtube;
use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    http::HeaderMap,
    Json,
};
use serde::Deserialize;
use std::collections::HashSet;
use std::sync::Arc;

#[derive(Deserialize)]
pub struct HomeQuery {
    #[serde(rename = "pageToken")]
    pub page_token: Option<String>,
}

#[derive(Deserialize)]
pub struct TrendingQuery {
    pub category: Option<String>,
    #[serde(rename = "pageToken")]
    pub page_token: Option<String>,
}

#[derive(Deserialize)]
pub struct SearchQuery {
    pub q: String,
    #[serde(rename = "pageToken")]
    pub page_token: Option<String>,
}

fn shuffle_videos(items: &mut [crate::models::VideoItem]) {
    let mut seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64 ^ (d.as_secs() << 16))
        .unwrap_or(42);
    let len = items.len();
    for i in (1..len).rev() {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let j = (seed as usize) % (i + 1);
        items.swap(i, j);
    }
}

pub async fn home(
    State(state): State<Arc<AppState>>,
    Query(query): Query<HomeQuery>,
    headers: HeaderMap,
) -> Result<Json<FeedResponse>, AppError> {
    if let Some(ref token) = query.page_token {
        if !token.is_empty() {
            let next_page = youtube::fetch_trending(&state, None, Some(token)).await?;
            return Ok(Json(next_page));
        }
    }

    let categories = ["10", "20", "24", "28", "17"];
    let sec = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as usize)
        .unwrap_or(0);
    let extra_cat = categories[sec % categories.len()];

    let (trending_res, extra_res) = tokio::join!(
        youtube::fetch_trending(&state, None, None),
        youtube::fetch_trending(&state, Some(extra_cat), None)
    );
    let trending = trending_res?;

    let mut combined = Vec::new();
    let mut seen = HashSet::new();
    let mut source = "fresh_mix".to_string();

    if let Some((user_id, token)) = get_valid_access_token(&state, &headers).await {
        if let Ok(subs) = youtube::fetch_subscriptions(&state, &user_id, &token).await {
            for v in subs.videos.into_iter().take(14) {
                if seen.insert(v.id.clone()) {
                    combined.push(v);
                }
            }
            source = "personalized".to_string();
        }
    }

    for v in trending.items {
        if seen.insert(v.id.clone()) {
            combined.push(v);
        }
    }
    if let Ok(extra) = extra_res {
        for v in extra.items.into_iter().take(14) {
            if seen.insert(v.id.clone()) {
                combined.push(v);
            }
        }
    }

    shuffle_videos(&mut combined);

    Ok(Json(FeedResponse {
        items: combined,
        next_page_token: trending.next_page_token,
        source,
    }))
}

pub async fn trending(
    State(state): State<Arc<AppState>>,
    Query(query): Query<TrendingQuery>,
) -> Result<Json<FeedResponse>, AppError> {
    let data = youtube::fetch_trending(
        &state,
        query.category.as_deref(),
        query.page_token.as_deref(),
    )
    .await?;
    Ok(Json(data))
}

pub async fn subscriptions(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<SubscriptionsResponse>, AppError> {
    let (user_id, token) = get_valid_access_token(&state, &headers)
        .await
        .ok_or_else(|| AppError::Unauthorized("Sign in to view subscriptions".to_string()))?;

    let data = youtube::fetch_subscriptions(&state, &user_id, &token).await?;
    Ok(Json(data))
}

#[derive(Deserialize)]
pub struct SuggestQuery {
    pub q: String,
}

pub async fn suggest(
    State(state): State<Arc<AppState>>,
    Query(query): Query<SuggestQuery>,
) -> Json<serde_json::Value> {
    let trimmed = query.q.trim();
    if trimmed.is_empty() {
        return Json(serde_json::json!({ "suggestions": [] }));
    }

    let cache_key = format!("suggest:{}", trimmed.to_lowercase());
    if let Some(cached) = state.feed_cache.get(&cache_key).await {
        return Json(cached);
    }

    let url = format!(
        "https://suggestqueries.google.com/complete/search?client=firefox&ds=yt&hl=vi&q={}",
        urlencoding::encode(trimmed)
    );

    let mut suggestions: Vec<String> = Vec::new();
    if let Ok(resp) = state.http.get(&url).send().await {
        if let Ok(data) = resp.json::<serde_json::Value>().await {
            if let Some(arr) = data.get(1).and_then(|v| v.as_array()) {
                suggestions = arr
                    .iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .take(8)
                    .collect();
            }
        }
    }

    let payload = serde_json::json!({ "suggestions": suggestions });
    state.feed_cache.insert(cache_key, payload.clone()).await;
    Json(payload)
}

pub async fn search(
    State(state): State<Arc<AppState>>,
    Query(query): Query<SearchQuery>,
) -> Result<Json<FeedResponse>, AppError> {
    let data = youtube::search_videos(&state, &query.q, query.page_token.as_deref()).await?;
    Ok(Json(data))
}

pub async fn video_detail(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<VideoDetailResponse>, AppError> {
    crate::services::ytdlp::validate_video_id(&id)?;
    let data = youtube::fetch_video_detail(&state, &id).await?;
    Ok(Json(data))
}

pub async fn library(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<LibraryResponse>, AppError> {
    let (user_id, token) = get_valid_access_token(&state, &headers)
        .await
        .ok_or_else(|| AppError::Unauthorized("Sign in to view your library".to_string()))?;

    let data = youtube::fetch_library(&state, &user_id, &token).await?;
    Ok(Json(data))
}
