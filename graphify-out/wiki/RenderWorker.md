# RenderWorker

> 23 nodes

## Key Concepts

- **RenderWorker** (15 connections) — `crates/pede-ef-render/src/worker.rs`
- **worker.rs** (13 connections) — `crates/pede-ef-render/src/worker.rs`
- **RenderJob** (6 connections) — `crates/pede-ef-render/src/worker.rs`
- **RenderOutput** (5 connections) — `crates/pede-ef-render/src/worker.rs`
- **.spawn()** (4 connections) — `crates/pede-ef-render/src/worker.rs`
- **Dual-Engine PDF Architecture (mmap2/lopdf + PDFium)** (4 connections) — `docs/ARCHITECTURE.md`
- **.poll_results()** (3 connections) — `crates/pede-ef-render/src/worker.rs`
- **Arc** (3 connections)
- **.submit()** (2 connections) — `crates/pede-ef-render/src/worker.rs`
- **HybridRenderer** (2 connections)
- **Vec** (2 connections)
- **VecDeque** (2 connections)
- **mpsc** (2 connections)
- **atomic** (2 connections)
- **RenderPriority** (1 connections) — `crates/pede-ef-render/src/worker.rs`
- **AtomicUsize** (1 connections)
- **Condvar** (1 connections)
- **.clear_pending_for_revision()** (1 connections) — `crates/pede-ef-render/src/worker.rs`
- **.has_pending()** (1 connections) — `crates/pede-ef-render/src/worker.rs`
- **Mutex** (1 connections)
- **Receiver** (1 connections)
- **Self** (1 connections)
- **thread** (1 connections)

## Relationships

- [RenderCache](RenderCache.md) (3 shared connections)
- [pede-ef-render/src/lib.rs](pede-ef-render-src-lib.rs.md) (2 shared connections)
- [CachedFrame](CachedFrame.md) (1 shared connections)
- [AppState](AppState.md) (1 shared connections)
- [CommandRegistry](CommandRegistry.md) (1 shared connections)
- [PdfDocumentHandle](PdfDocumentHandle.md) (1 shared connections)
- [engine_tests.rs](engine_tests.rs.md) (1 shared connections)
- [ThemeManager](ThemeManager.md) (1 shared connections)
- [webcam.rs](webcam.rs.md) (1 shared connections)

## Source Files

- `crates/pede-ef-render/src/worker.rs`
- `docs/ARCHITECTURE.md`

## Audit Trail

- EXTRACTED: 43 (100%)
- INFERRED: 0 (0%)
- AMBIGUOUS: 0 (0%)

---

*Part of the graphify knowledge wiki. See [index](index.md) to navigate.*