use crate::cache::{CachedFrame, TileCacheKey};
use crate::HybridRenderer;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Debug, Clone)]
pub enum RenderPriority {
    ViewportTile = 0,
    Thumbnail = 1,
}

#[derive(Debug, Clone)]
pub struct RenderJob {
    pub key: TileCacheKey,
    pub is_thumbnail: bool,
    pub pdf_bytes: Arc<Vec<u8>>,
    pub zoom: f32,
}

#[derive(Debug, Clone)]
pub struct RenderOutput {
    pub key: TileCacheKey,
    pub is_thumbnail: bool,
    pub frame: CachedFrame,
}

/// Prioritized background rendering worker so scrolling/zooming 1,000+ page PDFs never freezes the UI thread.
pub struct RenderWorker {
    queue: Arc<(Mutex<VecDeque<RenderJob>>, std::sync::Condvar)>,
    rx: Receiver<RenderOutput>,
    pending_count: Arc<AtomicUsize>,
}

impl RenderWorker {
    pub fn spawn(renderer: Arc<HybridRenderer>) -> Self {
        let queue = Arc::new((Mutex::new(VecDeque::<RenderJob>::new()), std::sync::Condvar::new()));
        let queue_bg = Arc::clone(&queue);
        let pending_count = Arc::new(AtomicUsize::new(0));
        let pending_bg = Arc::clone(&pending_count);
        let (tx, rx): (Sender<RenderOutput>, Receiver<RenderOutput>) = mpsc::channel();

        thread::Builder::new()
            .name("pede-ef-render-worker".into())
            .spawn(move || {
                loop {
                    let job = {
                        let (lock, cvar) = &*queue_bg;
                        let mut guard = lock.lock().unwrap();
                        while guard.is_empty() {
                            guard = cvar.wait(guard).unwrap();
                        }
                        guard.pop_front()
                    };

                    let Some(job) = job else { continue };
                    let frame = if job.is_thumbnail {
                        renderer.render_thumbnail_bytes(&job.pdf_bytes, job.key.page_index, 140)
                    } else if let Some(rect) = job.key.tile_rect {
                        renderer.render_tile_bytes(&job.pdf_bytes, job.key.page_index, job.zoom, rect)
                    } else {
                        renderer.render_page_bytes(&job.pdf_bytes, job.key.page_index, job.zoom)
                    };

                    pending_bg.fetch_sub(1, Ordering::Relaxed);

                    if let Ok(frame) = frame {
                        let _ = tx.send(RenderOutput {
                            key: job.key,
                            is_thumbnail: job.is_thumbnail,
                            frame,
                        });
                    }
                }
            })
            .expect("spawn render worker thread");

        Self {
            queue,
            rx,
            pending_count,
        }
    }

    pub fn has_pending(&self) -> bool {
        self.pending_count.load(Ordering::Relaxed) > 0
    }

    pub fn submit(&self, job: RenderJob) {
        let (lock, cvar) = &*self.queue;
        let mut guard = lock.lock().unwrap();
        if guard
            .iter()
            .any(|existing| existing.key == job.key && existing.is_thumbnail == job.is_thumbnail)
        {
            return;
        }
        if job.is_thumbnail {
            let thumb_queued = guard.iter().filter(|j| j.is_thumbnail).count();
            if thumb_queued >= 12 {
                if let Some(pos) = guard.iter().position(|j| j.is_thumbnail) {
                    guard.remove(pos);
                    self.pending_count.fetch_sub(1, Ordering::Relaxed);
                }
            }
            guard.push_back(job);
            self.pending_count.fetch_add(1, Ordering::Relaxed);
        } else {
            // Supersede any stale pending full-page render for the same page so rapid zoom/edits stay snappy
            let before = guard.len();
            guard.retain(|j| {
                j.is_thumbnail
                    || j.key.page_index != job.key.page_index
                    || j.key.tile_rect.is_some()
            });
            let removed = before.saturating_sub(guard.len());
            if removed > 0 {
                self.pending_count.fetch_sub(removed, Ordering::Relaxed);
            }
            guard.push_front(job);
            self.pending_count.fetch_add(1, Ordering::Relaxed);
        }
        cvar.notify_one();
    }

    pub fn clear_pending_for_revision(&self, keep_revision: u64) {
        let (lock, _) = &*self.queue;
        let mut guard = lock.lock().unwrap();
        let before = guard.len();
        guard.retain(|j| j.key.doc_revision == keep_revision);
        let removed = before.saturating_sub(guard.len());
        if removed > 0 {
            self.pending_count.fetch_sub(removed, Ordering::Relaxed);
        }
    }

    pub fn poll_results(&self) -> Vec<RenderOutput> {
        let mut out = Vec::new();
        while let Ok(item) = self.rx.try_recv() {
            out.push(item);
        }
        out
    }
}
