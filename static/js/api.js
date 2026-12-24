async function request(url, options = {}) {
  const res = await fetch(url, {
    credentials: 'same-origin',
    ...options,
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) {
    const err = new Error(data.error || `Request failed (${res.status})`);
    err.status = res.status;
    throw err;
  }
  return data;
}

export const api = {
  getMe: () => request('/api/me'),
  logout: () => request('/auth/logout', { method: 'POST' }),
  getHomeFeed: (pageToken = '') => {
    const qs = pageToken ? `?pageToken=${encodeURIComponent(pageToken)}` : '';
    return request(`/api/feed/home${qs}`);
  },
  getTrending: (category = '', pageToken = '') => {
    const params = new URLSearchParams();
    if (category) params.set('category', category);
    if (pageToken) params.set('pageToken', pageToken);
    const qs = params.toString();
    return request(`/api/feed/trending${qs ? `?${qs}` : ''}`);
  },
  getSubscriptions: () => request('/api/feed/subscriptions'),
  getLibrary: () => request('/api/library'),
  search: (query, pageToken = '') => {
    const params = new URLSearchParams({ q: query });
    if (pageToken) params.set('pageToken', pageToken);
    return request(`/api/search?${params.toString()}`);
  },
  suggest: (query) =>
    request(`/api/suggest?q=${encodeURIComponent(query)}`),
  getVideoDetail: (id, signal) =>
    request(`/api/video/${encodeURIComponent(id)}`, { signal }),
  getStream: (id, signal) =>
    request(`/api/stream/${encodeURIComponent(id)}`, { signal }),
  updateYtdlp: () => request('/api/admin/update-ytdlp', { method: 'POST' }),
};
