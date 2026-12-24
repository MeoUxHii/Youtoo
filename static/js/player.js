import { state } from './state.js';
import {
  bindMediaSessionHandlers,
  updateMediaSessionMetadata,
  updateMediaSessionPlaybackState,
  updateMediaSessionPosition,
} from './media-session.js';

const PLAY_SVG = '<svg viewBox="0 0 24 24" fill="currentColor"><polygon points="7 5 19 12 7 19 7 5"></polygon></svg>';
const PAUSE_SVG = '<svg viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="5" width="4" height="14" rx="1"></rect><rect x="14" y="5" width="4" height="14" rx="1"></rect></svg>';
const VOLUME_ON_SVG = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"></polygon><path d="M15.54 8.46a5 5 0 0 1 0 7.07"></path><path d="M19.07 4.93a10 10 0 0 1 0 14.14"></path></svg>';
const VOLUME_MUTE_SVG = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"></polygon><line x1="23" y1="9" x2="17" y2="15"></line><line x1="17" y1="9" x2="23" y2="15"></line></svg>';
const CHECK_SVG = '<svg class="dropdown-check" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polyline points="20 6 9 17 4 12"></polyline></svg>';

const SPEED_OPTIONS = [0.5, 0.75, 1, 1.25, 1.5, 2];

