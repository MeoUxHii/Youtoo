# YouToo (Native Stream Edition)

Non-commercial, ad-free YouTube web client powered by a **Rust (Axum)** backend and `yt-dlp`, styled with an **Apple Liquid Glass** light gallery interface and built as an installable **PWA** with native HTML5 video/audio background playback.

## Features

- **Native HTML5 Player:** Zero YouTube iframes. Uses `<video>` and `<audio>` with custom translucent Liquid Glass controls, quality selection, playback speed, Picture-in-Picture, and fullscreen.
- **Audio-Only & Background Play:** One-tap Audio Mode preserves the exact playback timestamp and keeps playback alive on mobile lock screens via `document.visibilitychange` and the **Media Session API**.
- **Zero-Copy Streaming Proxy:** Axum `/api/proxy/:id` streams `googlevideo.com` bytes directly with `Range` (`206 Partial Content`) support for smooth seeking on Android and iOS Safari.
- **Google OAuth2 & Guest Mode:** Browse Trending, search, and play freely as a guest, or sign in with Google to access personalized Home, Subscriptions, Liked Videos, and Playlists.
- **In-Memory Caching:** 8-minute TTL for feeds and 1-hour TTL for `yt-dlp` stream extraction.

## Prerequisites

1. **Rust toolchain** (`cargo` / `rustc`)
2. **yt-dlp** installed and available in `PATH` (or set `YTDLP_PATH` in `.env`)

### Installing `yt-dlp`

- **Windows (winget):**
  ```powershell
  winget install yt-dlp.yt-dlp
  ```
- **macOS (Homebrew):**
  ```bash
  brew install yt-dlp
  ```
- **Linux:**
  ```bash
  sudo curl -L https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp -o /usr/local/bin/yt-dlp
  sudo chmod a+rx /usr/local/bin/yt-dlp
  ```

Keep `yt-dlp` updated anytime via `POST /api/admin/update-ytdlp` or `yt-dlp -U`.

## Google Cloud Setup (Optional for Guest Mode)

1. Open [Google Cloud Console](https://console.cloud.google.com/) and create or select a project.
2. Enable **YouTube Data API v3**.
3. Under **Credentials**:
   - Create an **API Key** and copy it to `YOUTUBE_API_KEY`.
   - Create an **OAuth 2.0 Client ID** (Web application):
     - Add Authorized Redirect URI: `http://localhost:3000/auth/callback` (and your Cloudflare Tunnel domain, e.g. `https://youtoo.yourdomain.com/auth/callback`).
     - Copy Client ID and Client Secret to `GOOGLE_CLIENT_ID` and `GOOGLE_CLIENT_SECRET`.
4. Under **OAuth Consent Screen**, add scopes:
   - `openid`, `email`, `profile`
   - `https://www.googleapis.com/auth/youtube.readonly`

## Configuration & Running Locally

1. Copy `.env.example` to `.env` and fill in your values:
   ```powershell
   Copy-Item .env.example .env
   ```
2. Run the server:
   ```powershell
   cargo run --release
   ```
3. Open `http://localhost:3000` in your browser.

## Exposing via Cloudflare Tunnel (Recommended)

Running on your local PC or home server via Cloudflare Tunnel keeps a residential IP and avoids YouTube data-center bot blocks:

1. Install `cloudflared` (`winget install Cloudflare.cloudflared`).
2. Start a quick tunnel (or configure a named tunnel with your domain):
   ```powershell
   cloudflared tunnel --url http://localhost:3000
   ```
3. Update `GOOGLE_REDIRECT_URI` in `.env` and in Google Cloud Console to match your tunnel HTTPS URL (`https://<your-tunnel-domain>/auth/callback`).
4. On iOS Safari or Android Chrome, open your tunnel URL and tap **Add to Home Screen** to install YouToo as a standalone PWA.

## API Endpoints

- `GET /auth/login` — Redirect to Google OAuth2 consent screen
- `GET /auth/callback` — Exchange code and set signed `HttpOnly`, `SameSite=Lax` session cookie
- `POST /auth/logout` — Clear session
- `GET /api/me` — Current user profile and auth status
- `GET /api/feed/home` — Personalized subscriptions + trending (or trending for guests)
- `GET /api/feed/trending?category=<id>` — Trending videos by category
- `GET /api/feed/subscriptions` — Subscribed channels and recent uploads (auth required)
- `GET /api/search?q=<query>&pageToken=<token>` — Enriched search results
- `GET /api/video/:id` — Video details and related videos
- `GET /api/library` — Liked videos and playlists (auth required)
- `GET /api/stream/:id` — Extract playable video/audio formats via `yt-dlp`
- `GET /api/proxy/:id?mode=video|audio&quality=<format_id>` — `Range`-aware zero-copy media proxy
- `POST /api/admin/update-ytdlp` — Trigger `yt-dlp -U`
- `GET /api/health` — Server and `yt-dlp` health check
