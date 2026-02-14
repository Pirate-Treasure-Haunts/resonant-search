// src/engine.rs
//
// The `ResonantEngine` owns the document index and performs search
// queries against it.  Scoring combines three optional subsystems:
//
//   1. Standard resonance (prime-vector dot product − entropy delta)
//   2. Quantum-inspired (complex resonance + biorthogonal matching)
//   3. Persistence theory (thermodynamic stability under entropy)
//
// This version is purely local — no web dependencies.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use log::info;
use serde::{Deserialize, Serialize};

use crate::entropy::{
    adaptive_entropy, buffering_capacity, calculate_reversibility, entropy_pressure,
    persistence_score as calc_persistence,
};
use crate::error::Result;
use crate::loader::LocalDocument;
use crate::prime_hilbert::{
    biorthogonal_score, build_biorthogonal_vector, build_vector, dot_product,
    resonance_complex, to_dense_vector, BiorthogonalVector, PrimeVector,
};
use crate::tokenizer::{PrimeTokenizer, SegmentMode};

// ── Constants ─────────────────────────────────────────────────────

/// Default dimension for dense vector conversion.
const DENSE_DIM: usize = 1024;

/// Maximum snippet length (characters).
const SNIPPET_LEN: usize = 200;

/// Maximum characters to tokenize per document.
/// The loader already rejects files over this size, but we keep the
/// guard here as defence in depth for direct `add_document` calls.
const MAX_TEXT_CHARS: usize = 100_000;

// ── Indexed document ──────────────────────────────────────────────

/// Internal representation of an indexed document.
struct IndexedDocument {
    title: String,
    text: String,
    vector: PrimeVector,
    biorthogonal: BiorthogonalVector,
    entropy: f64,
    path: PathBuf,
    timestamp: u64,
    // Persistence-theory state.
    reversibility: f64,
    buffering: f64,
    historical_vectors: Vec<Vec<f64>>,
}

impl IndexedDocument {
    /// Return a truncated snippet of the document text.
    fn snippet(&self, max_len: usize) -> String {
        let s: String = self.text.chars().take(max_len).collect();
        let trimmed = s.trim().replace('\n', " ");
        if self.text.len() > max_len {
            format!("{trimmed}…")
        } else {
            trimmed
        }
    }
}

// ── Search result ─────────────────────────────────────────────────

/// A single search result returned to the caller.
pub struct SearchResult {
    pub title: String,
    pub path: String,
    pub resonance: f64,
    pub delta_entropy: f64,
    pub score: f64,
    pub quantum_score: f64,
    pub persistence_score: f64,
    pub snippet: String,
}

// ── Engine configuration ──────────────────────────────────────────

/// Tunable parameters exposed to the user.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineConfig {
    pub entropy_weight: f64,
    pub fragility: f64,
    pub trend_decay: f64,
    pub use_quantum: bool,
    pub use_persistence: bool,
    /// Which tokenizer segmentation mode to use.
    pub segment_mode: String, // "word" or "resonant"
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            entropy_weight: 0.1,
            fragility: 0.2,
            trend_decay: 0.05,
            use_quantum: true,
            use_persistence: true,
            segment_mode: "word".to_string(),
        }
    }
}

// ── ResonantEngine ────────────────────────────────────────────────

/// Core search engine.
pub struct ResonantEngine {
    tokenizer: PrimeTokenizer,
    docs: Vec<IndexedDocument>,
    config: EngineConfig,
}

impl ResonantEngine {
    /// Create a new engine with default configuration.
    pub fn new() -> Self {
        Self::with_config(EngineConfig::default())
    }

    /// Create an engine with explicit configuration.
    pub fn with_config(config: EngineConfig) -> Self {
        let mode = if config.segment_mode == "resonant" {
            SegmentMode::Resonant
        } else {
            SegmentMode::Word
        };
        Self {
            tokenizer: PrimeTokenizer::new(mode),
            docs: Vec::new(),
            config,
        }
    }

