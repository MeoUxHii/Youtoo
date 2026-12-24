function loadWatchedSet() {
  try {
    const raw = sessionStorage.getItem('youtoo_watched');
    if (raw) return new Set(JSON.parse(raw));
  } catch (err) {
    console.warn('Session storage unavailable');
  }
  return new Set();
}

export function markVideoWatched(id) {
  if (!id) return;
  state.watchedIds.add(id);
  try {
    const arr = Array.from(state.watchedIds).slice(-100);
    sessionStorage.setItem('youtoo_watched', JSON.stringify(arr));
  } catch (err) {
    console.warn('Unable to persist watched history');
  }
}

export const state = {
  user: {
    authenticated: false,
    oauth_configured: false,
    name: null,
    email: null,
    avatar: null,
  },
  route: 'home',
  previousFeedRoute: 'home',
  trendingCategory: '0',
  homeItems: [],
  homeNextToken: null,
  trendingItems: [],
  trendingNextToken: null,
  searchQuery: '',
  searchNextToken: null,
  searchItems: [],
  currentVideo: null,
  currentStream: null,
  relatedVideos: [],
  historyStack: [],
  watchedIds: loadWatchedSet(),
  audioOnly: false,
  autoAudioOnHide: false,
  isWatchOpen: false,
};
