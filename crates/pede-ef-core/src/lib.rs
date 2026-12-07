pub mod error;
pub mod mmap_doc;
pub mod ops;
pub mod project;
pub mod undo;

pub use error::{CoreError, Result};
pub use mmap_doc::{DocumentSummary, PageSummary, PdfDocumentHandle, XrefKind};
pub use project::{atomic_write, ProjectManifest, ProjectOpRecord, SafeProject};
pub use undo::{EditHistory, HistoryEntry};
