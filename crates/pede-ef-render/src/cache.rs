use lru::LruCache;
use std::num::NonZeroUsize;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TileCacheKey {
    pub doc_revision: u64,
    pub page_index: usize,
    /// Quantized zoom in percent (e.g. 100 = 1.0x)
    pub zoom_pct: u32,
    /// Tile coordinates in pixels `[x, y, w, h]` (`None` for full-page frame)
    pub tile_rect: Option<[u32; 4]>,
}

#[derive(Debug, Clone)]
pub struct CachedFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub used_pdfium: bool,
}

impl CachedFrame {
    pub fn byte_len(&self) -> usize {
        self.rgba.len()
    }
}

/// Byte-budgeted LRU cache separating high-res viewport tiles (default 256 MB)
/// from low-res page thumbnails (default 64 MB) so 1,000+ page PDFs never OOM.
pub struct RenderCache {
    tiles: LruCache<TileCacheKey, CachedFrame>,
    tile_bytes: usize,
    tile_budget_bytes: usize,

    thumbs: LruCache<(u64, usize), CachedFrame>,
    thumb_bytes: usize,
    thumb_budget_bytes: usize,
}

impl RenderCache {
    pub fn new(tile_budget_mb: usize, thumb_budget_mb: usize) -> Self {
        Self {
            tiles: LruCache::new(NonZeroUsize::new(1024).unwrap()),
            tile_bytes: 0,
            tile_budget_bytes: tile_budget_mb.max(16) * 1024 * 1024,
            thumbs: LruCache::new(NonZeroUsize::new(2048).unwrap()),
            thumb_bytes: 0,
            thumb_budget_bytes: thumb_budget_mb.max(8) * 1024 * 1024,
        }
    }

    pub fn set_tile_budget_mb(&mut self, mb: usize) {
        self.tile_budget_bytes = mb.max(16) * 1024 * 1024;
        self.evict_tiles_to_budget();
    }

    pub fn get_tile(&mut self, key: &TileCacheKey) -> Option<&CachedFrame> {
        self.tiles.get(key)
    }

    pub fn insert_tile(&mut self, key: TileCacheKey, frame: CachedFrame) {
        let sz = frame.byte_len();
        if let Some(old) = self.tiles.put(key, frame) {
            self.tile_bytes = self.tile_bytes.saturating_sub(old.byte_len());
        }
        self.tile_bytes += sz;
        self.evict_tiles_to_budget();
    }

    pub fn get_thumb(&mut self, doc_revision: u64, page_index: usize) -> Option<&CachedFrame> {
        self.thumbs.get(&(doc_revision, page_index))
    }

    pub fn insert_thumb(&mut self, doc_revision: u64, page_index: usize, frame: CachedFrame) {
        let sz = frame.byte_len();
        if let Some(old) = self.thumbs.put((doc_revision, page_index), frame) {
            self.thumb_bytes = self.thumb_bytes.saturating_sub(old.byte_len());
        }
        self.thumb_bytes += sz;
        self.evict_thumbs_to_budget();
    }

    pub fn clear(&mut self) {
        self.tiles.clear();
        self.tile_bytes = 0;
        self.thumbs.clear();
        self.thumb_bytes = 0;
    }

    pub fn stats(&self) -> CacheStats {
        CacheStats {
            tile_entries: self.tiles.len(),
            tile_bytes: self.tile_bytes,
            tile_budget_bytes: self.tile_budget_bytes,
            thumb_entries: self.thumbs.len(),
            thumb_bytes: self.thumb_bytes,
            thumb_budget_bytes: self.thumb_budget_bytes,
        }
    }

    fn evict_tiles_to_budget(&mut self) {
        while self.tile_bytes > self.tile_budget_bytes {
            if let Some((_k, v)) = self.tiles.pop_lru() {
                self.tile_bytes = self.tile_bytes.saturating_sub(v.byte_len());
            } else {
                break;
            }
        }
    }

    fn evict_thumbs_to_budget(&mut self) {
        while self.thumb_bytes > self.thumb_budget_bytes {
            if let Some((_k, v)) = self.thumbs.pop_lru() {
                self.thumb_bytes = self.thumb_bytes.saturating_sub(v.byte_len());
            } else {
                break;
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CacheStats {
    pub tile_entries: usize,
    pub tile_bytes: usize,
    pub tile_budget_bytes: usize,
    pub thumb_entries: usize,
    pub thumb_bytes: usize,
    pub thumb_budget_bytes: usize,
}
