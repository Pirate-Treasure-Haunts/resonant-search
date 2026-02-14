// src/error.rs
//
// Centralised error types for the resonant search engine.
// Uses `thiserror` for ergonomic, derive-based error definitions.

use thiserror::Error;

/// Top-level error type for the resonant search engine.
#[derive(Debug, Error)]
pub enum ResonantError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("serialisation error: {0}")]
    Serde(#[from] serde_json::Error),

    #[error("CSV error: {0}")]
    Csv(#[from] csv::Error),

    #[error("walk directory error: {0}")]
    WalkDir(#[from] walkdir::Error),

    #[error("index error: {0}")]
    Index(String),

    #[error("tokenizer error: {0}")]
    Tokenizer(String),
}

/// Convenience alias used throughout the crate.
pub type Result<T> = std::result::Result<T, ResonantError>;
