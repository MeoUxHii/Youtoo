import { api } from './api.js';
import { markVideoWatched, state } from './state.js';
import { YouTooPlayer } from './player.js';
import {
  createVideoGrid,
  escapeHtml,
  renderAuthArea,
  renderRelatedList,
  renderSkeletonGrid,
  renderStatePanel,
  renderWatchMeta,
  showToast,
} from './ui.js';

const TRENDING_CATEGORIES = [
  { id: '0', label: 'All' },
  { id: '10', label: 'Music' },
  { id: '20', label: 'Gaming' },
  { id: '24', label: 'Entertainment' },
  { id: '28', label: 'Science & Tech' },
  { id: '17', label: 'Sports' },
  { id: '25', label: 'News' },
];

const appShell = document.getElementById('appShell');
const feedView = document.getElementById('feedView');
const watchView = document.getElementById('watchView');
const feedHeader = document.getElementById('feedHeader');
const categoryBar = document.getElementById('categoryBar');
const feedContainer = document.getElementById('feedContainer');
const desktopSearchInput = document.getElementById('desktopSearchInput');
const desktopSearchClear = document.getElementById('desktopSearchClear');
const desktopSuggestMenu = document.getElementById('desktopSuggestMenu');
const mobileSearchOverlay = document.getElementById('mobileSearchOverlay');
const mobileSearchInput = document.getElementById('mobileSearchInput');
const mobileSuggestMenu = document.getElementById('mobileSuggestMenu');

let player = null;
let activeLoadController = null;
let loadSeq = 0;
const prefetchedIds = new Set();

function prefetchVideo(videoId) {
  if (!videoId || prefetchedIds.has(videoId)) return;
  prefetchedIds.add(videoId);
  api.getStream(videoId).catch(() => {
    prefetchedIds.delete(videoId);
  });
}

function setActiveNav(route) {
  document.querySelectorAll('[data-route]').forEach((btn) => {
    btn.classList.toggle('active', btn.dataset.route === route);
  });
}

function showFeedView() {
  state.isWatchOpen = false;
  appShell.classList.remove('watching-mode', 'drawer-open');
  watchView.classList.add('hidden');
  feedView.classList.remove('hidden');
  player.setMiniPlayerVisible(Boolean(state.currentVideo));
}

function showWatchView() {
  state.isWatchOpen = true;
  appShell.classList.add('watching-mode');
  appShell.classList.remove('drawer-open');
  feedView.classList.add('hidden');
  watchView.classList.remove('hidden');
  player.setMiniPlayerVisible(false);
  window.scrollTo({ top: 0, behavior: 'instant' });
}

function buildFilteredRelated(currentId, rawRelated) {
  const seen = new Set([currentId, ...state.watchedIds]);
  const filtered = [];

  for (const item of rawRelated || []) {
    if (item && item.id && !seen.has(item.id)) {
      seen.add(item.id);
      filtered.push(item);
    }
  }

  if (filtered.length < 8) {
    const pool = [...state.homeItems, ...state.trendingItems];
    for (const item of pool) {
      if (item && item.id && !seen.has(item.id)) {
        seen.add(item.id);
        filtered.push(item);
        if (filtered.length >= 12) break;
      }
    }
  }

  return filtered;
}

