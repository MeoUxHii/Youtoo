use crate::error::AppError;
use crate::models::{ExtractedStream, ResolvedFormat, VideoItem};
use crate::state::AppState;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;
use tokio::process::Command;
use tracing::{info, warn};

const INNERTUBE_PLAYER_URL: &str = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
const ANDROID_UA: &str = "com.google.android.youtube/20.10.38 (Linux; U; Android 14) gzip";
const IOS_UA: &str = "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)";

pub fn validate_video_id(id: &str) -> Result<(), AppError> {
    let valid = !id.is_empty()
        && id.len() <= 20
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !valid {
        return Err(AppError::BadRequest("Invalid video ID".to_string()));
    }
    Ok(())
}

fn codec_priority(vcodec: &str, ext: &str) -> u8 {
    if vcodec.contains("avc1") && ext == "mp4" {
        3
    } else if ext == "mp4" && !vcodec.contains("av01") {
        2
    } else if ext == "webm" {
        1
    } else {
        0
    }
}

fn parse_mime_parts(raw_mime: &str) -> (String, String, String) {
    let mut parts = raw_mime.split(';');
    let base = parts.next().unwrap_or("video/mp4").trim().to_string();
    let codecs = parts
        .find_map(|p| {
            let t = p.trim();
            t.strip_prefix("codecs=")
                .map(|c| c.trim_matches('"').to_string())
        })
        .unwrap_or_default();
    let ext = if base.contains("webm") {
        "webm"
    } else if base.starts_with("audio/mp4") {
        "m4a"
    } else {
        "mp4"
    }
    .to_string();
    (base, ext, codecs)
}

fn load_cookie_header(path: &str) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    let mut pairs = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = trimmed.split('\t').collect();
        if parts.len() >= 7 {
            let domain = parts[0];
            if domain.contains("youtube.com") || domain.contains("google.com") {
                pairs.push(format!("{}={}", parts[5], parts[6]));
            }
        }
    }
    if pairs.is_empty() {
        None
    } else {
        Some(pairs.join("; "))
    }
}

