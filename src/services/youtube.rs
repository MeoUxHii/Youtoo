use crate::error::AppError;
use crate::models::{
    ChannelItem, FeedResponse, LibraryResponse, PlaylistItem, SubscriptionsResponse,
    VideoDetailResponse, VideoItem,
};
use crate::state::AppState;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

const YT_API_BASE: &str = "https://www.googleapis.com/youtube/v3";

pub fn parse_iso_duration(iso: &str) -> (String, u64) {
    let mut hours: u64 = 0;
    let mut minutes: u64 = 0;
    let mut seconds: u64 = 0;
    let mut current: u64 = 0;
    let mut in_time = false;

    for ch in iso.chars() {
        match ch {
            'T' => in_time = true,
            '0'..='9' => current = current * 10 + (ch as u64 - '0' as u64),
            'H' if in_time => {
                hours = current;
                current = 0;
            }
            'M' if in_time => {
                minutes = current;
                current = 0;
            }
            'S' if in_time => {
                seconds = current;
                current = 0;
            }
            _ => current = 0,
        }
    }

    let total = hours * 3600 + minutes * 60 + seconds;
    let formatted = if hours > 0 {
        format!("{}:{:02}:{:02}", hours, minutes, seconds)
    } else {
        format!("{}:{:02}", minutes, seconds)
    };
    (formatted, total)
}

fn pick_thumbnail(thumbs: &Value, video_id: &str) -> String {
    for key in ["maxres", "standard", "high", "medium", "default"] {
        if let Some(url) = thumbs.get(key).and_then(|v| v.get("url")).and_then(|u| u.as_str()) {
            return url.to_string();
        }
    }
    format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", video_id)
}

fn parse_video_resource(item: &Value) -> Option<VideoItem> {
    let id = item
        .get("id")
        .and_then(|v| {
            v.as_str()
                .map(|s| s.to_string())
                .or_else(|| v.get("videoId").and_then(|x| x.as_str()).map(|s| s.to_string()))
        })?;
    let snippet = item.get("snippet")?;
    let title = snippet.get("title").and_then(|v| v.as_str()).unwrap_or("Untitled").to_string();
    let channel_id = snippet.get("channelId").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let channel_title = snippet.get("channelTitle").and_then(|v| v.as_str()).unwrap_or("Unknown").to_string();
    let published_at = snippet.get("publishedAt").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let description = snippet.get("description").and_then(|v| v.as_str()).map(|s| s.to_string());
    let thumbnail = snippet
        .get("thumbnails")
        .map(|t| pick_thumbnail(t, &id))
        .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", id));

    let (duration, duration_seconds) = item
        .get("contentDetails")
        .and_then(|c| c.get("duration"))
        .and_then(|d| d.as_str())
        .map(|iso| {
            let (f, s) = parse_iso_duration(iso);
            (Some(f), Some(s))
        })
        .unwrap_or((None, None));

    let view_count = item
        .get("statistics")
        .and_then(|s| s.get("viewCount"))
        .and_then(|v| v.as_str())
        .and_then(|v| v.parse::<u64>().ok());

    let like_count = item
        .get("statistics")
        .and_then(|s| s.get("likeCount"))
        .and_then(|v| v.as_str())
        .and_then(|v| v.parse::<u64>().ok());

    Some(VideoItem {
        id,
        title,
        channel_id,
        channel_title,
        channel_avatar: None,
        thumbnail,
        published_at,
        duration,
        duration_seconds,
        view_count,
        like_count,
        description,
    })
}

async fn yt_get(
    state: &Arc<AppState>,
    path: &str,
    params: &[(&str, String)],
    access_token: Option<&str>,
) -> Result<Value, AppError> {
    let url = format!("{}/{}", YT_API_BASE, path);
    let mut query: Vec<(&str, String)> = params.to_vec();
    if access_token.is_none() {
        if !state.config.youtube_api_configured() {
            return Err(AppError::ConfigMissing(
                "YOUTUBE_API_KEY is not configured".to_string(),
            ));
        }
        query.push(("key", state.config.youtube_api_key.clone()));
    }

    let mut req = state.http.get(&url).query(&query);
    if let Some(token) = access_token {
        req = req.bearer_auth(token);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| AppError::Upstream(format!("YouTube API request failed: {}", e)))?;

    let status = resp.status();
    let body: Value = resp
        .json()
        .await
        .map_err(|e| AppError::Upstream(format!("Invalid JSON from YouTube API: {}", e)))?;

    if !status.is_success() {
        let msg = body
            .get("error")
            .and_then(|e| e.get("message"))
            .and_then(|m| m.as_str())
            .unwrap_or("YouTube API returned an error");
        if status.as_u16() == 401 {
            return Err(AppError::Unauthorized(msg.to_string()));
        }
        return Err(AppError::Upstream(format!("YouTube API {}: {}", status, msg)));
    }

    Ok(body)
}