async function openVideo(video, pushUrl = true) {
  if (state.currentVideo && state.currentVideo.id !== video.id) {
    state.historyStack.push(state.currentVideo);
  }
  markVideoWatched(video.id);

  loadSeq += 1;
  const seq = loadSeq;
  if (activeLoadController) {
    activeLoadController.abort();
  }
  activeLoadController = new AbortController();
  const { signal } = activeLoadController;

  showWatchView();
  player.prepareForNewVideo(video);

  if (pushUrl) {
    history.pushState({ view: 'watch', id: video.id }, '', `/watch?v=${encodeURIComponent(video.id)}`);
  }

  renderWatchMeta(video);
  renderRelatedList([], (v) => openVideo(v));

  api
    .getVideoDetail(video.id, signal)
    .then((detail) => {
      if (seq !== loadSeq) return;
      const fullVideo = detail.video || video;
      state.currentVideo = fullVideo;
      state.relatedVideos = buildFilteredRelated(fullVideo.id, detail.related || []);
      renderWatchMeta(fullVideo);
      renderRelatedList(state.relatedVideos, (v) => openVideo(v), prefetchVideo);
      player.updateTrackMetadata(fullVideo);
      if (state.relatedVideos.length > 0) {
        setTimeout(() => {
          if (seq === loadSeq) prefetchVideo(state.relatedVideos[0].id);
        }, 1200);
      }
    })
    .catch((err) => {
      if (err.name !== 'AbortError') {
        console.warn('Video detail fetch warning:', err.message);
      }
    });

  try {
    const streamData = await api.getStream(video.id, signal);
    if (seq !== loadSeq) return;
    player.loadStream(state.currentVideo || video, streamData);
  } catch (err) {
    if (err.name === 'AbortError' || seq !== loadSeq) return;
    console.error('Failed to extract video stream:', err);
    player.hideLoader();
    showToast(err.message || 'Unable to extract video stream.');
  }
}

async function loadHome(append = false) {
  state.route = 'home';
  state.previousFeedRoute = 'home';
  setActiveNav('home');
  showFeedView();
  categoryBar.classList.add('hidden');
  feedHeader.innerHTML = `
    <h1 class="section-title">Home</h1>
    <p class="section-subtitle">${state.user.authenticated ? 'Personalized Feed' : 'Fresh Mix & Trending'}</p>
  `;

  if (!append) {
    state.homeItems = [];
    state.homeNextToken = null;
    renderSkeletonGrid(feedContainer);
  }

  try {
    const data = await api.getHomeFeed(append ? state.homeNextToken || '' : '');
    const incoming = data.items || [];
    const existingIds = new Set(state.homeItems.map((v) => v.id));
    for (const item of incoming) {
      if (!existingIds.has(item.id)) {
        existingIds.add(item.id);
        state.homeItems.push(item);
      }
    }
    state.homeNextToken = data.next_page_token || null;

    feedContainer.innerHTML = '';
    if (state.homeItems.length === 0) {
      renderStatePanel(feedContainer, 'No videos yet', 'Search for any video above to start watching ad-free.');
      return;
    }
    feedContainer.appendChild(createVideoGrid(state.homeItems, (v) => openVideo(v), prefetchVideo));

    if (state.homeNextToken) {
      const wrap = document.createElement('div');
      wrap.className = 'load-more-wrap';
      const btn = document.createElement('button');
      btn.className = 'pill-btn outlined-btn';
      btn.textContent = 'Load more videos';
      btn.addEventListener('click', () => loadHome(true));
      wrap.appendChild(btn);
      feedContainer.appendChild(wrap);
    }
  } catch (err) {
    renderStatePanel(
      feedContainer,
      'Home feed unavailable',
      err.message || 'Configure YOUTUBE_API_KEY in .env, or use Search to stream via yt-dlp.'
    );
  }
}

function renderTrendingChips() {
  categoryBar.classList.remove('hidden');
  categoryBar.innerHTML = '';
  for (const cat of TRENDING_CATEGORIES) {
    const btn = document.createElement('button');
    btn.className = `chip-btn${state.trendingCategory === cat.id ? ' active' : ''}`;
    btn.textContent = cat.label;
    btn.addEventListener('click', () => {
      state.trendingCategory = cat.id;
      loadTrending();
    });
    categoryBar.appendChild(btn);
  }
}