function formatTime(sec) {
  if (!Number.isFinite(sec) || sec < 0) return '0:00';
  const total = Math.floor(sec);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  if (h > 0) return `${h}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
  return `${m}:${String(s).padStart(2, '0')}`;
}

export class YouTooPlayer {
  constructor(callbacks) {
    this.callbacks = callbacks;
    this.shell = document.getElementById('playerShell');
    this.videoEl = document.getElementById('videoElement');
    this.audioEl = document.getElementById('audioElement');
    this.audioStage = document.getElementById('audioStage');
    this.audioPoster = document.getElementById('audioPoster');
    this.audioStageTitle = document.getElementById('audioStageTitle');
    this.audioStageChannel = document.getElementById('audioStageChannel');
    this.loader = document.getElementById('playerLoader');
    this.audioModeBtn = document.getElementById('audioModeBtn');
    this.audioModeLabel = document.getElementById('audioModeLabel');
    this.clickSurface = document.getElementById('playerClickSurface');
    this.feedbackBadge = document.getElementById('playFeedbackBadge');
    this.playPauseBtn = document.getElementById('playPauseBtn');
    this.muteBtn = document.getElementById('muteBtn');
    this.volumeSlider = document.getElementById('volumeSlider');
    this.timeDisplay = document.getElementById('timeDisplay');
    this.seekRow = document.getElementById('seekRow');
    this.seekTooltip = document.getElementById('seekTooltip');
    this.seekInput = document.getElementById('seekInput');
    this.seekProgress = document.getElementById('seekProgress');
    this.seekBuffered = document.getElementById('seekBuffered');

    this.speedDropdown = document.getElementById('speedDropdown');
    this.speedTrigger = document.getElementById('speedTrigger');
    this.speedLabel = document.getElementById('speedLabel');
    this.speedMenu = document.getElementById('speedMenu');

    this.qualityDropdown = document.getElementById('qualityDropdown');
    this.qualityTrigger = document.getElementById('qualityTrigger');
    this.qualityLabel = document.getElementById('qualityLabel');
    this.qualityMenu = document.getElementById('qualityMenu');

    this.theaterBtn = document.getElementById('theaterBtn');
    this.watchLayout = document.getElementById('watchLayout');
    this.pipBtn = document.getElementById('pipBtn');
    this.fullscreenBtn = document.getElementById('fullscreenBtn');
    this.backBtn = document.getElementById('backFromWatchBtn');

    this.miniPlayer = document.getElementById('miniPlayer');
    this.miniThumb = document.getElementById('miniThumb');
    this.miniTitle = document.getElementById('miniTitle');
    this.miniSub = document.getElementById('miniSub');
    this.miniPlayPause = document.getElementById('miniPlayPause');
    this.miniAudioToggle = document.getElementById('miniAudioToggle');
    this.miniClose = document.getElementById('miniClose');
    this.miniExpand = document.getElementById('miniPlayerExpand');

    this.hideTimer = null;
    this.isSeeking = false;
    this.dualStream = false;
    this.userVolume = 1;
    this.userMuted = false;
    this.playbackRate = 1;
    this.selectedQualityUrl = '';
    this.retryCount = 0;
    this.isSwitching = false;

    this.renderSpeedMenu();
    this.bindEvents();
    this.bindKeyboardShortcuts();
    this.setupMediaSession();
    this.setupVisibilityHandling();
  }

  get activeMedia() {
    return state.audioOnly ? this.audioEl : this.videoEl;
  }

  closeAllDropdowns() {
    this.speedDropdown.classList.remove('open');
    this.speedMenu.classList.add('hidden');
    this.qualityDropdown.classList.remove('open');
    this.qualityMenu.classList.add('hidden');
  }

  renderSpeedMenu() {
    this.speedMenu.innerHTML = '';
    for (const rate of SPEED_OPTIONS) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = `dropdown-option${this.playbackRate === rate ? ' selected' : ''}`;
      btn.innerHTML = `<span>${rate === 1 ? 'Normal (1x)' : `${rate}x`}</span>${this.playbackRate === rate ? CHECK_SVG : ''}`;
      btn.addEventListener('click', (e) => {
        e.stopPropagation();
        this.playbackRate = rate;
        this.speedLabel.textContent = `${rate}x`;
        this.videoEl.playbackRate = rate;
        this.audioEl.playbackRate = rate;
        updateMediaSessionPosition(this.activeMedia);
        this.renderSpeedMenu();
        this.closeAllDropdowns();
      });
      this.speedMenu.appendChild(btn);
    }
  }

  showFeedbackIcon(isPlaying) {
    this.feedbackBadge.innerHTML = isPlaying ? PLAY_SVG : PAUSE_SVG;
    this.feedbackBadge.classList.remove('animate');
    void this.feedbackBadge.offsetWidth;
    this.feedbackBadge.classList.add('animate');
  }

  applyVolumeToElements() {
    if (state.audioOnly) {
      this.audioEl.volume = this.userVolume;
      this.audioEl.muted = this.userMuted;
      this.videoEl.muted = true;
    } else if (this.dualStream) {
      this.videoEl.muted = true;
      this.audioEl.volume = this.userVolume;
      this.audioEl.muted = this.userMuted;
    } else {
      this.videoEl.volume = this.userVolume;
      this.videoEl.muted = this.userMuted;
      this.audioEl.muted = true;
    }
    this.syncVolumeUI();
  }

  playCurrent() {
    if (state.audioOnly) {
      this.audioEl.playbackRate = this.playbackRate;
      this.audioEl.play().catch(() => {});
    } else if (this.dualStream) {
      this.videoEl.playbackRate = this.playbackRate;
      this.audioEl.playbackRate = this.playbackRate;
      if (Math.abs(this.audioEl.currentTime - this.videoEl.currentTime) > 0.25) {
        this.audioEl.currentTime = this.videoEl.currentTime;
      }
      Promise.all([this.videoEl.play(), this.audioEl.play()]).catch(() => {});
    } else {
      this.videoEl.playbackRate = this.playbackRate;
      this.videoEl.play().catch(() => {});
    }
  }

  pauseCurrent() {
    this.videoEl.pause();
    this.audioEl.pause();
  }

  seekTo(timeSec) {
    const dur = this.activeMedia.duration;
    if (!Number.isFinite(dur) || dur <= 0) return;
    const clamped = Math.max(0, Math.min(dur, timeSec));
    if (state.audioOnly) {
      this.audioEl.currentTime = clamped;
    } else if (this.dualStream) {
      this.videoEl.currentTime = clamped;
      this.audioEl.currentTime = clamped;
    } else {
      this.videoEl.currentTime = clamped;
    }
    updateMediaSessionPosition(this.activeMedia);
  }

  toggleFullscreen() {
    try {
      if (document.fullscreenElement) {
        document.exitFullscreen().catch(() => {});
      } else if (this.shell.requestFullscreen) {
        this.shell.requestFullscreen().catch(() => {});
      } else if (this.videoEl.webkitEnterFullscreen) {
        this.videoEl.webkitEnterFullscreen();
      }
    } catch (err) {
      console.warn('Fullscreen toggle failed:', err.message);
    }
  }

  bindKeyboardShortcuts() {
    document.addEventListener('keydown', (e) => {
      if (!state.isWatchOpen || !state.currentStream) return;
      const tag = document.activeElement?.tagName;
      if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || document.activeElement?.isContentEditable) {
        return;
      }

      if (e.code === 'Space' || e.key.toLowerCase() === 'k') {
        e.preventDefault();
        this.togglePlay(true);
      } else if (e.key === 'ArrowRight') {
        e.preventDefault();
        this.seekTo(this.activeMedia.currentTime + 5);
        this.showControlsTemporarily();
      } else if (e.key === 'ArrowLeft') {
        e.preventDefault();
        this.seekTo(this.activeMedia.currentTime - 5);
        this.showControlsTemporarily();
      } else if (e.key.toLowerCase() === 'l') {
        e.preventDefault();
        this.seekTo(this.activeMedia.currentTime + 10);
      } else if (e.key.toLowerCase() === 'j') {
        e.preventDefault();
        this.seekTo(this.activeMedia.currentTime - 10);
      } else if (e.key.toLowerCase() === 'm') {
        e.preventDefault();
        this.userMuted = !this.userMuted;
        this.applyVolumeToElements();
      } else if (e.key.toLowerCase() === 'f') {
        e.preventDefault();
        this.toggleFullscreen();
      } else if (e.key.toLowerCase() === 't') {
        e.preventDefault();
        const active = this.watchLayout.classList.toggle('theater-mode');
        this.theaterBtn.classList.toggle('active', active);
      }
    });
  }

  bindEvents() {
    this.clickSurface.addEventListener('click', (e) => {
      e.stopPropagation();
      const wasOpen =
        this.speedDropdown.classList.contains('open') ||
        this.qualityDropdown.classList.contains('open');
      if (wasOpen) {
        this.closeAllDropdowns();
        return;
      }
      this.togglePlay(true);
    });

    this.clickSurface.addEventListener('dblclick', (e) => {
      e.stopPropagation();
      this.toggleFullscreen();
    });

    this.playPauseBtn.addEventListener('click', () => this.togglePlay(false));
    this.miniPlayPause.addEventListener('click', () => this.togglePlay(false));

    this.audioModeBtn.addEventListener('click', () => this.toggleAudioMode());
    this.miniAudioToggle.addEventListener('click', () => this.toggleAudioMode());

    this.speedTrigger.addEventListener('click', (e) => {
      e.stopPropagation();
      const willOpen = this.speedMenu.classList.contains('hidden');
      this.closeAllDropdowns();
      if (willOpen) {
        this.speedDropdown.classList.add('open');
        this.speedMenu.classList.remove('hidden');
      }
    });

    this.qualityTrigger.addEventListener('click', (e) => {
      e.stopPropagation();
      const willOpen = this.qualityMenu.classList.contains('hidden');
      this.closeAllDropdowns();
      if (willOpen) {
        this.qualityDropdown.classList.add('open');
        this.qualityMenu.classList.remove('hidden');
      }
    });

    document.addEventListener('click', () => this.closeAllDropdowns());

    this.muteBtn.addEventListener('click', () => {
      this.userMuted = !this.userMuted;
      this.applyVolumeToElements();
    });

    this.volumeSlider.addEventListener('input', () => {
      const val = parseFloat(this.volumeSlider.value);
      this.userVolume = val;
      this.userMuted = val === 0;
      this.applyVolumeToElements();
    });

    this.seekRow.addEventListener('mousemove', (e) => {
      const dur = this.activeMedia.duration;
      if (!Number.isFinite(dur) || dur <= 0) return;
      const rect = this.seekRow.getBoundingClientRect();
      const ratio = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
      this.seekTooltip.textContent = formatTime(ratio * dur);
      this.seekTooltip.style.left = `${ratio * 100}%`;
      this.seekTooltip.classList.remove('hidden');
    });

    this.seekRow.addEventListener('mouseleave', () => {
      this.seekTooltip.classList.add('hidden');
    });

    this.seekInput.addEventListener('input', () => {
      this.isSeeking = true;
      this.seekRow.classList.add('seeking');
      const pct = parseFloat(this.seekInput.value);
      this.seekProgress.style.width = `${pct}%`;
      const dur = this.activeMedia.duration;
      if (Number.isFinite(dur) && dur > 0) {
        const target = (pct / 100) * dur;
        this.timeDisplay.textContent = `${formatTime(target)} / ${formatTime(dur)}`;
      }
    });

    this.seekInput.addEventListener('change', () => {
      const dur = this.activeMedia.duration;
      if (Number.isFinite(dur) && dur > 0) {
        this.seekTo((parseFloat(this.seekInput.value) / 100) * dur);
      }
      this.isSeeking = false;
      this.seekRow.classList.remove('seeking');
    });

    this.theaterBtn.addEventListener('click', () => {
      const active = this.watchLayout.classList.toggle('theater-mode');
      this.theaterBtn.classList.toggle('active', active);
    });

    this.pipBtn.addEventListener('click', async () => {
      if (state.audioOnly) return;
      try {
        if (document.pictureInPictureElement) {
          await document.exitPictureInPicture();
        } else if (document.pictureInPictureEnabled) {
          await this.videoEl.requestPictureInPicture();
        }
      } catch (err) {
        console.warn('PiP failed:', err.message);
      }
    });

    this.fullscreenBtn.addEventListener('click', () => this.toggleFullscreen());

    this.backBtn.addEventListener('click', () => this.callbacks.onMinimize());
    this.miniExpand.addEventListener('click', () => this.callbacks.onExpand());
    this.miniClose.addEventListener('click', () => this.stopAndClose());

    this.shell.addEventListener('mousemove', () => this.showControlsTemporarily());
    this.shell.addEventListener('touchstart', () => this.showControlsTemporarily(), { passive: true });
    this.shell.addEventListener('mouseleave', () => {
      const menuOpen =
        this.speedDropdown.classList.contains('open') ||
        this.qualityDropdown.classList.contains('open');
      if (!this.activeMedia.paused && !state.audioOnly && !menuOpen) {
        this.shell.classList.add('controls-hidden');
      }
    });

    this.videoEl.addEventListener('waiting', () => {
      if (!state.audioOnly) {
        this.loader.classList.remove('hidden');
        if (this.dualStream && !this.audioEl.paused) {
          this.audioEl.pause();
        }
      }
    });

    this.videoEl.addEventListener('playing', () => {
      if (!state.audioOnly) {
        this.loader.classList.add('hidden');
        if (this.dualStream && this.audioEl.paused) {
          this.audioEl.currentTime = this.videoEl.currentTime;
          this.audioEl.play().catch(() => {});
        }
      }
    });

    for (const el of [this.videoEl, this.audioEl]) {
      el.addEventListener('play', () => {
        if (el !== this.activeMedia) return;
        this.retryCount = 0;
        this.syncPlayStateUI();
        updateMediaSessionPlaybackState(true);
        updateMediaSessionPosition(el);
        this.showControlsTemporarily();
      });

      el.addEventListener('pause', () => {
        if (el !== this.activeMedia) return;
        this.syncPlayStateUI();
        updateMediaSessionPlaybackState(false);
        this.shell.classList.remove('controls-hidden');
      });

      el.addEventListener('canplay', () => {
        if (el === this.activeMedia) {
          this.retryCount = 0;
          this.loader.classList.add('hidden');
        }
      });

      el.addEventListener('loadeddata', () => {
        if (el === this.activeMedia) {
          this.retryCount = 0;
          this.loader.classList.add('hidden');
        }
      });

      el.addEventListener('timeupdate', () => {
        if (el !== this.activeMedia || this.isSeeking) return;
        if (!state.audioOnly && this.dualStream && !this.videoEl.paused && !this.audioEl.paused) {
          const drift = Math.abs(this.videoEl.currentTime - this.audioEl.currentTime);
          if (drift > 0.35) {
            this.audioEl.currentTime = this.videoEl.currentTime;
          }
        }
        this.syncTimeUI();
      });

      el.addEventListener('progress', () => {
        if (el !== this.activeMedia) return;
        this.syncBufferedUI();
      });

      el.addEventListener('ended', () => {
        if (el !== this.activeMedia) return;
        this.audioEl.pause();
        this.callbacks.onNextTrack();
      });

      el.addEventListener('error', () => {
        if (this.isSwitching || el !== this.activeMedia || !state.currentStream) return;
        const src = el.getAttribute('src');
        if (!src) return;

        const savedTime = Number.isFinite(el.currentTime) ? el.currentTime : 0;
        const wasPlaying = !el.paused;

        if (this.retryCount < 2) {
          this.retryCount += 1;
          const retryBase = src.split('&_r=')[0];
          const sep = retryBase.includes('?') ? '&' : '?';
          setTimeout(() => {
            if (this.isSwitching || !state.currentStream || el !== this.activeMedia) return;
            el.src = `${retryBase}${sep}_r=${Date.now()}`;
            const onReady = () => {
              el.removeEventListener('loadedmetadata', onReady);
              if (savedTime > 0 && Number.isFinite(el.duration)) {
                el.currentTime = Math.min(savedTime, el.duration);
                if (this.dualStream && el === this.videoEl) {
                  this.audioEl.currentTime = el.currentTime;
                }
              }
              if (wasPlaying) this.playCurrent();
            };
            el.addEventListener('loadedmetadata', onReady);
          }, 900);
          return;
        }

        if (!state.audioOnly && this.tryStepDownQuality()) {
          return;
        }

        this.loader.classList.add('hidden');
        this.callbacks.onError('Stream playback error. Try switching quality or Audio Mode.');
      });
    }
  }

  setupMediaSession() {
    bindMediaSessionHandlers({
      onPlay: () => this.playCurrent(),
      onPause: () => this.pauseCurrent(),
      onSeekBackward: (details) => {
        const offset = details.seekOffset || 10;
        this.seekTo(this.activeMedia.currentTime - offset);
      },
      onSeekForward: (details) => {
        const offset = details.seekOffset || 10;
        this.seekTo(this.activeMedia.currentTime + offset);
      },
      onSeekTo: (details) => {
        if (typeof details.seekTime === 'number') {
          this.seekTo(details.seekTime);
        }
      },
      onPreviousTrack: () => this.callbacks.onPreviousTrack(),
      onNextTrack: () => this.callbacks.onNextTrack(),
    });
  }

  setupVisibilityHandling() {
    document.addEventListener('visibilitychange', () => {
      if (!state.currentStream) return;
      if (document.hidden) {
        if (!state.audioOnly && !this.videoEl.paused && state.currentStream.default_audio_url) {
          state.autoAudioOnHide = true;
          this.switchMode(true, true);
        }
      } else if (state.autoAudioOnHide && state.audioOnly) {
        state.autoAudioOnHide = false;
        this.switchMode(false, !this.audioEl.paused);
      }
    });
  }

  hideLoader() {
    this.loader.classList.add('hidden');
  }

  prepareForNewVideo(video) {
    this.isSwitching = true;
    this.retryCount = 0;
    this.videoEl.pause();
    this.audioEl.pause();
    this.videoEl.removeAttribute('src');
    this.audioEl.removeAttribute('src');
    this.videoEl.poster = video?.thumbnail || '';
    this.videoEl.load();
    this.audioEl.load();
    this.dualStream = false;
    state.currentVideo = video;
    state.currentStream = null;
    state.autoAudioOnHide = false;

    this.seekInput.value = '0';
    this.seekProgress.style.width = '0%';
    this.seekBuffered.style.width = '0%';
    this.timeDisplay.textContent = '0:00 / 0:00';
    this.loader.classList.remove('hidden');
    this.closeAllDropdowns();
    this.updateTrackMetadata(video);
    this.syncPlayStateUI();
  }

  pickPreferredVideoFormat(streamData) {
    const formats = streamData.video_formats || [];
    if (formats.length === 0) return null;

    const conn = navigator.connection || navigator.mozConnection || navigator.webkitConnection;
    const slowNetwork =
      conn &&
      (conn.effectiveType === '2g' ||
        conn.effectiveType === 'slow-2g' ||
        conn.effectiveType === '3g' ||
        (typeof conn.downlink === 'number' && conn.downlink > 0 && conn.downlink < 1.8));

    if (slowNetwork) {
      return (
        formats.find((f) => (f.height || 0) <= 480 && (f.height || 0) >= 360) ||
        formats[formats.length - 1]
      );
    }

    return formats.find((f) => f.height === 1080) || formats[0];
  }

  tryStepDownQuality() {
    const formats = state.currentStream?.video_formats || [];
    if (formats.length < 2) return false;
    const currentIdx = formats.findIndex((f) => f.proxy_url === this.selectedQualityUrl);
    const nextIdx = currentIdx >= 0 ? currentIdx + 1 : 1;
    if (nextIdx >= formats.length) return false;

    const nextFmt = formats[nextIdx];
    this.selectedQualityUrl = nextFmt.proxy_url;
    this.qualityLabel.textContent = nextFmt.label;
    this.populateQualityMenu();
    this.switchQuality(nextFmt.proxy_url, nextFmt.has_audio);
    this.callbacks.onNotice?.(`Switched to ${nextFmt.label} for smoother playback`);
    return true;
  }

  updateTrackMetadata(video) {
    if (!video) return;
    const poster = video.thumbnail || state.currentStream?.thumbnail || '/icons/short_icon.png';
    this.audioPoster.src = poster;
    this.audioStageTitle.textContent = video.title || state.currentStream?.title || '';
    this.audioStageChannel.textContent = video.channel_title || state.currentStream?.uploader || '';
    this.miniThumb.src = poster;
    this.miniTitle.textContent = video.title || state.currentStream?.title || '';
    this.updateMiniSubtitle();
    updateMediaSessionMetadata(video);
  }

  loadStream(video, streamData) {
    this.isSwitching = false;
    this.retryCount = 0;
    state.currentVideo = video;
    state.currentStream = streamData;
    state.autoAudioOnHide = false;

    this.videoEl.pause();
    this.audioEl.pause();
    this.loader.classList.remove('hidden');
    this.updateTrackMetadata(video);

    const preferredVideo = this.pickPreferredVideoFormat(streamData);
    const startAudio = state.audioOnly || !preferredVideo;
    state.audioOnly = startAudio;
    this.dualStream =
      !startAudio &&
      preferredVideo &&
      !preferredVideo.has_audio &&
      Boolean(streamData.default_audio_url);
    this.selectedQualityUrl = startAudio
      ? streamData.default_audio_url || ''
      : preferredVideo?.proxy_url || '';

    this.applyModeVisuals();
    this.populateQualityMenu();

    if (startAudio && streamData.default_audio_url) {
      this.audioEl.src = streamData.default_audio_url;
      this.applyVolumeToElements();
      this.playCurrent();
    } else if (preferredVideo) {
      this.videoEl.src = preferredVideo.proxy_url;
      if (this.dualStream && streamData.default_audio_url) {
        this.audioEl.src = streamData.default_audio_url;
      }
      this.applyVolumeToElements();
      this.playCurrent();
    } else {
      this.loader.classList.add('hidden');
      this.callbacks.onError('No playable stream formats found for this video.');
    }

    this.syncPlayStateUI();
  }

  populateQualityMenu() {
    const stream = state.currentStream;
    this.qualityMenu.innerHTML = '';
    if (!stream) {
      this.qualityLabel.textContent = 'Auto';
      return;
    }

    const formats = state.audioOnly ? stream.audio_formats : stream.video_formats;
    if (!formats || formats.length === 0) {
      this.qualityLabel.textContent = 'Auto';
      return;
    }

    const activeUrl =
      this.selectedQualityUrl ||
      (state.audioOnly ? stream.default_audio_url : stream.default_video_url) ||
      formats[0].proxy_url;
    this.selectedQualityUrl = activeUrl;

    const currentFmt = formats.find((f) => f.proxy_url === activeUrl) || formats[0];
    this.qualityLabel.textContent = currentFmt.label;

    for (const f of formats) {
      const selected = f.proxy_url === currentFmt.proxy_url;
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = `dropdown-option${selected ? ' selected' : ''}`;
      btn.innerHTML = `<span>${f.label}</span>${selected ? CHECK_SVG : ''}`;
      btn.addEventListener('click', (e) => {
        e.stopPropagation();
        this.selectedQualityUrl = f.proxy_url;
        this.qualityLabel.textContent = f.label;
        this.switchQuality(f.proxy_url, f.has_audio);
        this.populateQualityMenu();
        this.closeAllDropdowns();
      });
      this.qualityMenu.appendChild(btn);
    }
  }

  switchQuality(proxyUrl, hasAudio = true) {
    if (!proxyUrl || !state.currentStream) return;
    const wasPlaying = !this.activeMedia.paused;
    const currentTime = this.activeMedia.currentTime || 0;

    this.retryCount = 0;
    this.loader.classList.remove('hidden');

    if (state.audioOnly) {
      this.audioEl.src = proxyUrl;
      const onLoaded = () => {
        this.audioEl.currentTime = currentTime;
        this.audioEl.playbackRate = this.playbackRate;
        if (wasPlaying) this.playCurrent();
        this.audioEl.removeEventListener('loadedmetadata', onLoaded);
      };
      this.audioEl.addEventListener('loadedmetadata', onLoaded);
      return;
    }

    this.dualStream = !hasAudio && Boolean(state.currentStream.default_audio_url);
    this.videoEl.src = proxyUrl;
    if (this.dualStream && this.audioEl.getAttribute('src') !== state.currentStream.default_audio_url) {
      this.audioEl.src = state.currentStream.default_audio_url;
    }
    this.applyVolumeToElements();

    const onLoaded = () => {
      this.videoEl.currentTime = currentTime;
      if (this.dualStream) {
        this.audioEl.currentTime = currentTime;
      }
      this.videoEl.playbackRate = this.playbackRate;
      this.audioEl.playbackRate = this.playbackRate;
      if (wasPlaying) this.playCurrent();
      this.videoEl.removeEventListener('loadedmetadata', onLoaded);
    };
    this.videoEl.addEventListener('loadedmetadata', onLoaded);
  }

  toggleAudioMode() {
    if (!state.currentStream) return;
    if (!state.audioOnly && !state.currentStream.default_audio_url) {
      this.callbacks.onError('Audio-only stream unavailable for this video.');
      return;
    }
    if (state.audioOnly && !state.currentStream.default_video_url) {
      this.callbacks.onError('Video stream unavailable for this track.');
      return;
    }
    state.autoAudioOnHide = false;
    this.switchMode(!state.audioOnly, !this.activeMedia.paused);
  }

  switchMode(toAudio, resumePlayback) {
    const timestamp = this.activeMedia.currentTime || 0;
    this.retryCount = 0;

    if (toAudio) {
      this.videoEl.pause();
      state.audioOnly = true;
      this.selectedQualityUrl = state.currentStream.default_audio_url || '';
      this.applyModeVisuals();
      this.populateQualityMenu();
      this.applyVolumeToElements();

      const audioUrl = state.currentStream.default_audio_url;
      if (!audioUrl) return;

      if (this.audioEl.getAttribute('src') === audioUrl && this.audioEl.readyState >= 1) {
        if (Math.abs(this.audioEl.currentTime - timestamp) > 0.3) {
          this.audioEl.currentTime = timestamp;
        }
        this.audioEl.playbackRate = this.playbackRate;
        if (resumePlayback) this.audioEl.play().catch(() => {});
        this.syncPlayStateUI();
        updateMediaSessionPosition(this.audioEl);
        return;
      }

      this.loader.classList.remove('hidden');
      this.audioEl.src = audioUrl;
      const finishAudio = () => {
        this.audioEl.removeEventListener('loadedmetadata', finishAudio);
        this.audioEl.currentTime = timestamp;
        this.audioEl.playbackRate = this.playbackRate;
        if (resumePlayback) this.audioEl.play().catch(() => {});
        this.loader.classList.add('hidden');
        this.syncPlayStateUI();
        updateMediaSessionPosition(this.audioEl);
      };
      this.audioEl.addEventListener('loadedmetadata', finishAudio);
      return;
    }

    state.audioOnly = false;
    const videoUrl = state.currentStream.default_video_url;
    this.selectedQualityUrl = videoUrl || '';
    this.dualStream = !state.currentStream.default_video_has_audio && Boolean(state.currentStream.default_audio_url);
    this.applyModeVisuals();
    this.populateQualityMenu();
    this.applyVolumeToElements();

    if (!this.dualStream) {
      this.audioEl.pause();
    }

    if (!videoUrl) return;

    const finishVideo = () => {
      this.videoEl.removeEventListener('loadedmetadata', finishVideo);
      this.videoEl.currentTime = timestamp;
      this.videoEl.playbackRate = this.playbackRate;
      if (this.dualStream) {
        this.audioEl.currentTime = timestamp;
        this.audioEl.playbackRate = this.playbackRate;
      }
      if (resumePlayback) this.playCurrent();
      this.loader.classList.add('hidden');
      this.syncPlayStateUI();
      updateMediaSessionPosition(this.videoEl);
    };

    if (this.videoEl.getAttribute('src') === videoUrl && this.videoEl.readyState >= 1) {
      finishVideo();
    } else {
      this.loader.classList.remove('hidden');
      this.videoEl.src = videoUrl;
      this.videoEl.addEventListener('loadedmetadata', finishVideo);
    }
  }

  applyModeVisuals() {
    if (state.audioOnly) {
      this.audioStage.classList.remove('hidden');
      this.shell.classList.add('audio-mode-active');
      this.audioModeBtn.classList.add('active');
      this.audioModeLabel.textContent = 'Video Mode';
      this.pipBtn.classList.add('hidden');
      this.shell.classList.remove('controls-hidden');
    } else {
      this.audioStage.classList.add('hidden');
      this.shell.classList.remove('audio-mode-active');
      this.audioModeBtn.classList.remove('active');
      this.audioModeLabel.textContent = 'Audio Mode';
      this.pipBtn.classList.remove('hidden');
    }
    this.updateMiniSubtitle();
  }

  updateMiniSubtitle() {
    if (!state.currentVideo) return;
    const channel = state.currentVideo.channel_title || state.currentStream?.uploader || 'YouTube';
    const modeTag = state.audioOnly ? 'Audio' : 'Video';
    this.miniSub.textContent = `${modeTag} · ${channel}`;
  }

  togglePlay(showFeedback = false) {
    if (!state.currentStream) return;
    const willPlay = this.activeMedia.paused;
    if (willPlay) {
      this.playCurrent();
    } else {
      this.pauseCurrent();
    }
    if (showFeedback) {
      this.showFeedbackIcon(willPlay);
    }
  }

  syncPlayStateUI() {
    const playing = !this.activeMedia.paused;
    const icon = playing ? PAUSE_SVG : PLAY_SVG;
    this.playPauseBtn.innerHTML = icon;
    this.miniPlayPause.innerHTML = icon;
  }

  syncVolumeUI() {
    this.muteBtn.innerHTML = this.userMuted || this.userVolume === 0 ? VOLUME_MUTE_SVG : VOLUME_ON_SVG;
    this.volumeSlider.value = this.userMuted ? '0' : String(this.userVolume);
  }

  syncTimeUI() {
    const m = this.activeMedia;
    const cur = m.currentTime || 0;
    const dur = m.duration || 0;
    this.timeDisplay.textContent = `${formatTime(cur)} / ${formatTime(dur)}`;
    if (dur > 0) {
      const pct = (cur / dur) * 100;
      this.seekInput.value = String(pct);
      this.seekProgress.style.width = `${pct}%`;
    }
  }

  syncBufferedUI() {
    const m = this.activeMedia;
    const dur = m.duration;
    if (!dur || m.buffered.length === 0) return;
    const end = m.buffered.end(m.buffered.length - 1);
    const pct = Math.min(100, (end / dur) * 100);
    this.seekBuffered.style.width = `${pct}%`;
  }

  showControlsTemporarily() {
    this.shell.classList.remove('controls-hidden');
    clearTimeout(this.hideTimer);
    const menuOpen =
      this.speedDropdown.classList.contains('open') ||
      this.qualityDropdown.classList.contains('open');
    if (!this.activeMedia.paused && !state.audioOnly && !menuOpen) {
      this.hideTimer = setTimeout(() => {
        this.shell.classList.add('controls-hidden');
      }, 2600);
    }
  }

  setMiniPlayerVisible(visible) {
    if (visible && state.currentVideo) {
      this.miniPlayer.classList.remove('hidden');
    } else {
      this.miniPlayer.classList.add('hidden');
    }
  }

  stopAndClose() {
    this.isSwitching = true;
    this.videoEl.pause();
    this.audioEl.pause();
    this.videoEl.removeAttribute('src');
    this.audioEl.removeAttribute('src');
    this.dualStream = false;
    state.currentVideo = null;
    state.currentStream = null;
    this.setMiniPlayerVisible(false);
    updateMediaSessionPlaybackState(false);
  }
}