async fn enrich_video_ids(
    state: &Arc<AppState>,
    ids: &[String],
    access_token: Option<&str>,
) -> HashMap<String, (Option<String>, Option<u64>, Option<u64>, Option<u64>)> {
    let mut map = HashMap::new();
    if ids.is_empty() {
        return map;
    }

    let joined = ids.join(",");
    let params = vec![
        ("part", "contentDetails,statistics".to_string()),
        ("id", joined),
    ];

    if let Ok(data) = yt_get(state, "videos", &params, access_token).await {
        if let Some(items) = data.get("items").and_then(|i| i.as_array()) {
            for item in items {
                if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                    let (dur, dur_sec) = item
                        .get("contentDetails")
                        .and_then(|c| c.get("duration"))
                        .and_then(|d| d.as_str())
                        .map(|iso| {
                            let (f, s) = parse_iso_duration(iso);
                            (Some(f), Some(s))
                        })
                        .unwrap_or((None, None));
                    let views = item
                        .get("statistics")
                        .and_then(|s| s.get("viewCount"))
                        .and_then(|v| v.as_str())
                        .and_then(|v| v.parse::<u64>().ok());
                    let likes = item
                        .get("statistics")
                        .and_then(|s| s.get("likeCount"))
                        .and_then(|v| v.as_str())
                        .and_then(|v| v.parse::<u64>().ok());
                    map.insert(id.to_string(), (dur, dur_sec, views, likes));
                }
            }
        }
    }

    map
}

pub async fn fetch_trending(
    state: &Arc<AppState>,
    category_id: Option<&str>,
    page_token: Option<&str>,
) -> Result<FeedResponse, AppError> {
    let region = &state.config.default_region;
    let cache_key = format!(
        "trending:{}:{}:{}",
        region,
        category_id.unwrap_or("all"),
        page_token.unwrap_or("")
    );

    if let Some(cached) = state.feed_cache.get(&cache_key).await {
        if let Ok(parsed) = serde_json::from_value::<FeedResponse>(cached) {
            return Ok(parsed);
        }
    }

    let mut params = vec![
        ("part", "snippet,contentDetails,statistics".to_string()),
        ("chart", "mostPopular".to_string()),
        ("regionCode", region.clone()),
        ("maxResults", "24".to_string()),
    ];
    if let Some(cat) = category_id {
        if !cat.is_empty() && cat != "0" {
            params.push(("videoCategoryId", cat.to_string()));
        }
    }
    if let Some(tok) = page_token {
        if !tok.is_empty() {
            params.push(("pageToken", tok.to_string()));
        }
    }

    let data = yt_get(state, "videos", &params, None).await?;
    let items: Vec<VideoItem> = data
        .get("items")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(parse_video_resource).collect())
        .unwrap_or_default();
    let next_page_token = data
        .get("nextPageToken")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let response = FeedResponse {
        items,
        next_page_token,
        source: "youtube_api".to_string(),
    };

    if let Ok(val) = serde_json::to_value(&response) {
        state.feed_cache.insert(cache_key, val).await;
    }

    Ok(response)
}

pub async fn search_videos(
    state: &Arc<AppState>,
    query: &str,
    page_token: Option<&str>,
) -> Result<FeedResponse, AppError> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest("Search query cannot be empty".to_string()));
    }

    let cache_key = format!("search:{}:{}", trimmed.to_lowercase(), page_token.unwrap_or(""));
    if let Some(cached) = state.feed_cache.get(&cache_key).await {
        if let Ok(parsed) = serde_json::from_value::<FeedResponse>(cached) {
            return Ok(parsed);
        }
    }

    if !state.config.youtube_api_configured() {
        let items = crate::services::ytdlp::search_fallback(state, trimmed).await?;
        let response = FeedResponse {
            items,
            next_page_token: None,
            source: "yt_dlp_fallback".to_string(),
        };
        if let Ok(val) = serde_json::to_value(&response) {
            state.feed_cache.insert(cache_key, val).await;
        }
        return Ok(response);
    }

    let mut params = vec![
        ("part", "snippet".to_string()),
        ("type", "video".to_string()),
        ("maxResults", "20".to_string()),
        ("q", trimmed.to_string()),
    ];
    if let Some(tok) = page_token {
        if !tok.is_empty() {
            params.push(("pageToken", tok.to_string()));
        }
    }

    let data = yt_get(state, "search", &params, None).await?;
    let mut items: Vec<VideoItem> = data
        .get("items")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(parse_video_resource).collect())
        .unwrap_or_default();

    let ids: Vec<String> = items.iter().map(|v| v.id.clone()).collect();
    let enriched = enrich_video_ids(state, &ids, None).await;
    for item in &mut items {
        if let Some((dur, dur_sec, views, likes)) = enriched.get(&item.id) {
            item.duration = dur.clone();
            item.duration_seconds = *dur_sec;
            item.view_count = *views;
            item.like_count = *likes;
        }
    }

    let next_page_token = data
        .get("nextPageToken")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let response = FeedResponse {
        items,
        next_page_token,
        source: "youtube_api".to_string(),
    };

    if let Ok(val) = serde_json::to_value(&response) {
        state.feed_cache.insert(cache_key, val).await;
    }

    Ok(response)
}