async function loadTrending(append = false) {
  state.route = 'trending';
  state.previousFeedRoute = 'trending';
  setActiveNav('trending');
  showFeedView();
  feedHeader.innerHTML = `
    <h1 class="section-title">Trending</h1>
    <p class="section-subtitle">Most popular videos</p>
  `;
  renderTrendingChips();

  if (!append) {
    state.trendingItems = [];
    state.trendingNextToken = null;
    renderSkeletonGrid(feedContainer);
  }

  try {
    const data = await api.getTrending(state.trendingCategory, append ? state.trendingNextToken || '' : '');
    const incoming = data.items || [];
    const existingIds = new Set(state.trendingItems.map((v) => v.id));
    for (const item of incoming) {
      if (!existingIds.has(item.id)) {
        existingIds.add(item.id);
        state.trendingItems.push(item);
      }
    }
    state.trendingNextToken = data.next_page_token || null;

    feedContainer.innerHTML = '';
    if (state.trendingItems.length === 0) {
      renderStatePanel(feedContainer, 'No trending videos', 'Try another category.');
      return;
    }
    feedContainer.appendChild(createVideoGrid(state.trendingItems, (v) => openVideo(v), prefetchVideo));

    if (state.trendingNextToken) {
      const wrap = document.createElement('div');
      wrap.className = 'load-more-wrap';
      const btn = document.createElement('button');
      btn.className = 'pill-btn outlined-btn';
      btn.textContent = 'Load more';
      btn.addEventListener('click', () => loadTrending(true));
      wrap.appendChild(btn);
      feedContainer.appendChild(wrap);
    }
  } catch (err) {
    renderStatePanel(feedContainer, 'Trending unavailable', err.message || 'Check YOUTUBE_API_KEY configuration.');
  }
}

async function loadSubscriptions() {
  state.route = 'subscriptions';
  state.previousFeedRoute = 'subscriptions';
  setActiveNav('subscriptions');
  showFeedView();
  categoryBar.classList.add('hidden');
  feedHeader.innerHTML = `
    <h1 class="section-title">Subscriptions</h1>
    <p class="section-subtitle">Channels you follow</p>
  `;

  if (!state.user.authenticated) {
    const cta = state.user.oauth_configured
      ? `<a href="/auth/login" class="pill-btn primary-btn">Sign in with Google</a>`
      : '';
    renderStatePanel(
      feedContainer,
      'Sign in for Subscriptions',
      'Connect your Google account to see uploads from your subscribed channels.',
      cta
    );
    return;
  }

  renderSkeletonGrid(feedContainer);
  try {
    const data = await api.getSubscriptions();
    feedContainer.innerHTML = '';

    if (data.channels && data.channels.length > 0) {
      const strip = document.createElement('div');
      strip.className = 'channels-strip';
      for (const ch of data.channels) {
        const pill = document.createElement('div');
        pill.className = 'channel-pill-card';
        pill.innerHTML = `
          <img class="channel-pill-avatar" src="${escapeHtml(ch.thumbnail || '/icons/short_icon.png')}" alt="${escapeHtml(ch.title)}" loading="lazy">
          <span class="channel-pill-name">${escapeHtml(ch.title)}</span>
        `;
        strip.appendChild(pill);
      }
      feedContainer.appendChild(strip);
    }

    if (data.videos && data.videos.length > 0) {
      feedContainer.appendChild(createVideoGrid(data.videos, (v) => openVideo(v), prefetchVideo));
    } else {
      renderStatePanel(feedContainer, 'No recent uploads', 'Subscribed channel uploads will appear here.');
    }
  } catch (err) {
    renderStatePanel(feedContainer, 'Unable to load subscriptions', err.message);
  }
}

