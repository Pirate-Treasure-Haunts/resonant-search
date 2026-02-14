// src/tokenizer.rs
//
// Prime tokenizer with optional resonant (phase-based) segmentation.
//
// Two segmentation strategies are available:
//
//   1. **Word mode** (default) — splits on word boundaries via regex,
//      then assigns each unique word a distinct prime.
//
//   2. **Resonant mode** — ported from the Python `ResoTokenizer`.
//      Uses character n-gram hash embeddings to build a feature stream,
//      then cuts segments where the cosine similarity (the "phase")
//      drops significantly.  Each unique segment is assigned a prime.
//
// In both modes the output is a `Vec<u64>` of prime token ids suitable
// for Hilbert-space embedding via `prime_hilbert`.

use std::collections::HashMap;

use primal::Primes;
use regex::Regex;

// ── Configuration ─────────────────────────────────────────────────

/// Parameters for the resonant segmenter.
#[derive(Debug, Clone)]
pub struct ResonantConfig {
    /// Dimensionality of the character n-gram hash embedding.
    pub dim: usize,
    /// Character n-gram length.
    pub ngram: usize,
    /// Sliding window size in characters for feature accumulation.
    pub win_chars: usize,
    /// Minimum characters per segment.
    pub min_seg_chars: usize,
    /// Cosine-similarity drop threshold to trigger a cut.
    pub cos_drop: f64,
}

impl Default for ResonantConfig {
    fn default() -> Self {
        Self {
            dim: 256,
            ngram: 3,
            win_chars: 16,
            min_seg_chars: 2,
            cos_drop: 0.12,
        }
    }
}

/// Which segmentation strategy to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SegmentMode {
    /// Simple word-boundary tokenization.
    Word,
    /// Phase-based resonant segmentation.
    Resonant,
}

// ── PrimeTokenizer ────────────────────────────────────────────────

/// Maps text segments to unique prime numbers.
pub struct PrimeTokenizer {
    token_to_prime: HashMap<String, u64>,
    prime_to_token: HashMap<u64, String>,
    current_prime: u64,
    word_regex: Regex,
    prime_iter: Primes,
    mode: SegmentMode,
    resonant_cfg: ResonantConfig,
}

impl PrimeTokenizer {
    /// Create a new tokenizer using the given segmentation mode.
    pub fn new(mode: SegmentMode) -> Self {
        Self {
            token_to_prime: HashMap::new(),
            prime_to_token: HashMap::new(),
            current_prime: 2,
            word_regex: Regex::new(r"\b\w+\b").expect("word regex"),
            prime_iter: Primes::all(),
            mode,
            resonant_cfg: ResonantConfig::default(),
        }
    }

    /// Create a word-mode tokenizer (backwards-compatible default).
    pub fn word_mode() -> Self {
        Self::new(SegmentMode::Word)
    }

    /// Create a resonant-mode tokenizer with custom config.
    pub fn resonant_mode(cfg: ResonantConfig) -> Self {
        let mut tok = Self::new(SegmentMode::Resonant);
        tok.resonant_cfg = cfg;
        tok
    }

    /// Tokenize `text` into a stream of prime ids.
    pub fn tokenize(&mut self, text: &str) -> Vec<u64> {
        let lower = text.to_lowercase();
        let segments = match self.mode {
            SegmentMode::Word => self.segment_words(&lower),
            SegmentMode::Resonant => self.segment_resonant(&lower),
        };

        let mut primes = Vec::with_capacity(segments.len());
        for seg in segments {
            let prime = self.assign_prime(&seg);
            primes.push(prime);
        }
        primes
    }

    /// Return the existing primes unchanged (no vocabulary update).
    pub fn tokenize_without_update(&self, primes: &[u64]) -> Vec<u64> {
        primes.to_vec()
    }

    /// Look up the token string for a prime id.
    #[allow(dead_code)]
    pub fn get_token(&self, prime: u64) -> Option<&str> {
        self.prime_to_token.get(&prime).map(String::as_str)
    }

    /// Look up the prime id for a token string.
    #[allow(dead_code)]
    pub fn get_prime(&self, token: &str) -> Option<u64> {
        self.token_to_prime.get(token).copied()
    }

    /// Number of unique tokens seen so far.
    #[allow(dead_code)]
    pub fn vocab_size(&self) -> usize {
        self.token_to_prime.len()
    }

    // ── Internal: prime assignment ────────────────────────────────

    fn assign_prime(&mut self, token: &str) -> u64 {
        if let Some(&p) = self.token_to_prime.get(token) {
            return p;
        }
        let next = self
            .prime_iter
            .by_ref()
            .find(|&p| p as u64 > self.current_prime)
            .expect("primes are infinite") as u64;

        self.token_to_prime.insert(token.to_string(), next);
        self.prime_to_token.insert(next, token.to_string());
        self.current_prime = next;
        next
    }

    // ── Internal: word segmentation ───────────────────────────────

