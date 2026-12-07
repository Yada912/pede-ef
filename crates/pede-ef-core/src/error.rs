use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("PDF error: {0}")]
    Pdf(#[from] lopdf::Error),

    #[error("Image error: {0}")]
    Image(#[from] image::ImageError),

    #[error("Page index {0} out of range (total pages: {1})")]
    PageOutOfRange(usize, usize),

    #[error("Object not found: {0}")]
    ObjectNotFound(String),

    #[error("Invalid PDF structure: {0}")]
    InvalidStructure(String),

    #[error("Operation error: {0}")]
    Operation(String),
}

pub type Result<T> = std::result::Result<T, CoreError>;