async function loadLibrary() {
  state.route = 'library';
  state.previousFeedRoute = 'library';
  setActiveNav('library');
  showFeedView();
  categoryBar.classList.add('hidden');
  feedHeader.innerHTML = `
    <h1 class="section-title">Library</h1>
    <p class="section-subtitle">Liked videos & playlists</p>
  `;

  if (!state.user.authenticated) {
    const cta = state.user.oauth_configured
      ? `<a href="/auth/login" class="pill-btn primary-btn">Sign in with Google</a>`
      : '';
    renderStatePanel(
      feedContainer,
      'Sign in for Library',
      'Access your liked videos and saved playlists across devices.',
      cta
    );
    return;
  }

  renderSkeletonGrid(feedContainer);
  try {
    const data = await api.getLibrary();
    feedContainer.innerHTML = '';

    if (data.liked && data.liked.length > 0) {
      const h = document.createElement('h2');
      h.className = 'subsection-heading';
      h.textContent = 'Liked Videos';
      feedContainer.appendChild(h);
      feedContainer.appendChild(createVideoGrid(data.liked, (v) => openVideo(v)));
    }

    if (data.playlists && data.playlists.length > 0) {
      const h = document.createElement('h2');
      h.className = 'subsection-heading';
      h.textContent = 'Playlists';
      feedContainer.appendChild(h);

      const grid = document.createElement('div');
      grid.className = 'video-grid';
      for (const pl of data.playlists) {
        const card = document.createElement('article');
        card.className = 'video-card';
        card.innerHTML = `
          <div class="thumb-wrap">
            <img class="thumb-img" src="${escapeHtml(pl.thumbnail || '/icons/short_icon.png')}" alt="${escapeHtml(pl.title)}" loading="lazy">
            <span class="duration-badge">${pl.item_count} videos</span>
          </div>
          <div class="card-body">
            <h3 class="card-title">${escapeHtml(pl.title)}</h3>
            <div class="card-meta">Playlist</div>
          </div>
        `;
        grid.appendChild(card);
      }
      feedContainer.appendChild(grid);
    }

    if ((!data.liked || data.liked.length === 0) && (!data.playlists || data.playlists.length === 0)) {
      renderStatePanel(feedContainer, 'Your library is empty', 'Videos you like on YouTube will appear here.');
    }
  } catch (err) {
    renderStatePanel(feedContainer, 'Unable to load library', err.message);
  }
}

async function runSearch(query, append = false) {
  const trimmed = query.trim();
  if (!trimmed) return;

  state.route = 'search';
  state.previousFeedRoute = 'search';
  state.searchQuery = trimmed;
  desktopSearchInput.value = trimmed;
  mobileSearchInput.value = trimmed;
  desktopSearchClear.classList.remove('hidden');

  setActiveNav('');
  showFeedView();
  categoryBar.classList.add('hidden');
  feedHeader.innerHTML = `
    <h1 class="section-title">Search</h1>
    <p class="section-subtitle">${escapeHtml(trimmed)}</p>
  `;

  if (!append) {
    state.searchItems = [];
    state.searchNextToken = null;
    renderSkeletonGrid(feedContainer);
  }

  try {
    const data = await api.search(trimmed, append ? state.searchNextToken : '');
    state.searchItems = append ? [...state.searchItems, ...(data.items || [])] : data.items || [];
    state.searchNextToken = data.next_page_token || null;

    feedContainer.innerHTML = '';
    if (state.searchItems.length === 0) {
      renderStatePanel(feedContainer, 'No results found', `No videos matched "${trimmed}".`);
      return;
    }

    feedContainer.appendChild(createVideoGrid(state.searchItems, (v) => openVideo(v), prefetchVideo));

    if (state.searchNextToken) {
      const wrap = document.createElement('div');
      wrap.className = 'load-more-wrap';
      const btn = document.createElement('button');
      btn.className = 'pill-btn outlined-btn';
      btn.textContent = 'Load more';
      btn.addEventListener('click', () => runSearch(trimmed, true));
      wrap.appendChild(btn);
      feedContainer.appendChild(wrap);
    }
  } catch (err) {
    renderStatePanel(feedContainer, 'Search failed', err.message);
  }
}

function navigateTo(route, pushUrl = true) {
  if (pushUrl) {
    const path = route === 'home' ? '/' : `/${route}`;
    history.pushState({ route }, '', path);
  }
  switch (route) {
    case 'trending':
      loadTrending();
      break;
    case 'subscriptions':
      loadSubscriptions();
      break;
    case 'library':
      loadLibrary();
      break;
    default:
      loadHome();
      break;
  }
}

