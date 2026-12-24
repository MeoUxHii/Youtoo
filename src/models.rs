use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UserSession {
    pub id: String,
    pub email: String,
    pub name: String,
    pub avatar: String,
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UserProfile {
    pub authenticated: bool,
    pub oauth_configured: bool,
    pub name: Option<String>,
    pub email: Option<String>,
    pub avatar: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VideoItem {
    pub id: String,
    pub title: String,
    pub channel_id: String,
    pub channel_title: String,
    pub channel_avatar: Option<String>,
    pub thumbnail: String,
    pub published_at: String,
    pub duration: Option<String>,
    pub duration_seconds: Option<u64>,
    pub view_count: Option<u64>,
    pub like_count: Option<u64>,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChannelItem {
    pub id: String,
    pub title: String,
    pub thumbnail: String,
    pub description: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlaylistItem {
    pub id: String,
    pub title: String,
    pub thumbnail: String,
    pub item_count: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FeedResponse {
    pub items: Vec<VideoItem>,
    pub next_page_token: Option<String>,
    pub source: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SubscriptionsResponse {
    pub channels: Vec<ChannelItem>,
    pub videos: Vec<VideoItem>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VideoDetailResponse {
    pub video: VideoItem,
    pub related: Vec<VideoItem>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LibraryResponse {
    pub liked: Vec<VideoItem>,
    pub playlists: Vec<PlaylistItem>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExtractedStream {
    pub id: String,
    pub title: String,
    pub uploader: String,
    pub duration: Option<u64>,
    pub thumbnail: String,
    pub extracted_at_unix: i64,
    pub is_full_range: bool,
    pub video_formats: Vec<ResolvedFormat>,
    pub audio_formats: Vec<ResolvedFormat>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResolvedFormat {
    pub format_id: String,
    pub label: String,
    pub ext: String,
    pub mime_type: String,
    pub height: Option<u32>,
    pub abr: Option<f64>,
    pub has_audio: bool,
    pub vcodec: String,
    pub url: String,
    pub user_agent: Option<String>,
    pub filesize: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClientFormat {
    pub format_id: String,
    pub label: String,
    pub ext: String,
    pub mime_type: String,
    pub height: Option<u32>,
    pub abr: Option<f64>,
    pub has_audio: bool,
    pub proxy_url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StreamResponse {
    pub id: String,
    pub title: String,
    pub uploader: String,
    pub duration: Option<u64>,
    pub thumbnail: String,
    pub video_formats: Vec<ClientFormat>,
    pub audio_formats: Vec<ClientFormat>,
    pub default_video_url: Option<String>,
    pub default_video_has_audio: bool,
    pub default_audio_url: Option<String>,
}
