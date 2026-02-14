// src/lib.rs
//
// Quantum-resonant local search engine.
//
// Modules are organised by concern:
//   error          — crate-wide error types
//   tokenizer      — prime tokenization with optional resonant segmentation
//   prime_hilbert   — Hilbert-space vector operations over prime bases
//   entropy        — Shannon, combinatorial, and adaptive entropy measures
//   quantum_types  — complex matrix/vector algebra for quantum scoring
//   loader         — local file-system document ingestion
//   engine         — the search engine itself

pub mod engine;
pub mod entropy;
pub mod error;
pub mod loader;
pub mod prime_hilbert;
pub mod quantum_types;
pub mod tokenizer;

// ── Convenience re-exports ────────────────────────────────────────

pub use engine::{EngineConfig, ResonantEngine, SearchResult};
pub use error::{ResonantError, Result};
pub use loader::LocalDocument;
pub use prime_hilbert::{BiorthogonalVector, PrimeVector};
pub use quantum_types::{MatrixComplex, VectorComplex};
