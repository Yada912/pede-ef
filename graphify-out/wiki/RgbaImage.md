# RgbaImage

> 11 nodes

## Key Concepts

- **RgbaImage** (14 connections)
- **capture_current_live_frame()** (9 connections) — `crates/pede-ef-ui/src/panels/scanner.rs`
- **poll_camera_frames()** (9 connections) — `crates/pede-ef-ui/src/panels/scanner.rs`
- **downsample_luma_thumb()** (7 connections) — `crates/pede-ef-core/src/ops/scan.rs`
- **average_aligned_frames()** (5 connections) — `crates/pede-ef-core/src/ops/scan.rs`
- **Vec** (5 connections)
- **ProcessedScan** (4 connections) — `crates/pede-ef-core/src/ops/scan.rs`
- **estimate_luma_background()** (4 connections) — `crates/pede-ef-core/src/ops/scan.rs`
- **frame_sharpness_score()** (4 connections) — `crates/pede-ef-core/src/ops/scan.rs`
- **frame_motion_score()** (3 connections) — `crates/pede-ef-core/src/ops/scan.rs`
- **average_aligned_frames_reduces_noise()** (2 connections) — `crates/pede-ef-core/src/ops/scan.rs`

## Relationships

- [scan.rs](scan.rs.md) (15 shared connections)
- [scanner.rs](scanner.rs.md) (6 shared connections)
- [ScanQuad](ScanQuad.md) (5 shared connections)
- [ScanProcessOptions](ScanProcessOptions.md) (4 shared connections)
- [AppState](AppState.md) (2 shared connections)

## Source Files

- `crates/pede-ef-core/src/ops/scan.rs`
- `crates/pede-ef-ui/src/panels/scanner.rs`

## Audit Trail

- EXTRACTED: 40 (82%)
- INFERRED: 9 (18%)
- AMBIGUOUS: 0 (0%)

---

*Part of the graphify knowledge wiki. See [index](index.md) to navigate.*