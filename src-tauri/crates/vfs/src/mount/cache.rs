use std::collections::HashMap;
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use archive::CpkArchive;

pub(crate) struct Cached {
    pub(crate) key: Key,
    pub(crate) archive: Arc<CpkArchive>,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Key {
    pub(crate) path: String,
    pub(crate) size: u64,
    pub(crate) mtime_ms: u64,
}

pub(crate) struct ByteCache {
    pub(crate) budget: usize,
    pub(crate) used: usize,
    order: Vec<String>,
    map: HashMap<String, Arc<Vec<u8>>>,
}

impl ByteCache {
    pub(crate) fn new(budget: usize) -> Self {
        Self {
            budget,
            used: 0,
            order: Vec::new(),
            map: HashMap::new(),
        }
    }

    pub(crate) fn get(&self, key: &str) -> Option<Arc<Vec<u8>>> {
        self.map.get(key).cloned()
    }

    pub(crate) fn put(&mut self, key: String, value: Arc<Vec<u8>>) {
        if value.len() > self.budget {
            return;
        }
        if self.map.contains_key(&key) {
            return;
        }
        while self.used + value.len() > self.budget {
            let Some(evicted) = self.order.first().cloned() else {
                break;
            };
            self.order.remove(0);
            if let Some(previous) = self.map.remove(&evicted) {
                self.used -= previous.len();
            }
        }
        self.used += value.len();
        self.order.push(key.clone());
        self.map.insert(key, value);
    }

    pub(crate) fn map_len(&self) -> usize {
        self.map.len()
    }

    pub(crate) fn clear(&mut self) {
        self.order.clear();
        self.map.clear();
        self.used = 0;
    }
}

pub(crate) fn mtime_ms(metadata: &std::fs::Metadata) -> u64 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) fn cpk_mtime_ms(cpk: &str) -> u64 {
    std::fs::metadata(cpk)
        .map(|metadata| mtime_ms(&metadata))
        .unwrap_or(0)
}

pub(crate) fn fnv1a64(text: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in text.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}