    // ── Accessors ─────────────────────────────────────────────────

    /// Number of indexed documents.
    pub fn len(&self) -> usize {
        self.docs.len()
    }

    /// Whether the index is empty.
    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    /// Mutable reference to configuration.
    pub fn config_mut(&mut self) -> &mut EngineConfig {
        &mut self.config
    }

    /// Immutable reference to configuration.
    pub fn config(&self) -> &EngineConfig {
        &self.config
    }

    // ── Document ingestion ────────────────────────────────────────

    /// Index a single local document.
    pub fn add_document(&mut self, doc: LocalDocument) {
        // Truncate long documents to avoid regex tokenizer stalls.
        let text_to_tokenize = if doc.text.len() > MAX_TEXT_CHARS {
            // Find a char boundary at or before the limit.
            let mut end = MAX_TEXT_CHARS;
            while end > 0 && !doc.text.is_char_boundary(end) {
                end -= 1;
            }
            &doc.text[..end]
        } else {
            &doc.text
        };

        let tokens = self.tokenizer.tokenize(text_to_tokenize);
        if tokens.is_empty() {
            return;
        }

        let vector = build_vector(&tokens);
        let biorthogonal = build_biorthogonal_vector(&tokens);
        let entropy = adaptive_entropy(&tokens);
        let dense = to_dense_vector(&vector, DENSE_DIM);
        let buffering = buffering_capacity(&dense);

        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        self.docs.push(IndexedDocument {
            title: doc.title,
            text: doc.text,
            vector,
            biorthogonal,
            entropy,
            path: doc.path,
            timestamp,
            reversibility: 1.0,
            buffering,
            historical_vectors: vec![dense],
        });
    }

    /// Index a batch of local documents with progress reporting.
    pub fn add_documents(&mut self, docs: Vec<LocalDocument>) {
        let total = docs.len();
        let start = Instant::now();

        for (i, doc) in docs.into_iter().enumerate() {
            self.add_document(doc);

            // Progress every 50 docs or on the last one.
            let done = i + 1;
            if done % 50 == 0 || done == total {
                let elapsed = start.elapsed().as_secs_f64();
                let rate = done as f64 / elapsed.max(0.001);
                let remaining = if rate > 0.0 {
                    (total - done) as f64 / rate
                } else {
                    0.0
                };
                eprint!(
                    "\r  Indexing: {done}/{total}  ({rate:.0} docs/s, ~{remaining:.0}s remaining)   "
                );
            }
        }

        let elapsed = start.elapsed();
        // Clear progress line.
        eprint!("\r{}\r", " ".repeat(70));
        info!(
            "Indexed {total} documents in {:.1}s (total in engine: {})",
            elapsed.as_secs_f64(),
            self.docs.len()
        );
    }

    /// Load and index all supported files under a directory.
    pub fn load_directory(&mut self, root: &Path) -> Result<usize> {
        let docs = crate::loader::load_directory(root)?;
        let n = docs.len();
        self.add_documents(docs);
        Ok(n)
    }

    /// Load with an explicit document-count limit.
    pub fn load_directory_with_limit(&mut self, root: &Path, max_docs: usize) -> Result<usize> {
        let docs = crate::loader::load_directory_with_limit(root, max_docs)?;
        let n = docs.len();
        self.add_documents(docs);
        Ok(n)
    }

    // ── Search ────────────────────────────────────────────────────