function setupSearchAutocomplete(inputEl, menuEl, onSubmitQuery) {
  let debounceTimer = null;
  let activeIndex = -1;
  let items = [];

  const hideMenu = () => {
    menuEl.classList.add('hidden');
    menuEl.innerHTML = '';
    activeIndex = -1;
    items = [];
  };

  const renderMenu = (suggestions) => {
    items = suggestions;
    activeIndex = -1;
    if (!suggestions || suggestions.length === 0) {
      hideMenu();
      return;
    }
    menuEl.innerHTML = '';
    suggestions.forEach((text, idx) => {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'suggest-item';
      btn.innerHTML = `
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
          <circle cx="11" cy="11" r="7"></circle>
          <line x1="16.5" y1="16.5" x2="21" y2="21"></line>
        </svg>
        <span>${escapeHtml(text)}</span>
      `;
      btn.addEventListener('mousedown', (e) => {
        e.preventDefault();
        inputEl.value = text;
        hideMenu();
        onSubmitQuery(text);
      });
      btn.addEventListener('mouseenter', () => {
        activeIndex = idx;
        menuEl.querySelectorAll('.suggest-item').forEach((el, i) => {
          el.classList.toggle('active', i === activeIndex);
        });
      });
      menuEl.appendChild(btn);
    });
    menuEl.classList.remove('hidden');
  };

  inputEl.addEventListener('input', () => {
    const q = inputEl.value.trim();
    clearTimeout(debounceTimer);
    if (!q) {
      hideMenu();
      return;
    }
    debounceTimer = setTimeout(async () => {
      try {
        const res = await api.suggest(q);
        if (inputEl.value.trim() === q) {
          renderMenu(res.suggestions || []);
        }
      } catch (err) {
        hideMenu();
      }
    }, 150);
  });

  inputEl.addEventListener('keydown', (e) => {
    if (menuEl.classList.contains('hidden') || items.length === 0) return;
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      activeIndex = (activeIndex + 1) % items.length;
      inputEl.value = items[activeIndex];
      menuEl.querySelectorAll('.suggest-item').forEach((el, i) => {
        el.classList.toggle('active', i === activeIndex);
      });
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      activeIndex = (activeIndex - 1 + items.length) % items.length;
      inputEl.value = items[activeIndex];
      menuEl.querySelectorAll('.suggest-item').forEach((el, i) => {
        el.classList.toggle('active', i === activeIndex);
      });
    } else if (e.key === 'Escape') {
      hideMenu();
    }
  });

  inputEl.addEventListener('blur', () => {
    setTimeout(hideMenu, 140);
  });

  return { hideMenu };
}

