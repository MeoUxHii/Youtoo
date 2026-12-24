use std::collections::HashMap;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

struct CacheEntry<T> {
    value: T,
    expires_at: Instant,
}

pub struct TtlCache<T> {
    store: RwLock<HashMap<String, CacheEntry<T>>>,
    default_ttl: Duration,
}

impl<T: Clone> TtlCache<T> {
    pub fn new(default_ttl: Duration) -> Self {
        Self {
            store: RwLock::new(HashMap::new()),
            default_ttl,
        }
    }

    pub async fn get(&self, key: &str) -> Option<T> {
        let now = Instant::now();
        {
            let map = self.store.read().await;
            if let Some(entry) = map.get(key) {
                if entry.expires_at > now {
                    return Some(entry.value.clone());
                }
            } else {
                return None;
            }
        }
        let mut map = self.store.write().await;
        if let Some(entry) = map.get(key) {
            if entry.expires_at <= now {
                map.remove(key);
            }
        }
        None
    }

    pub async fn insert(&self, key: String, value: T) {
        self.insert_with_ttl(key, value, self.default_ttl).await;
    }

    pub async fn insert_with_ttl(&self, key: String, value: T, ttl: Duration) {
        let mut map = self.store.write().await;
        if map.len() > 500 {
            let now = Instant::now();
            map.retain(|_, v| v.expires_at > now);
        }
        map.insert(
            key,
            CacheEntry {
                value,
                expires_at: Instant::now() + ttl,
            },
        );
    }

    pub async fn remove(&self, key: &str) {
        let mut map = self.store.write().await;
        map.remove(key);
    }
}