    /// Search the index and return the top-k results.
    pub fn search(&mut self, query: &str, top_k: usize) -> Vec<SearchResult> {
        // Refresh document relationships before scoring.
        self.update_relationships();

        let query_tokens = self.tokenizer.tokenize(query);
        if query_tokens.is_empty() {
            return Vec::new();
        }

        let query_vec = build_vector(&query_tokens);
        let query_entropy = adaptive_entropy(&query_tokens);

        let now = Self::now_secs();
        let cfg = &self.config;

        let mut results: Vec<SearchResult> = self
            .docs
            .iter()
            .map(|doc| {
                // ── Standard resonance ────────────────────────────
                let resonance = dot_product(&query_vec, &doc.vector);
                let delta_entropy = (doc.entropy - query_entropy).abs();
                let standard = resonance - delta_entropy * cfg.entropy_weight;

                // ── Quantum score ─────────────────────────────────
                let quantum = if cfg.use_quantum {
                    let doc_age_days =
                        (now.saturating_sub(doc.timestamp)) as f64 / 86400.0;
                    let decay = 0.01 * doc_age_days.min(100.0);
                    let complex_res = resonance_complex(&query_vec, &doc.vector, decay);

                    let query_bio = build_biorthogonal_vector(
                        &self
                            .tokenizer
                            .tokenize_without_update(
                                &query_vec.keys().copied().collect::<Vec<_>>(),
                            ),
                    );
                    let bio = biorthogonal_score(&query_bio, &doc.biorthogonal);

                    complex_res.re * 0.6 + complex_res.im.abs() * 0.2 + bio * 0.2
                } else {
                    0.0
                };

                // ── Persistence score ─────────────────────────────
                let persist = if cfg.use_persistence {
                    let doc_age_days =
                        (now.saturating_sub(doc.timestamp)) as f64 / 86400.0;
                    let update_freq = 0.1;
                    let pressure =
                        entropy_pressure(doc_age_days, update_freq, cfg.trend_decay);
                    let raw = calc_persistence(
                        doc.reversibility,
                        pressure,
                        doc.buffering,
                        cfg.fragility,
                    );
                    let entropy_factor =
                        (-delta_entropy * cfg.entropy_weight).exp();
                    raw * entropy_factor
                } else {
                    0.0
                };

                SearchResult {
                    title: doc.title.clone(),
                    path: doc.path.to_string_lossy().into_owned(),
                    resonance,
                    delta_entropy,
                    score: standard,
                    quantum_score: quantum,
                    persistence_score: persist,
                    snippet: doc.snippet(SNIPPET_LEN),
                }
            })
            .collect();

        // Sort by combined score descending.
        let (use_q, use_p) = (cfg.use_quantum, cfg.use_persistence);
        results.sort_by(|a, b| {
            let ca = combined_score(a, use_q, use_p);
            let cb = combined_score(b, use_q, use_p);
            cb.partial_cmp(&ca).unwrap_or(std::cmp::Ordering::Equal)
        });

        results.truncate(top_k);
        results
    }

    /// Apply a "quantum jump" — feedback mechanism that updates
    /// document state based on query relevance.
    pub fn apply_quantum_jump(&mut self, query: &str, importance: f64) {
        let query_tokens = self.tokenizer.tokenize(query);
        if query_tokens.is_empty() {
            return;
        }
        let query_vec = build_vector(&query_tokens);
        let now = Self::now_secs();

        for doc in &mut self.docs {
            let resonance = dot_product(&query_vec, &doc.vector);
            if resonance <= 0.1 {
                continue;
            }

            // Record current state in history.
            let current = to_dense_vector(&doc.vector, DENSE_DIM);
            if doc.historical_vectors.len() < 5 {
                doc.historical_vectors.push(current);
            } else {
                doc.historical_vectors.remove(0);
                doc.historical_vectors.push(current);
            }

            // Boost reversibility.
            doc.reversibility =
                doc.reversibility * 0.9 + 0.1 * (resonance * importance);

            // Freshen timestamp (move halfway toward "now").
            if now.saturating_sub(doc.timestamp) > 86400 {
                doc.timestamp += (now.saturating_sub(doc.timestamp)) / 2;
            }
        }
    }

    // ── Persistence / checkpoint I/O ──────────────────────────────

