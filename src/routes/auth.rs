use crate::error::AppError;
use crate::models::{UserProfile, UserSession};
use crate::state::{AppState, SESSION_COOKIE_NAME};
use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Redirect, Response},
    Json,
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::{Duration, Instant};
use uuid::Uuid;

#[derive(Deserialize)]
pub struct CallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

pub async fn login(State(state): State<Arc<AppState>>) -> Result<Redirect, AppError> {
    if !state.config.oauth_configured() {
        return Err(AppError::ConfigMissing(
            "Google OAuth2 is not configured. Set GOOGLE_CLIENT_ID and GOOGLE_CLIENT_SECRET."
                .to_string(),
        ));
    }

    let csrf_state = Uuid::new_v4().to_string();
    {
        let mut states = state.oauth_states.write().await;
        let now = Instant::now();
        states.retain(|_, created| now.duration_since(*created) < Duration::from_secs(600));
        states.insert(csrf_state.clone(), now);
    }

    let scope = "openid email profile https://www.googleapis.com/auth/youtube.readonly";
    let auth_url = format!(
        "https://accounts.google.com/o/oauth2/v2/auth?client_id={}&redirect_uri={}&response_type=code&scope={}&access_type=offline&prompt=consent&state={}",
        urlencoding::encode(&state.config.google_client_id),
        urlencoding::encode(&state.config.google_redirect_uri),
        urlencoding::encode(scope),
        urlencoding::encode(&csrf_state),
    );

    Ok(Redirect::temporary(&auth_url))
}

pub async fn callback(
    State(state): State<Arc<AppState>>,
    Query(query): Query<CallbackQuery>,
) -> Result<Response, AppError> {
    if let Some(err) = query.error {
        return Err(AppError::Unauthorized(format!("OAuth error: {}", err)));
    }

    let code = query
        .code
        .ok_or_else(|| AppError::BadRequest("Missing authorization code".to_string()))?;
    let returned_state = query
        .state
        .ok_or_else(|| AppError::BadRequest("Missing OAuth state".to_string()))?;

    {
        let mut states = state.oauth_states.write().await;
        if states.remove(&returned_state).is_none() {
            return Err(AppError::Unauthorized("Invalid or expired OAuth state".to_string()));
        }
    }

    let token_resp = state
        .http
        .post("https://oauth2.googleapis.com/token")
        .form(&[
            ("code", code.as_str()),
            ("client_id", state.config.google_client_id.as_str()),
            ("client_secret", state.config.google_client_secret.as_str()),
            ("redirect_uri", state.config.google_redirect_uri.as_str()),
            ("grant_type", "authorization_code"),
        ])
        .send()
        .await
        .map_err(|e| AppError::Upstream(format!("Token exchange failed: {}", e)))?;

    let token_json: Value = token_resp
        .json()
        .await
        .map_err(|e| AppError::Upstream(format!("Invalid token response: {}", e)))?;

    let access_token = token_json
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Unauthorized("Failed to obtain access token".to_string()))?
        .to_string();

    let refresh_token = token_json
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let expires_in = token_json
        .get("expires_in")
        .and_then(|v| v.as_i64())
        .unwrap_or(3600);

    let userinfo_resp = state
        .http
        .get("https://www.googleapis.com/oauth2/v3/userinfo")
        .bearer_auth(&access_token)
        .send()
        .await
        .map_err(|e| AppError::Upstream(format!("Failed to fetch profile: {}", e)))?;

    let userinfo: Value = userinfo_resp
        .json()
        .await
        .map_err(|e| AppError::Upstream(format!("Invalid userinfo response: {}", e)))?;

    let user_id = userinfo
        .get("sub")
        .and_then(|v| v.as_str())
        .unwrap_or("user")
        .to_string();
    let email = userinfo
        .get("email")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let name = userinfo
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("YouToo User")
        .to_string();
    let avatar = userinfo
        .get("picture")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();

    let session = UserSession {
        id: user_id.clone(),
        email,
        name,
        avatar,
        access_token,
        refresh_token,
        expires_at: Utc::now().timestamp() + expires_in,
    };

    let signed = state
        .encode_session_cookie(&session)
        .ok_or_else(|| AppError::Internal("Failed to encode session cookie".to_string()))?;

    {
        let mut sessions = state.sessions.write().await;
        sessions.insert(user_id, session);
    }

    let secure_flag = if state.config.google_redirect_uri.starts_with("https://") {
        "; Secure"
    } else {
        ""
    };
    let cookie = format!(
        "{}={}; Path=/; HttpOnly; SameSite=Lax; Max-Age=2592000{}",
        SESSION_COOKIE_NAME, signed, secure_flag
    );

    let mut resp = Redirect::temporary("/").into_response();
    if let Ok(val) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, val);
    }
    Ok(resp)
}

pub async fn logout(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Response {
    if let Some(session) = state.get_session_from_headers(&headers).await {
        let mut sessions = state.sessions.write().await;
        sessions.remove(&session.id);
    }

    let secure_flag = if state.config.google_redirect_uri.starts_with("https://") {
        "; Secure"
    } else {
        ""
    };
    let clear_cookie = format!(
        "{}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0{}",
        SESSION_COOKIE_NAME, secure_flag
    );
    let mut resp = (StatusCode::OK, Json(json!({ "ok": true }))).into_response();
    if let Ok(val) = HeaderValue::from_str(&clear_cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, val);
    }
    resp
}

pub async fn me(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Json<UserProfile> {
    let oauth_configured = state.config.oauth_configured();
    if let Some(session) = state.get_session_from_headers(&headers).await {
        Json(UserProfile {
            authenticated: true,
            oauth_configured,
            name: Some(session.name),
            email: Some(session.email),
            avatar: Some(session.avatar),
        })
    } else {
        Json(UserProfile {
            authenticated: false,
            oauth_configured,
            name: None,
            email: None,
            avatar: None,
        })
    }
}

pub async fn get_valid_access_token(
    state: &Arc<AppState>,
    headers: &HeaderMap,
) -> Option<(String, String)> {
    let session = state.get_session_from_headers(headers).await?;

    if Utc::now().timestamp() + 60 < session.expires_at {
        return Some((session.id, session.access_token));
    }

    let refresh_token = session.refresh_token.clone()?;
    let resp = state
        .http
        .post("https://oauth2.googleapis.com/token")
        .form(&[
            ("client_id", state.config.google_client_id.as_str()),
            ("client_secret", state.config.google_client_secret.as_str()),
            ("refresh_token", refresh_token.as_str()),
            ("grant_type", "refresh_token"),
        ])
        .send()
        .await
        .ok()?;

    let token_json: Value = resp.json().await.ok()?;
    let new_token = token_json.get("access_token")?.as_str()?.to_string();
    let expires_in = token_json
        .get("expires_in")
        .and_then(|v| v.as_i64())
        .unwrap_or(3600);

    let mut updated = session.clone();
    updated.access_token = new_token.clone();
    updated.expires_at = Utc::now().timestamp() + expires_in;

    {
        let mut sessions = state.sessions.write().await;
        sessions.insert(updated.id.clone(), updated);
    }

    Some((session.id, new_token))
}