pub async fn fetch_video_detail(
    state: &Arc<AppState>,
    video_id: &str,
) -> Result<VideoDetailResponse, AppError> {
    let cache_key = format!("video:{}", video_id);
    if let Some(cached) = state.feed_cache.get(&cache_key).await {
        if let Ok(parsed) = serde_json::from_value::<VideoDetailResponse>(cached) {
            return Ok(parsed);
        }
    }

    if !state.config.youtube_api_configured() {
        let extracted = crate::services::ytdlp::extract_stream(state, video_id).await?;
        let video = VideoItem {
            id: extracted.id.clone(),
            title: extracted.title.clone(),
            channel_id: String::new(),
            channel_title: extracted.uploader.clone(),
            channel_avatar: None,
            thumbnail: extracted.thumbnail.clone(),
            published_at: String::new(),
            duration: extracted.duration.map(|s| {
                let h = s / 3600;
                let m = (s % 3600) / 60;
                let sec = s % 60;
                if h > 0 {
                    format!("{}:{:02}:{:02}", h, m, sec)
                } else {
                    format!("{}:{:02}", m, sec)
                }
            }),
            duration_seconds: extracted.duration,
            view_count: None,
            like_count: None,
            description: None,
        };
        let response = VideoDetailResponse {
            video,
            related: Vec::new(),
        };
        return Ok(response);
    }

    let params = vec![
        ("part", "snippet,contentDetails,statistics".to_string()),
        ("id", video_id.to_string()),
    ];
    let data = yt_get(state, "videos", &params, None).await?;
    let mut video = data
        .get("items")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(parse_video_resource)
        .ok_or_else(|| AppError::NotFound("Video not found".to_string()))?;

    if !video.channel_id.is_empty() {
        let ch_params = vec![
            ("part", "snippet".to_string()),
            ("id", video.channel_id.clone()),
        ];
        if let Ok(ch_data) = yt_get(state, "channels", &ch_params, None).await {
            video.channel_avatar = ch_data
                .get("items")
                .and_then(|v| v.as_array())
                .and_then(|a| a.first())
                .and_then(|c| c.get("snippet"))
                .and_then(|s| s.get("thumbnails"))
                .and_then(|t| t.get("default").or_else(|| t.get("medium")))
                .and_then(|u| u.get("url"))
                .and_then(|u| u.as_str())
                .map(|s| s.to_string());
        }
    }

    let mut related = Vec::new();
    let search_q = video
        .title
        .split_whitespace()
        .take(5)
        .collect::<Vec<_>>()
        .join(" ");
    if let Ok(rel_feed) = search_videos(state, &search_q, None).await {
        related = rel_feed
            .items
            .into_iter()
            .filter(|v| v.id != video.id)
            .take(12)
            .collect();
    }

    let response = VideoDetailResponse { video, related };
    if let Ok(val) = serde_json::to_value(&response) {
        state.feed_cache.insert(cache_key, val).await;
    }

    Ok(response)
}