async fn extract_via_innertube(
    state: &Arc<AppState>,
    video_id: &str,
    client_kind: &str,
) -> Option<ExtractedStream> {
    let (body, ua) = if client_kind == "ANDROID" {
        (
            json!({
                "videoId": video_id,
                "context": {
                    "client": {
                        "clientName": "ANDROID",
                        "clientVersion": "20.10.38",
                        "androidSdkVersion": 34,
                        "osName": "Android",
                        "osVersion": "14",
                        "hl": "en",
                        "gl": "US"
                    }
                }
            }),
            ANDROID_UA,
        )
    } else {
        (
            json!({
                "videoId": video_id,
                "context": {
                    "client": {
                        "clientName": "IOS",
                        "clientVersion": "20.10.4",
                        "deviceMake": "Apple",
                        "deviceModel": "iPhone16,2",
                        "osName": "iPhone",
                        "osVersion": "18.3.2.22D82",
                        "hl": "en",
                        "gl": "US"
                    }
                }
            }),
            IOS_UA,
        )
    };

    let mut req = state
        .stream_http
        .post(INNERTUBE_PLAYER_URL)
        .timeout(Duration::from_secs(8))
        .header(reqwest::header::USER_AGENT, ua)
        .json(&body);

    if let Some(ref cookies_path) = state.config.ytdlp_cookies_path {
        if let Some(cookie_hdr) = load_cookie_header(cookies_path) {
            req = req.header(reqwest::header::COOKIE, cookie_hdr);
        }
    }

    let resp = req.send().await.ok()?;

    if !resp.status().is_success() {
        warn!("InnerTube {} HTTP {}", client_kind, resp.status());
        return None;
    }

    let data: Value = resp.json().await.ok()?;
    let status = data
        .get("playabilityStatus")
        .and_then(|p| p.get("status"))
        .and_then(|s| s.as_str())
        .unwrap_or("");
    if status != "OK" {
        warn!("InnerTube {} playability status={} for {}", client_kind, status, video_id);
        return None;
    }

    let streaming = data.get("streamingData")?;
    let details = data.get("videoDetails");
    let title = details
        .and_then(|d| d.get("title"))
        .and_then(|v| v.as_str())
        .unwrap_or("Untitled")
        .to_string();
    let uploader = details
        .and_then(|d| d.get("author"))
        .and_then(|v| v.as_str())
        .unwrap_or("Unknown")
        .to_string();
    let duration = details
        .and_then(|d| d.get("lengthSeconds"))
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<u64>().ok());
    let thumbnail = details
        .and_then(|d| d.get("thumbnail"))
        .and_then(|t| t.get("thumbnails"))
        .and_then(|arr| arr.as_array())
        .and_then(|arr| arr.last())
        .and_then(|t| t.get("url"))
        .and_then(|u| u.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", video_id));

    let mut video_formats: Vec<ResolvedFormat> = Vec::new();
    let mut audio_formats: Vec<ResolvedFormat> = Vec::new();

    let parse_entry = |f: &Value, is_progressive: bool| -> Option<(bool, ResolvedFormat)> {
        let stream_url = f.get("url").and_then(|u| u.as_str())?;
        if !stream_url.starts_with("http") {
            return None;
        }
        let raw_mime = f.get("mimeType").and_then(|m| m.as_str()).unwrap_or("");
        let (mime_type, ext, codecs) = parse_mime_parts(raw_mime);
        let format_id = f
            .get("itag")
            .and_then(|i| i.as_u64())
            .map(|i| i.to_string())
            .unwrap_or_default();
        let filesize = f
            .get("contentLength")
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<u64>().ok());

        if mime_type.starts_with("video/") {
            let height = f.get("height").and_then(|h| h.as_u64()).map(|h| h as u32);
            if height.unwrap_or(0) > 1080 {
                return None;
            }
            let label = match height {
                Some(h) => format!("{}p", h),
                None => "Auto".to_string(),
            };
            return Some((
                true,
                ResolvedFormat {
                    format_id,
                    label,
                    ext,
                    mime_type,
                    height,
                    abr: None,
                    has_audio: is_progressive,
                    vcodec: codecs,
                    url: stream_url.to_string(),
                    user_agent: Some(ua.to_string()),
                    filesize,
                },
            ));
        }

        if mime_type.starts_with("audio/") {
            let bitrate = f
                .get("averageBitrate")
                .or_else(|| f.get("bitrate"))
                .and_then(|b| b.as_u64())
                .unwrap_or(128000);
            let kbps = ((bitrate as f64) / 1000.0).round() as u32;
            let label = format!("{} kbps ({})", kbps, ext.to_uppercase());
            return Some((
                false,
                ResolvedFormat {
                    format_id,
                    label,
                    ext,
                    mime_type,
                    height: None,
                    abr: Some(kbps as f64),
                    has_audio: true,
                    vcodec: "none".to_string(),
                    url: stream_url.to_string(),
                    user_agent: Some(ua.to_string()),
                    filesize,
                },
            ));
        }

        None
    };

    if let Some(arr) = streaming.get("formats").and_then(|v| v.as_array()) {
        for f in arr {
            if let Some((is_video, fmt)) = parse_entry(f, true) {
                if is_video {
                    video_formats.push(fmt);
                }
            }
        }
    }

    if let Some(arr) = streaming.get("adaptiveFormats").and_then(|v| v.as_array()) {
        for f in arr {
            if let Some((is_video, fmt)) = parse_entry(f, false) {
                if is_video {
                    video_formats.push(fmt);
                } else {
                    audio_formats.push(fmt);
                }
            }
        }
    }

    if video_formats.is_empty() && audio_formats.is_empty() {
        return None;
    }

    finalize_formats(&mut video_formats, &mut audio_formats);

    Some(ExtractedStream {
        id: video_id.to_string(),
        title,
        uploader,
        duration,
        thumbnail,
        extracted_at_unix: chrono::Utc::now().timestamp(),
        is_full_range: false,
        video_formats,
        audio_formats,
    })
}