    fn segment_words(&self, text: &str) -> Vec<String> {
        self.word_regex
            .find_iter(text)
            .map(|m| m.as_str().to_string())
            .collect()
    }

    // ── Internal: resonant segmentation (ported from Python) ──────

    fn segment_resonant(&self, text: &str) -> Vec<String> {
        if text.is_empty() {
            return Vec::new();
        }

        let cfg = &self.resonant_cfg;
        let chars: Vec<char> = text.chars().collect();
        let n = chars.len();

        // Build per-character feature vectors using a sliding window.
        let features: Vec<Vec<f64>> = (0..n)
            .map(|i| {
                let start = i.saturating_sub(cfg.win_chars);
                let window: String = chars[start..=i].iter().collect();
                ngram_hash_vector(&window, cfg.ngram, cfg.dim)
            })
            .collect();

        // Greedy segmentation: cut where cosine similarity drops.
        let mut segments = Vec::new();
        let mut seg_start = 0;
        let init_idx = (cfg.win_chars - 1).min(n - 1);
        let mut anchor = features[init_idx].clone();

        for i in 1..n {
            let cos_now = cosine_sim(&anchor, &features[i]);

            // EMA anchor update (0.9 / 0.1 blend).
            for (a, &f) in anchor.iter_mut().zip(features[i].iter()) {
                *a = 0.9 * *a + 0.1 * f;
            }

            if i - seg_start >= cfg.min_seg_chars {
                let j = i.saturating_sub(3);
                let cos_prev = cosine_sim(&anchor, &features[j]);
                if cos_prev - cos_now >= cfg.cos_drop {
                    let seg: String = chars[seg_start..i].iter().collect();
                    if !seg.trim().is_empty() {
                        segments.push(seg);
                    }
                    seg_start = i;
                }
            }
        }

        // Tail segment.
        if seg_start < n {
            let seg: String = chars[seg_start..].iter().collect();
            if !seg.trim().is_empty() {
                segments.push(seg);
            }
        }

        // If resonant mode produced nothing useful, fall back to words.
        if segments.is_empty() {
            return self.segment_words(text);
        }

        segments
    }
}

// ── Standalone helpers (resonant feature extraction) ──────────────

/// 64-bit Murmur-inspired hash of a string.
fn hash64(s: &str) -> u64 {
    let bytes = s.as_bytes();
    let mut h: u64 = 0x9e37_79b1_85eb_ca87;
    for chunk in bytes.chunks(8) {
        let mut buf = [0u8; 8];
        buf[..chunk.len()].copy_from_slice(chunk);
        let v = u64::from_le_bytes(buf);
        h ^= v;
        h = fmix64(h);
    }
    h
}

fn fmix64(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    x ^= x >> 33;
    x
}

/// Build an L2-normalised character n-gram hash vector.
fn ngram_hash_vector(s: &str, ngram: usize, dim: usize) -> Vec<f64> {
    let mut v = vec![0.0f64; dim];
    let chars: Vec<char> = s.chars().collect();
    if chars.len() < ngram {
        return v;
    }
    for i in 0..=chars.len() - ngram {
        let gram: String = chars[i..i + ngram].iter().collect();
        let idx = (hash64(&gram) % dim as u64) as usize;
        v[idx] += 1.0;
    }
    let norm: f64 = v.iter().map(|x| x * x).sum::<f64>().sqrt();
    if norm > 0.0 {
        for x in &mut v {
            *x /= norm;
        }
    }
    v
}

/// Cosine similarity between two vectors.
fn cosine_sim(a: &[f64], b: &[f64]) -> f64 {
    let dot: f64 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    let na: f64 = a.iter().map(|x| x * x).sum::<f64>().sqrt();
    let nb: f64 = b.iter().map(|x| x * x).sum::<f64>().sqrt();
    if na == 0.0 || nb == 0.0 {
        return 1.0;
    }
    dot / (na * nb)
}

// ── Tests ─────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_tokenizer_basic() {
        let mut tok = PrimeTokenizer::word_mode();
        let tokens = tok.tokenize("hello world hello");
        assert_eq!(tokens.len(), 3);
        assert_eq!(tokens[0], tokens[2]); // same word → same prime
        assert_ne!(tokens[0], tokens[1]); // different words → different primes
    }

    #[test]
    fn resonant_tokenizer_produces_output() {
        let mut tok = PrimeTokenizer::new(SegmentMode::Resonant);
        let tokens = tok.tokenize("the quick brown fox jumps over the lazy dog");
        assert!(!tokens.is_empty());
    }

    #[test]
    fn vocab_grows() {
        let mut tok = PrimeTokenizer::word_mode();
        tok.tokenize("alpha beta gamma");
        assert_eq!(tok.vocab_size(), 3);
        tok.tokenize("delta");
        assert_eq!(tok.vocab_size(), 4);
    }

    #[test]
    fn hash64_deterministic() {
        assert_eq!(hash64("hello"), hash64("hello"));
        assert_ne!(hash64("hello"), hash64("world"));
    }
}