pub async fn fetch_subscriptions(
    state: &Arc<AppState>,
    user_id: &str,
    access_token: &str,
) -> Result<SubscriptionsResponse, AppError> {
    let cache_key = format!("subs:{}", user_id);
    if let Some(cached) = state.feed_cache.get(&cache_key).await {
        if let Ok(parsed) = serde_json::from_value::<SubscriptionsResponse>(cached) {
            return Ok(parsed);
        }
    }

    let params = vec![
        ("part", "snippet".to_string()),
        ("mine", "true".to_string()),
        ("maxResults", "24".to_string()),
        ("order", "relevance".to_string()),
    ];
    let data = yt_get(state, "subscriptions", &params, Some(access_token)).await?;

    let mut channels = Vec::new();
    if let Some(items) = data.get("items").and_then(|v| v.as_array()) {
        for item in items {
            if let Some(snippet) = item.get("snippet") {
                let channel_id = snippet
                    .get("resourceId")
                    .and_then(|r| r.get("channelId"))
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string();
                if channel_id.is_empty() {
                    continue;
                }
                let title = snippet
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Channel")
                    .to_string();
                let description = snippet
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string();
                let thumbnail = snippet
                    .get("thumbnails")
                    .and_then(|t| t.get("medium").or_else(|| t.get("default")))
                    .and_then(|u| u.get("url"))
                    .and_then(|u| u.as_str())
                    .unwrap_or_default()
                    .to_string();

                channels.push(ChannelItem {
                    id: channel_id,
                    title,
                    thumbnail,
                    description,
                });
            }
        }
    }

    let mut videos = Vec::new();
    for ch in channels.iter().take(8) {
        if let Some(rest) = ch.id.strip_prefix("UC") {
            let uploads_id = format!("UU{}", rest);
            let pl_params = vec![
                ("part", "snippet".to_string()),
                ("playlistId", uploads_id),
                ("maxResults", "3".to_string()),
            ];
            if let Ok(pl_data) = yt_get(state, "playlistItems", &pl_params, Some(access_token)).await {
                if let Some(pl_items) = pl_data.get("items").and_then(|v| v.as_array()) {
                    for pi in pl_items {
                        if let Some(snippet) = pi.get("snippet") {
                            let vid = snippet
                                .get("resourceId")
                                .and_then(|r| r.get("videoId"))
                                .and_then(|v| v.as_str())
                                .unwrap_or_default()
                                .to_string();
                            if vid.is_empty() {
                                continue;
                            }
                            let thumb = snippet
                                .get("thumbnails")
                                .map(|t| pick_thumbnail(t, &vid))
                                .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", vid));
                            videos.push(VideoItem {
                                id: vid,
                                title: snippet.get("title").and_then(|v| v.as_str()).unwrap_or("Untitled").to_string(),
                                channel_id: ch.id.clone(),
                                channel_title: ch.title.clone(),
                                channel_avatar: Some(ch.thumbnail.clone()),
                                thumbnail: thumb,
                                published_at: snippet.get("publishedAt").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
                                duration: None,
                                duration_seconds: None,
                                view_count: None,
                                like_count: None,
                                description: snippet.get("description").and_then(|v| v.as_str()).map(|s| s.to_string()),
                            });
                        }
                    }
                }
            }
        }
    }

    videos.sort_by(|a, b| b.published_at.cmp(&a.published_at));
    let ids: Vec<String> = videos.iter().map(|v| v.id.clone()).collect();
    let enriched = enrich_video_ids(state, &ids, Some(access_token)).await;
    for v in &mut videos {
        if let Some((dur, dur_sec, views, likes)) = enriched.get(&v.id) {
            v.duration = dur.clone();
            v.duration_seconds = *dur_sec;
            v.view_count = *views;
            v.like_count = *likes;
        }
    }

    let response = SubscriptionsResponse { channels, videos };
    if let Ok(val) = serde_json::to_value(&response) {
        state.feed_cache.insert(cache_key, val).await;
    }

    Ok(response)
}

pub async fn fetch_library(
    state: &Arc<AppState>,
    user_id: &str,
    access_token: &str,
) -> Result<LibraryResponse, AppError> {
    let cache_key = format!("library:{}", user_id);
    if let Some(cached) = state.feed_cache.get(&cache_key).await {
        if let Ok(parsed) = serde_json::from_value::<LibraryResponse>(cached) {
            return Ok(parsed);
        }
    }

    let liked_params = vec![
        ("part", "snippet,contentDetails,statistics".to_string()),
        ("myRating", "like".to_string()),
        ("maxResults", "20".to_string()),
    ];
    let liked_data = yt_get(state, "videos", &liked_params, Some(access_token)).await?;
    let liked: Vec<VideoItem> = liked_data
        .get("items")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(parse_video_resource).collect())
        .unwrap_or_default();

    let pl_params = vec![
        ("part", "snippet,contentDetails".to_string()),
        ("mine", "true".to_string()),
        ("maxResults", "20".to_string()),
    ];
    let pl_data = yt_get(state, "playlists", &pl_params, Some(access_token)).await?;
    let playlists: Vec<PlaylistItem> = pl_data
        .get("items")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|p| {
                    let id = p.get("id").and_then(|v| v.as_str())?.to_string();
                    let snippet = p.get("snippet")?;
                    let title = snippet.get("title").and_then(|v| v.as_str()).unwrap_or("Playlist").to_string();
                    let thumbnail = snippet
                        .get("thumbnails")
                        .and_then(|t| t.get("medium").or_else(|| t.get("high")).or_else(|| t.get("default")))
                        .and_then(|u| u.get("url"))
                        .and_then(|u| u.as_str())
                        .unwrap_or_default()
                        .to_string();
                    let item_count = p
                        .get("contentDetails")
                        .and_then(|c| c.get("itemCount"))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    Some(PlaylistItem {
                        id,
                        title,
                        thumbnail,
                        item_count,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let response = LibraryResponse { liked, playlists };
    if let Ok(val) = serde_json::to_value(&response) {
        state.feed_cache.insert(cache_key, val).await;
    }

    Ok(response)
}