function bindGlobalEvents() {
  const desktopAC = setupSearchAutocomplete(desktopSearchInput, desktopSuggestMenu, (q) => {
    history.pushState({ route: 'search', q }, '', `/search?q=${encodeURIComponent(q)}`);
    runSearch(q);
  });

  const mobileAC = setupSearchAutocomplete(mobileSearchInput, mobileSuggestMenu, (q) => {
    mobileSearchOverlay.classList.add('hidden');
    history.pushState({ route: 'search', q }, '', `/search?q=${encodeURIComponent(q)}`);
    runSearch(q);
  });

  document.getElementById('sidebarToggle').addEventListener('click', () => {
    if (state.isWatchOpen) {
      appShell.classList.toggle('drawer-open');
    } else {
      appShell.classList.toggle('sidebar-collapsed');
    }
  });

  document.getElementById('brandLink').addEventListener('click', (e) => {
    e.preventDefault();
    navigateTo('home');
  });

  document.querySelectorAll('[data-route]').forEach((btn) => {
    btn.addEventListener('click', () => navigateTo(btn.dataset.route));
  });

  document.getElementById('desktopSearchForm').addEventListener('submit', (e) => {
    e.preventDefault();
    desktopAC.hideMenu();
    const q = desktopSearchInput.value.trim();
    if (q) {
      history.pushState({ route: 'search', q }, '', `/search?q=${encodeURIComponent(q)}`);
      runSearch(q);
    }
  });

  desktopSearchInput.addEventListener('input', () => {
    desktopSearchClear.classList.toggle('hidden', !desktopSearchInput.value);
  });

  desktopSearchClear.addEventListener('click', () => {
    desktopSearchInput.value = '';
    desktopSearchClear.classList.add('hidden');
    desktopAC.hideMenu();
    desktopSearchInput.focus();
  });

  document.getElementById('mobileSearchTrigger').addEventListener('click', () => {
    mobileSearchOverlay.classList.remove('hidden');
    mobileSearchInput.focus();
  });

  document.getElementById('mobileSearchClose').addEventListener('click', () => {
    mobileAC.hideMenu();
    mobileSearchOverlay.classList.add('hidden');
  });

  document.getElementById('mobileSearchForm').addEventListener('submit', (e) => {
    e.preventDefault();
    mobileAC.hideMenu();
    const q = mobileSearchInput.value.trim();
    if (q) {
      mobileSearchOverlay.classList.add('hidden');
      history.pushState({ route: 'search', q }, '', `/search?q=${encodeURIComponent(q)}`);
      runSearch(q);
    }
  });

  window.addEventListener('popstate', () => handleInitialLocation());
}

function handleInitialLocation() {
  const path = window.location.pathname;
  const params = new URLSearchParams(window.location.search);

  if (path === '/watch' && params.get('v')) {
    const id = params.get('v');
    openVideo(
      {
        id,
        title: 'Loading...',
        channel_title: 'YouTube',
        thumbnail: `https://i.ytimg.com/vi/${id}/hqdefault.jpg`,
      },
      false
    );
    return;
  }

  if (path === '/search' && params.get('q')) {
    runSearch(params.get('q'), false);
    return;
  }

  if (path === '/trending') {
    navigateTo('trending', false);
  } else if (path === '/subscriptions') {
    navigateTo('subscriptions', false);
  } else if (path === '/library') {
    navigateTo('library', false);
  } else {
    navigateTo('home', false);
  }
}

async function registerServiceWorker() {
  if ('serviceWorker' in navigator) {
    try {
      await navigator.serviceWorker.register('/sw.js');
    } catch (err) {
      console.warn('Service worker registration skipped:', err.message);
    }
  }
}

async function init() {
  player = new YouTooPlayer({
    onMinimize: () => {
      showFeedView();
      if (window.location.pathname === '/watch') {
        const backPath = state.previousFeedRoute === 'home' ? '/' : `/${state.previousFeedRoute}`;
        history.pushState({ route: state.previousFeedRoute }, '', backPath);
      }
    },
    onExpand: () => {
      if (state.currentVideo) {
        showWatchView();
        history.pushState(
          { view: 'watch', id: state.currentVideo.id },
          '',
          `/watch?v=${encodeURIComponent(state.currentVideo.id)}`
        );
      }
    },
    onNextTrack: () => {
      if (state.relatedVideos.length > 0) {
        openVideo(state.relatedVideos[0]);
      }
    },
    onPreviousTrack: () => {
      const prev = state.historyStack.pop();
      if (prev) openVideo(prev);
    },
    onError: (msg) => showToast(msg),
    onNotice: (msg) => showToast(msg),
  });

  bindGlobalEvents();
  registerServiceWorker();

  try {
    state.user = await api.getMe();
  } catch (err) {
    console.warn('Auth status check failed');
  }

  renderAuthArea(state.user, async () => {
    try {
      await api.logout();
      state.user.authenticated = false;
      state.user.name = null;
      state.user.avatar = null;
      renderAuthArea(state.user, () => {});
      showToast('Signed out');
      loadHome();
    } catch (err) {
      showToast('Sign out failed');
    }
  });

  handleInitialLocation();
}

init();