fn finalize_formats(
    video_formats: &mut Vec<ResolvedFormat>,
    audio_formats: &mut Vec<ResolvedFormat>,
) {
    video_formats.sort_by(|a, b| {
        b.height
            .unwrap_or(0)
            .cmp(&a.height.unwrap_or(0))
            .then_with(|| {
                codec_priority(&b.vcodec, &b.ext).cmp(&codec_priority(&a.vcodec, &a.ext))
            })
            .then_with(|| b.has_audio.cmp(&a.has_audio))
    });

    let mut seen_heights = HashSet::new();
    video_formats.retain(|f| {
        if let Some(h) = f.height {
            seen_heights.insert(h)
        } else {
            true
        }
    });

    audio_formats.sort_by(|a, b| {
        let m4a_a = if a.ext == "m4a" || a.ext == "mp4" { 1 } else { 0 };
        let m4a_b = if b.ext == "m4a" || b.ext == "mp4" { 1 } else { 0 };
        m4a_b.cmp(&m4a_a).then_with(|| {
            b.abr
                .unwrap_or(0.0)
                .partial_cmp(&a.abr.unwrap_or(0.0))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    });
    audio_formats.truncate(6);
}

pub async fn extract_stream(
    state: &Arc<AppState>,
    video_id: &str,
) -> Result<ExtractedStream, AppError> {
    validate_video_id(video_id)?;

    if let Some(cached) = state.stream_cache.get(video_id).await {
        return Ok(cached);
    }

    for client in ["ANDROID", "IOS"] {
        if let Some(fast) = extract_via_innertube(state, video_id, client).await {
            state
                .stream_cache
                .insert(video_id.to_string(), fast.clone())
                .await;
            let bg_state = Arc::clone(state);
            let bg_id = video_id.to_string();
            tokio::spawn(async move {
                let _ = extract_via_ytdlp(&bg_state, &bg_id).await;
            });
            return Ok(fast);
        }
    }

    extract_via_ytdlp(state, video_id).await
}

pub async fn extract_via_ytdlp(
    state: &Arc<AppState>,
    video_id: &str,
) -> Result<ExtractedStream, AppError> {
    let _permit = state
        .ytdlp_semaphore
        .acquire()
        .await
        .map_err(|_| AppError::Internal("Extractor queue unavailable".to_string()))?;

    if let Some(cached) = state.stream_cache.get(video_id).await {
        if cached.is_full_range {
            return Ok(cached);
        }
    }

    let url = format!("https://www.youtube.com/watch?v={}", video_id);
    let mut cmd = Command::new(&state.config.ytdlp_path);
    cmd.kill_on_drop(true);
    cmd.args([
        "-j",
        "-4",
        "--no-warnings",
        "--no-playlist",
        "--skip-download",
        "--no-check-certificates",
        "--socket-timeout",
        "10",
        "--extractor-args",
        "youtube:player_client=tv,android,web;skip=hls,translated_subs",
    ]);
    if let Some(ref cookies) = state.config.ytdlp_cookies_path {
        cmd.args(["--cookies", cookies]);
    }
    let output = tokio::time::timeout(Duration::from_secs(22), cmd.arg(&url).output())
        .await
        .map_err(|_| {
            warn!("yt-dlp timed out for {}", video_id);
            AppError::Upstream("Stream extraction timed out. Please retry.".to_string())
        })?
        .map_err(|e| {
            AppError::Internal(format!(
                "Failed to execute yt-dlp ({}): {}",
                state.config.ytdlp_path, e
            ))
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        warn!("yt-dlp failed for {}: {}", video_id, stderr.trim());
        return Err(AppError::Upstream(format!(
            "yt-dlp extraction failed: {}",
            stderr.trim()
        )));
    }
    info!("yt-dlp extracted {} successfully", video_id);

    let info: Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| AppError::Upstream(format!("Failed to parse yt-dlp JSON: {}", e)))?;

    let title = info
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Untitled")
        .to_string();
    let uploader = info
        .get("uploader")
        .or_else(|| info.get("channel"))
        .and_then(|v| v.as_str())
        .unwrap_or("Unknown")
        .to_string();
    let duration = info.get("duration").and_then(|v| v.as_u64());
    let thumbnail = info
        .get("thumbnail")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", video_id));

    let mut video_formats: Vec<ResolvedFormat> = Vec::new();
    let mut audio_formats: Vec<ResolvedFormat> = Vec::new();

    if let Some(formats) = info.get("formats").and_then(|v| v.as_array()) {
        for f in formats {
            let stream_url = match f.get("url").and_then(|u| u.as_str()) {
                Some(u) if u.starts_with("http") => u.to_string(),
                _ => continue,
            };
            let protocol = f.get("protocol").and_then(|p| p.as_str()).unwrap_or("");
            if protocol.contains("m3u8") || protocol.contains("dash") {
                continue;
            }
            let vcodec = f.get("vcodec").and_then(|v| v.as_str()).unwrap_or("none");
            let acodec = f.get("acodec").and_then(|v| v.as_str()).unwrap_or("none");
            let ext = f.get("ext").and_then(|v| v.as_str()).unwrap_or("mp4").to_string();
            let format_id = f
                .get("format_id")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let filesize = f
                .get("filesize")
                .or_else(|| f.get("filesize_approx"))
                .and_then(|v| v.as_u64());
            let user_agent = f
                .get("http_headers")
                .and_then(|h| h.get("User-Agent"))
                .and_then(|u| u.as_str())
                .map(|s| s.to_string());

            if vcodec != "none" {
                let has_audio = acodec != "none";
                let height = f.get("height").and_then(|h| h.as_u64()).map(|h| h as u32);
                if height.unwrap_or(0) > 1080 {
                    continue;
                }
                if !has_audio && ext != "mp4" && ext != "webm" {
                    continue;
                }
                let label = match height {
                    Some(h) => format!("{}p", h),
                    None => "Auto".to_string(),
                };
                let mime_type = match ext.as_str() {
                    "webm" => "video/webm",
                    _ => "video/mp4",
                }
                .to_string();

                video_formats.push(ResolvedFormat {
                    format_id,
                    label,
                    ext,
                    mime_type,
                    height,
                    abr: f.get("abr").and_then(|a| a.as_f64()),
                    has_audio,
                    vcodec: vcodec.to_string(),
                    url: stream_url,
                    user_agent,
                    filesize,
                });
            } else if acodec != "none" {
                let abr = f.get("abr").and_then(|a| a.as_f64());
                let kbps = abr.map(|a| a.round() as u32).unwrap_or(128);
                let mime_type = match ext.as_str() {
                    "m4a" | "mp4" => "audio/mp4",
                    "webm" => "audio/webm",
                    "opus" => "audio/ogg",
                    _ => "audio/mpeg",
                }
                .to_string();
                let label = format!("{} kbps ({})", kbps, ext.to_uppercase());

                audio_formats.push(ResolvedFormat {
                    format_id,
                    label,
                    ext,
                    mime_type,
                    height: None,
                    abr,
                    has_audio: true,
                    vcodec: "none".to_string(),
                    url: stream_url,
                    user_agent,
                    filesize,
                });
            }
        }
    }

    finalize_formats(&mut video_formats, &mut audio_formats);

    if video_formats.is_empty() {
        if let Some(fallback_url) = info.get("url").and_then(|u| u.as_str()) {
            let ext = info.get("ext").and_then(|v| v.as_str()).unwrap_or("mp4").to_string();
            video_formats.push(ResolvedFormat {
                format_id: "best".to_string(),
                label: "Auto".to_string(),
                ext: ext.clone(),
                mime_type: if ext == "webm" { "video/webm" } else { "video/mp4" }.to_string(),
                height: info.get("height").and_then(|h| h.as_u64()).map(|h| h as u32),
                abr: None,
                has_audio: true,
                vcodec: "avc1".to_string(),
                url: fallback_url.to_string(),
                user_agent: None,
                filesize: None,
            });
        }
    }

    let extracted = ExtractedStream {
        id: video_id.to_string(),
        title,
        uploader,
        duration,
        thumbnail,
        extracted_at_unix: chrono::Utc::now().timestamp(),
        is_full_range: true,
        video_formats,
        audio_formats,
    };

    state
        .stream_cache
        .insert(video_id.to_string(), extracted.clone())
        .await;

    Ok(extracted)
}

pub async fn search_fallback(
    state: &Arc<AppState>,
    query: &str,
) -> Result<Vec<VideoItem>, AppError> {
    let target = format!("ytsearch16:{}", query);
    let output = Command::new(&state.config.ytdlp_path)
        .args(["--flat-playlist", "-j", "--no-warnings", &target])
        .output()
        .await
        .map_err(|e| AppError::Internal(format!("yt-dlp search failed: {}", e)))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(AppError::Upstream(format!("yt-dlp search error: {}", stderr.trim())));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut items = Vec::new();
    for line in stdout.lines() {
        if let Ok(v) = serde_json::from_str::<Value>(line) {
            let id = match v.get("id").and_then(|x| x.as_str()) {
                Some(s) => s.to_string(),
                None => continue,
            };
            let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("Untitled").to_string();
            let channel_title = v
                .get("channel")
                .or_else(|| v.get("uploader"))
                .and_then(|x| x.as_str())
                .unwrap_or("YouTube")
                .to_string();
            let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or_default().to_string();
            let duration_seconds = v.get("duration").and_then(|x| x.as_u64());
            let duration = duration_seconds.map(|s| {
                let h = s / 3600;
                let m = (s % 3600) / 60;
                let sec = s % 60;
                if h > 0 {
                    format!("{}:{:02}:{:02}", h, m, sec)
                } else {
                    format!("{}:{:02}", m, sec)
                }
            });
            let view_count = v.get("view_count").and_then(|x| x.as_u64());
            let thumbnail = format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", id);

            items.push(VideoItem {
                id,
                title,
                channel_id,
                channel_title,
                channel_avatar: None,
                thumbnail,
                published_at: String::new(),
                duration,
                duration_seconds,
                view_count,
                like_count: None,
                description: None,
            });
        }
    }

    Ok(items)
}

pub async fn check_version(ytdlp_path: &str) -> Result<String, String> {
    let output = Command::new(ytdlp_path)
        .arg("--version")
        .output()
        .await
        .map_err(|e| format!("yt-dlp not found at '{}': {}", ytdlp_path, e))?;

    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

pub async fn update_ytdlp(ytdlp_path: &str) -> Result<String, AppError> {
    let output = Command::new(ytdlp_path)
        .arg("-U")
        .output()
        .await
        .map_err(|e| AppError::Internal(format!("Failed to run yt-dlp -U: {}", e)))?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if output.status.success() {
        Ok(if stdout.is_empty() { stderr } else { stdout })
    } else {
        Err(AppError::Upstream(format!("yt-dlp update failed: {}", stderr)))
    }
}
