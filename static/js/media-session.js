export function updateMediaSessionMetadata(video) {
  if (!('mediaSession' in navigator) || !video) return;

  const artwork = video.thumbnail
    ? [
        { src: video.thumbnail, sizes: '512x512', type: 'image/jpeg' },
        { src: video.thumbnail, sizes: '1280x720', type: 'image/jpeg' },
      ]
    : [{ src: '/icons/short_icon.png', sizes: '512x512', type: 'image/png' }];

  navigator.mediaSession.metadata = new MediaMetadata({
    title: video.title || 'YouToo',
    artist: video.channel_title || video.uploader || 'YouTube',
    album: 'YouToo',
    artwork,
  });
}

export function updateMediaSessionPlaybackState(isPlaying) {
  if (!('mediaSession' in navigator)) return;
  navigator.mediaSession.playbackState = isPlaying ? 'playing' : 'paused';
}

export function updateMediaSessionPosition(mediaEl) {
  if (!('mediaSession' in navigator) || !('setPositionState' in navigator.mediaSession)) return;
  if (!mediaEl || !Number.isFinite(mediaEl.duration) || mediaEl.duration <= 0) return;
  try {
    navigator.mediaSession.setPositionState({
      duration: mediaEl.duration,
      playbackRate: mediaEl.playbackRate || 1,
      position: Math.min(mediaEl.currentTime || 0, mediaEl.duration),
    });
  } catch (err) {
    console.warn('MediaSession position update skipped:', err.message);
  }
}

export function bindMediaSessionHandlers(handlers) {
  if (!('mediaSession' in navigator)) return;

  const entries = [
    ['play', handlers.onPlay],
    ['pause', handlers.onPause],
    ['seekbackward', handlers.onSeekBackward],
    ['seekforward', handlers.onSeekForward],
    ['seekto', handlers.onSeekTo],
    ['previoustrack', handlers.onPreviousTrack],
    ['nexttrack', handlers.onNextTrack],
  ];

  for (const [action, fn] of entries) {
    try {
      navigator.mediaSession.setActionHandler(action, fn || null);
    } catch (err) {
      console.warn(`MediaSession action ${action} unsupported`);
    }
  }
}
