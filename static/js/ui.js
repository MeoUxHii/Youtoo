export function formatViews(count) {
  if (count === null || count === undefined) return '';
  if (count >= 1_000_000_000) return `${(count / 1_000_000_000).toFixed(1)}B views`;
  if (count >= 1_000_000) return `${(count / 1_000_000).toFixed(1)}M views`;
  if (count >= 1_000) return `${(count / 1_000).toFixed(1)}K views`;
  return `${count} views`;
}

export function formatRelativeDate(iso) {
  if (!iso) return '';
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return '';
  const diffSec = Math.floor((Date.now() - date.getTime()) / 1000);
  if (diffSec < 3600) return `${Math.max(1, Math.floor(diffSec / 60))}m ago`;
  if (diffSec < 86400) return `${Math.floor(diffSec / 3600)}h ago`;
  if (diffSec < 2592000) return `${Math.floor(diffSec / 86400)}d ago`;
  if (diffSec < 31536000) return `${Math.floor(diffSec / 2592000)}mo ago`;
  return `${Math.floor(diffSec / 31536000)}y ago`;
}

const entityDecoder = document.createElement('textarea');

export function escapeHtml(str) {
  entityDecoder.innerHTML = String(str || '');
  const decoded = entityDecoder.value;
  return decoded
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

export function showToast(message) {
  const container = document.getElementById('toastContainer');
  const el = document.createElement('div');
  el.className = 'toast';
  el.textContent = message;
  container.appendChild(el);
  setTimeout(() => el.remove(), 3600);
}

export function renderAuthArea(user, onLogout) {
  const container = document.getElementById('authArea');
  if (user.authenticated) {
    const avatar = user.avatar || '/icons/short_icon.png';
    container.innerHTML = `
      <div class="user-pill">
        <img class="user-avatar" src="${escapeHtml(avatar)}" alt="${escapeHtml(user.name)}">
        <span>${escapeHtml(user.name)}</span>
      </div>
      <button class="pill-btn outlined-btn compact-btn" id="logoutBtn">Sign out</button>
    `;
    document.getElementById('logoutBtn').addEventListener('click', onLogout);
  } else if (user.oauth_configured) {
    container.innerHTML = `<a href="/auth/login" class="pill-btn primary-btn compact-btn">Sign in</a>`;
  } else {
    container.innerHTML = `<span class="section-subtitle">Guest</span>`;
  }
}

export function renderSkeletonGrid(container, count = 8) {
  const cards = Array.from({ length: count })
    .map(
      () => `
      <div class="skeleton-card">
        <div class="skeleton-thumb"></div>
        <div class="skeleton-lines">
          <div class="skeleton-bar"></div>
          <div class="skeleton-bar short"></div>
        </div>
      </div>`
    )
    .join('');
  container.innerHTML = `<div class="video-grid">${cards}</div>`;
}

export function renderStatePanel(container, title, message, actionHtml = '') {
  container.innerHTML = `
    <div class="state-panel">
      <h2>${escapeHtml(title)}</h2>
      <p>${escapeHtml(message)}</p>
      ${actionHtml}
    </div>
  `;
}

export function createVideoGrid(videos, onSelect, onPrefetch) {
  const grid = document.createElement('div');
  grid.className = 'video-grid';

  for (const video of videos) {
    const card = document.createElement('article');
    card.className = 'video-card';
    const metaParts = [formatViews(video.view_count), formatRelativeDate(video.published_at)].filter(Boolean);

    card.innerHTML = `
      <div class="thumb-wrap">
        <img class="thumb-img" src="${escapeHtml(video.thumbnail)}" alt="${escapeHtml(video.title)}" loading="lazy">
        ${video.duration ? `<span class="duration-badge">${escapeHtml(video.duration)}</span>` : ''}
        <span class="play-badge">
          <svg viewBox="0 0 24 24" fill="currentColor"><polygon points="8 5 19 12 8 19 8 5"></polygon></svg>
        </span>
      </div>
      <div class="card-body">
        <h3 class="card-title">${escapeHtml(video.title)}</h3>
        <div class="card-channel">${escapeHtml(video.channel_title)}</div>
        ${metaParts.length ? `<div class="card-meta">${escapeHtml(metaParts.join(' · '))}</div>` : ''}
      </div>
    `;
    let hoverTimer = null;
    if (onPrefetch) {
      card.addEventListener('mouseenter', () => {
        hoverTimer = setTimeout(() => onPrefetch(video.id), 350);
      });
      card.addEventListener('mouseleave', () => clearTimeout(hoverTimer));
    }
    card.addEventListener('click', () => {
      clearTimeout(hoverTimer);
      onSelect(video);
    });
    grid.appendChild(card);
  }

  return grid;
}

export function renderWatchMeta(video) {
  const container = document.getElementById('watchMeta');
  const statsParts = [
    formatViews(video.view_count),
    video.like_count ? `${formatViews(video.like_count).replace(' views', '')} likes` : '',
    formatRelativeDate(video.published_at),
  ].filter(Boolean);

  const avatar = video.channel_avatar || '/icons/short_icon.png';
  const desc = video.description || '';

  container.innerHTML = `
    <h1 class="watch-title">${escapeHtml(video.title)}</h1>
    <div class="watch-subrow">
      <div class="watch-channel">
        <img class="watch-channel-avatar" src="${escapeHtml(avatar)}" alt="${escapeHtml(video.channel_title)}">
        <span class="watch-channel-name">${escapeHtml(video.channel_title)}</span>
      </div>
      <div class="watch-stats">${escapeHtml(statsParts.join(' · '))}</div>
    </div>
    ${
      desc
        ? `<button class="desc-toggle" id="descToggle">Show more ›</button>
           <p class="watch-description" id="watchDesc">${escapeHtml(desc)}</p>`
        : ''
    }
  `;

  const toggle = document.getElementById('descToggle');
  if (toggle) {
    toggle.addEventListener('click', () => {
      const p = document.getElementById('watchDesc');
      const expanded = p.classList.toggle('expanded');
      toggle.textContent = expanded ? 'Show less ›' : 'Show more ›';
    });
  }
}

export function renderRelatedList(videos, onSelect, onPrefetch) {
  const container = document.getElementById('relatedList');
  container.innerHTML = '';

  if (!videos || videos.length === 0) {
    container.innerHTML = `<p class="section-subtitle">No related videos available.</p>`;
    return;
  }

  for (const video of videos) {
    const card = document.createElement('article');
    card.className = 'related-card';
    const metaParts = [video.channel_title, formatViews(video.view_count)].filter(Boolean);
    card.innerHTML = `
      <div class="related-thumb-wrap">
        <img src="${escapeHtml(video.thumbnail)}" alt="${escapeHtml(video.title)}" loading="lazy">
        ${video.duration ? `<span class="duration-badge">${escapeHtml(video.duration)}</span>` : ''}
      </div>
      <div class="related-info">
        <div class="related-title">${escapeHtml(video.title)}</div>
        <div class="related-meta">${escapeHtml(metaParts.join(' · '))}</div>
      </div>
    `;
    let hoverTimer = null;
    if (onPrefetch) {
      card.addEventListener('mouseenter', () => {
        hoverTimer = setTimeout(() => onPrefetch(video.id), 350);
      });
      card.addEventListener('mouseleave', () => clearTimeout(hoverTimer));
    }
    card.addEventListener('click', () => {
      clearTimeout(hoverTimer);
      onSelect(video);
    });
    container.appendChild(card);
  }
}