    /// Save a simple checkpoint (metadata only — not full text).
    pub fn save_checkpoint(&self, path: &str) -> Result<()> {
        let mut file = fs::File::create(path)?;
        writeln!(file, "# Resonant Search Checkpoint")?;
        writeln!(file, "# Documents: {}", self.docs.len())?;
        writeln!(file, "# Timestamp: {}", Self::now_secs())?;

        for doc in &self.docs {
            writeln!(
                file,
                "{}\t{}\t{}\t{}\t{}",
                doc.path.to_string_lossy(),
                doc.title.replace('\t', " "),
                doc.entropy,
                doc.reversibility,
                doc.timestamp
            )?;
        }
        info!("Checkpoint saved to {path}");
        Ok(())
    }

    /// Export index metadata to CSV.
    pub fn export_csv(&self, path: &str) -> Result<()> {
        let mut wtr = csv::Writer::from_path(path)?;
        wtr.write_record(["path", "title", "entropy", "reversibility", "buffering"])?;
        for doc in &self.docs {
            wtr.write_record([
                &doc.path.to_string_lossy().into_owned(),
                &doc.title,
                &format!("{:.6}", doc.entropy),
                &format!("{:.6}", doc.reversibility),
                &format!("{:.6}", doc.buffering),
            ])?;
        }
        wtr.flush()?;
        info!("CSV exported to {path}");
        Ok(())
    }

    // ── Internal helpers ──────────────────────────────────────────

    /// Current UNIX timestamp.
    fn now_secs() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
    }

    /// Recompute inter-document reversibility.
    ///
    /// The naive approach is O(n²) which murders performance at scale.
    /// Instead we compare each document against a random sample of
    /// neighbours (capped at `MAX_REV_SAMPLE`).  This gives a good
    /// statistical estimate of reversibility without quadratic cost.
    fn update_relationships(&mut self) {
        const MAX_REV_SAMPLE: usize = 32;

        let n = self.docs.len();
        if n < 2 {
            return;
        }

        // Build dense vectors once.
        let all: Vec<Vec<f64>> = self
            .docs
            .iter()
            .map(|d| to_dense_vector(&d.vector, DENSE_DIM))
            .collect();

        // Deterministic "random" sample indices for each doc.
        // We use a simple hash-stride to avoid pulling in `rand`.
        for i in 0..n {
            let sample_count = MAX_REV_SAMPLE.min(n - 1);
            let stride = ((i.wrapping_mul(2654435761)) | 1) % n; // odd stride
            let mut samples: Vec<&Vec<f64>> = Vec::with_capacity(sample_count);
            let mut j = (i + stride) % n;
            while samples.len() < sample_count {
                if j != i {
                    samples.push(&all[j]);
                }
                j = (j + stride) % n;
                // Safety: stride is odd and n can be even, so we'll
                // eventually visit all indices — but we break at the cap.
                if j == (i + stride) % n {
                    break; // wrapped around
                }
            }

            if !samples.is_empty() {
                // calculate_reversibility expects &[Vec<f64>]; collect
                // references into owned vecs only for the sample.
                let sample_vecs: Vec<Vec<f64>> =
                    samples.iter().map(|v| (*v).clone()).collect();
                self.docs[i].reversibility =
                    calculate_reversibility(&all[i], &sample_vecs);

                if self.docs[i].historical_vectors.len() < 5 {
                    self.docs[i].historical_vectors.push(all[i].clone());
                }
            }
        }
    }
}

impl Default for ResonantEngine {
    fn default() -> Self {
        Self::new()
    }
}

// ── Scoring helper ────────────────────────────────────────────────

/// Compute the combined score for sorting.
fn combined_score(r: &SearchResult, use_quantum: bool, use_persistence: bool) -> f64 {
    match (use_quantum, use_persistence) {
        (true, true) => r.score * 0.50 + r.quantum_score * 0.25 + r.persistence_score * 0.25,
        (true, false) => r.score * 0.70 + r.quantum_score * 0.30,
        (false, true) => r.score * 0.70 + r.persistence_score * 0.30,
        (false, false) => r.score,
    }
}
