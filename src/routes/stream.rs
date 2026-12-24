use crate::error::AppError;
use crate::models::{ClientFormat, StreamResponse};
use crate::services::ytdlp;
use crate::state::AppState;
use axum::{
    body::Body,
    extract::{Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::Response,
    Json,
};
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize)]
pub struct ProxyQuery {
    pub mode: Option<String>,
    pub quality: Option<String>,
}

pub async fn get_stream(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<StreamResponse>, AppError> {
    let extracted = ytdlp::extract_stream(&state, &id).await?;

    let video_formats: Vec<ClientFormat> = extracted
        .video_formats
        .iter()
        .map(|f| ClientFormat {
            format_id: f.format_id.clone(),
            label: f.label.clone(),
            ext: f.ext.clone(),
            mime_type: f.mime_type.clone(),
            height: f.height,
            abr: f.abr,
            has_audio: f.has_audio,
            proxy_url: format!(
                "/api/proxy/{}?mode=video&quality={}",
                id,
                urlencoding::encode(&f.format_id)
            ),
        })
        .collect();

    let audio_formats: Vec<ClientFormat> = extracted
        .audio_formats
        .iter()
        .map(|f| ClientFormat {
            format_id: f.format_id.clone(),
            label: f.label.clone(),
            ext: f.ext.clone(),
            mime_type: f.mime_type.clone(),
            height: f.height,
            abr: f.abr,
            has_audio: true,
            proxy_url: format!(
                "/api/proxy/{}?mode=audio&quality={}",
                id,
                urlencoding::encode(&f.format_id)
            ),
        })
        .collect();

    let default_video = video_formats
        .iter()
        .find(|f| f.height == Some(1080))
        .or_else(|| video_formats.first());
    let default_video_url = default_video.map(|f| f.proxy_url.clone());
    let default_video_has_audio = default_video.map(|f| f.has_audio).unwrap_or(true);
    let default_audio_url = audio_formats
        .first()
        .map(|f| f.proxy_url.clone())
        .or_else(|| default_video_url.clone());

    Ok(Json(StreamResponse {
        id: extracted.id,
        title: extracted.title,
        uploader: extracted.uploader,
        duration: extracted.duration,
        thumbnail: extracted.thumbnail,
        video_formats,
        audio_formats,
        default_video_url,
        default_video_has_audio,
        default_audio_url,
    }))
}

const INITIAL_CHUNK_BYTES: u64 = 2 * 1024 * 1024;
const CHUNK_SIZE_BYTES: u64 = 8 * 1024 * 1024;

fn build_upstream_range(client_range: Option<&str>, filesize: Option<u64>) -> Option<String> {
    let raw = client_range?;
    let spec = raw.strip_prefix("bytes=")?;
    let (start_str, end_str) = spec.split_once('-')?;
    if !end_str.is_empty() {
        return Some(raw.to_string());
    }
    let start: u64 = start_str.parse().ok()?;
    let chunk = if start == 0 {
        INITIAL_CHUNK_BYTES
    } else {
        CHUNK_SIZE_BYTES
    };
    let mut end = start.saturating_add(chunk - 1);
    if let Some(total) = filesize {
        if total > 0 {
            let max_end = total.saturating_sub(1);
            if end > max_end {
                end = max_end;
            }
        }
    }
    Some(format!("bytes={}-{}", start, end))
}

fn parse_range_start(client_range: Option<&str>) -> u64 {
    client_range
        .and_then(|r| r.strip_prefix("bytes="))
        .and_then(|s| s.split_once('-'))
        .and_then(|(start, _)| start.parse::<u64>().ok())
        .unwrap_or(0)
}

pub async fn proxy_stream(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Query(query): Query<ProxyQuery>,
    req_headers: HeaderMap,
) -> Result<Response, AppError> {
    let mode = query.mode.as_deref().unwrap_or("video");
    let range_header = req_headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let range_start = parse_range_start(range_header.as_deref());

    let mut extracted = ytdlp::extract_stream(&state, &id).await?;
    if !extracted.is_full_range && range_start >= 3 * 1024 * 1024 {
        if let Ok(upgraded) = ytdlp::extract_via_ytdlp(&state, &id).await {
            extracted = upgraded;
        }
    }

    for pass in 0..2 {
        let primary_format = if mode == "audio" {
            if let Some(ref q) = query.quality {
                extracted
                    .audio_formats
                    .iter()
                    .find(|f| f.format_id == *q)
                    .or_else(|| extracted.audio_formats.first())
            } else {
                extracted.audio_formats.first()
            }
        } else if let Some(ref q) = query.quality {
            extracted
                .video_formats
                .iter()
                .find(|f| f.format_id == *q)
                .or_else(|| extracted.video_formats.first())
        } else {
            extracted
                .video_formats
                .iter()
                .find(|f| f.has_audio)
                .or_else(|| extracted.video_formats.first())
        };

        let progressive_fallback = extracted.video_formats.iter().find(|f| f.has_audio);

        let mut candidates = Vec::new();
        if let Some(f) = primary_format {
            candidates.push(f);
        }
        if let Some(fb) = progressive_fallback {
            if candidates.iter().all(|c| c.format_id != fb.format_id) {
                candidates.push(fb);
            }
        }

        if candidates.is_empty() {
            return Err(AppError::NotFound(
                "Requested media stream format not found".to_string(),
            ));
        }

        let backoff_ms = [800u64, 1000, 1200, 1500, 1500, 2000];

        for format in candidates {
            let effective_range = build_upstream_range(range_header.as_deref(), format.filesize);
            let is_mobile_ua = format
                .user_agent
                .as_deref()
                .map(|ua| ua.contains("com.google.android") || ua.contains("com.google.ios"))
                .unwrap_or(false);

            let max_attempts = if extracted.is_full_range {
                backoff_ms.len()
            } else {
                0
            };

            for attempt in 0..=max_attempts {
                let mut upstream_req = state.stream_http.get(&format.url);
                if !is_mobile_ua {
                    upstream_req = upstream_req
                        .header(header::REFERER, "https://www.youtube.com/")
                        .header(header::ORIGIN, "https://www.youtube.com");
                }
                if let Some(ref ua) = format.user_agent {
                    upstream_req = upstream_req.header(header::USER_AGENT, ua);
                }
                if let Some(ref range_str) = effective_range {
                    upstream_req = upstream_req.header(header::RANGE, range_str);
                }

                let upstream_resp = upstream_req
                    .send()
                    .await
                    .map_err(|e| AppError::Upstream(format!("Media stream upstream failed: {}", e)))?;

                let status = StatusCode::from_u16(upstream_resp.status().as_u16())
                    .unwrap_or(StatusCode::OK);

                if status == StatusCode::FORBIDDEN {
                    if !extracted.is_full_range {
                        break;
                    }
                    let age_secs = chrono::Utc::now().timestamp() - extracted.extracted_at_unix;
                    if age_secs < 20 && attempt < backoff_ms.len() {
                        tokio::time::sleep(std::time::Duration::from_millis(backoff_ms[attempt])).await;
                        continue;
                    }
                    break;
                }

                if !upstream_resp.status().is_success() && status != StatusCode::PARTIAL_CONTENT {
                    break;
                }

                let mut response_builder = Response::builder()
                    .status(status)
                    .header(header::ACCEPT_RANGES, "bytes")
                    .header(header::CACHE_CONTROL, "no-store");

                let content_type = if mode == "audio" && format.mime_type == "video/mp4" {
                    "audio/mp4"
                } else {
                    upstream_resp
                        .headers()
                        .get(header::CONTENT_TYPE)
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or(&format.mime_type)
                };
                response_builder = response_builder.header(header::CONTENT_TYPE, content_type);

                if let Some(cl) = upstream_resp.headers().get(header::CONTENT_LENGTH) {
                    if let Ok(val) = HeaderValue::from_bytes(cl.as_bytes()) {
                        response_builder = response_builder.header(header::CONTENT_LENGTH, val);
                    }
                }

                if let Some(cr) = upstream_resp.headers().get(header::CONTENT_RANGE) {
                    if let Ok(val) = HeaderValue::from_bytes(cr.as_bytes()) {
                        response_builder = response_builder.header(header::CONTENT_RANGE, val);
                    }
                }

                let stream = upstream_resp.bytes_stream();
                let body = Body::from_stream(stream);

                return response_builder
                    .body(body)
                    .map_err(|e| AppError::Internal(format!("Failed to build proxy response: {}", e)));
            }
        }

        if pass == 0 && !extracted.is_full_range {
            if let Ok(upgraded) = ytdlp::extract_via_ytdlp(&state, &id).await {
                extracted = upgraded;
                continue;
            }
        }
        break;
    }

    if chrono::Utc::now().timestamp() - extracted.extracted_at_unix > 30 {
        state.stream_cache.remove(&id).await;
    }
    Err(AppError::Upstream(
        "Upstream media stream temporarily unavailable".to_string(),
    ))
}
