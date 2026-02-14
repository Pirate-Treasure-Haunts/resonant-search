// src/prime_hilbert.rs
//
// Prime-number Hilbert space: sparse vector representations where
// basis dimensions are indexed by primes.  Supports standard,
// biorthogonal, and complex-valued vector operations.

use std::collections::{HashMap, HashSet};

use num_complex::Complex;

use crate::quantum_types::VectorComplex;

// ── Type aliases ──────────────────────────────────────────────────

/// Sparse vector keyed by prime → normalised frequency.
pub type PrimeVector = HashMap<u64, f64>;

// ── Biorthogonal representation ───────────────────────────────────

/// Left / right eigenvector pair for non-Hermitian scoring.
pub struct BiorthogonalVector {
    pub left: PrimeVector,
    pub right: PrimeVector,
}

// ── Vector construction ───────────────────────────────────────────

/// Build an L2-normalised frequency vector from a prime token stream.
pub fn build_vector(primes: &[u64]) -> PrimeVector {
    if primes.is_empty() {
        return PrimeVector::new();
    }
    let mut counts: HashMap<u64, usize> = HashMap::new();
    for &p in primes {
        *counts.entry(p).or_insert(0) += 1;
    }
    let norm = (counts.values().map(|&c| (c * c) as f64).sum::<f64>()).sqrt();
    if norm == 0.0 {
        return PrimeVector::new();
    }
    counts
        .into_iter()
        .map(|(p, c)| (p, c as f64 / norm))
        .collect()
}

/// Convert a sparse `PrimeVector` into a dense `Vec<f64>` of given
/// dimension.  Primes exceeding the dimension are silently dropped.
pub fn to_dense_vector(vector: &PrimeVector, dimension: usize) -> Vec<f64> {
    let mut dense = vec![0.0; dimension];
    for (&prime, &value) in vector {
        if (prime as usize) < dimension {
            dense[prime as usize] = value;
        }
    }
    dense
}

/// Build a complex-valued vector with per-token phase information.
pub fn build_complex_vector(primes: &[u64], phases: &[f64]) -> VectorComplex {
    if primes.is_empty() {
        return Vec::new();
    }
    let mut counts: HashMap<u64, usize> = HashMap::new();
    for &p in primes {
        *counts.entry(p).or_insert(0) += 1;
    }
    let norm = (counts.values().map(|&c| (c * c) as f64).sum::<f64>()).sqrt();
    if norm == 0.0 {
        return Vec::new();
    }
    primes
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            let magnitude = *counts.get(&p).unwrap_or(&0) as f64 / norm;
            let phase = phases.get(i).copied().unwrap_or(0.0);
            Complex::from_polar(magnitude, phase)
        })
        .collect()
}

/// Build a biorthogonal (left + right) vector pair from prime tokens.
///
/// The left vector is the standard normalised frequency vector.
/// The right vector introduces a slight asymmetry keyed on parity,
/// modelling non-Hermitian query/document relationships.
pub fn build_biorthogonal_vector(primes: &[u64]) -> BiorthogonalVector {
    let left = build_vector(primes);

    let mut right: PrimeVector = left
        .iter()
        .map(|(&p, &v)| (p, v * (1.0 + 0.1 * (p % 2) as f64)))
        .collect();

    // Re-normalise the right vector.
    let norm = (right.values().map(|&v| v * v).sum::<f64>()).sqrt();
    if norm > 0.0 {
        for v in right.values_mut() {
            *v /= norm;
        }
    }

    BiorthogonalVector { left, right }
}

// ── Similarity / scoring ──────────────────────────────────────────

/// Sparse dot product over the union of keys from two `PrimeVector`s.
pub fn dot_product(a: &PrimeVector, b: &PrimeVector) -> f64 {
    let keys_a: HashSet<&u64> = a.keys().collect();
    let keys_b: HashSet<&u64> = b.keys().collect();
    keys_a
        .union(&keys_b)
        .map(|&&k| a.get(&k).unwrap_or(&0.0) * b.get(&k).unwrap_or(&0.0))
        .sum()
}

/// Biorthogonal score:  ⟨q_L | d_R⟩ + ⟨q_R | d_L⟩
pub fn biorthogonal_score(query: &BiorthogonalVector, doc: &BiorthogonalVector) -> f64 {
    dot_product(&query.left, &doc.right) + dot_product(&query.right, &doc.left)
}

/// Complex-valued resonance with a decay (imaginary) component.
pub fn resonance_complex(
    a: &PrimeVector,
    b: &PrimeVector,
    decay_factor: f64,
) -> Complex<f64> {
    Complex::new(dot_product(a, b), decay_factor)
}

// ── Tests ─────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_vector_normalised() {
        let tokens = vec![2, 3, 2, 5];
        let v = build_vector(&tokens);
        let norm_sq: f64 = v.values().map(|x| x * x).sum();
        assert!((norm_sq - 1.0).abs() < 1e-10);
    }

    #[test]
    fn dot_product_self() {
        let tokens = vec![2, 3, 5, 7];
        let v = build_vector(&tokens);
        let d = dot_product(&v, &v);
        assert!((d - 1.0).abs() < 1e-10);
    }

    #[test]
    fn dot_product_orthogonal() {
        let mut a = PrimeVector::new();
        a.insert(2, 1.0);
        let mut b = PrimeVector::new();
        b.insert(3, 1.0);
        assert_eq!(dot_product(&a, &b), 0.0);
    }

    #[test]
    fn biorthogonal_symmetry() {
        let tokens = vec![2, 3, 5, 7, 11];
        let bio = build_biorthogonal_vector(&tokens);
        // Left and right should differ slightly.
        assert_ne!(bio.left.get(&2), bio.right.get(&2));
    }
}
