// src/entropy.rs
//
// Entropy calculations for the resonant search engine.
//
// Provides:
//   • Classical Shannon entropy
//   • Combinatorial (small-n) generalised entropy from the Mathphye
//     framework: S = ln(N! / (x!(N-x)!))  which converges to Shannon
//     for large N but remains accurate for tiny token sets.
//   • Persistence-theory helpers (reversibility, buffering, fragility).

use std::collections::HashMap;

use num_complex::Complex;

use crate::quantum_types::{
    VectorComplex,
    calculate_redundancy,
    calculate_symmetry,
    mutual_information,
};

// ── Shannon entropy ───────────────────────────────────────────────

/// Classical Shannon entropy  H = −Σ p_i log₂(p_i)
/// over a bag of prime tokens.
pub fn shannon_entropy(primes: &[u64]) -> f64 {
    if primes.is_empty() {
        return 0.0;
    }
    let mut counts: HashMap<u64, usize> = HashMap::new();
    for &p in primes {
        *counts.entry(p).or_insert(0) += 1;
    }
    let total = primes.len() as f64;
    counts
        .values()
        .map(|&c| {
            let p = c as f64 / total;
            -p * p.log2()
        })
        .sum()
}

// ── Combinatorial (small-n) entropy ───────────────────────────────

/// Generalised entropy using the log-binomial form:
///
///   S(N, x) = ln Γ(N+1) − ln Γ(x+1) − ln Γ(N−x+1)
///
/// where N is the total symbol count and x is the count of the most
/// frequent symbol.  This equals ln(C(N,x)) and is exact for *any* N,
/// unlike Shannon which is an asymptotic approximation valid only for
/// large N.
///
/// When used for scoring, higher values indicate higher multiplicity
/// (more microstates) and therefore more "typical" / higher-entropy
/// token distributions.
///
/// Reference: "The Shannon Entropy Generalization" — Mathphye (2025).
pub fn combinatorial_entropy(total_tokens: usize, most_frequent_count: usize) -> f64 {
    if total_tokens == 0 || most_frequent_count > total_tokens {
        return 0.0;
    }
    let n = total_tokens as f64;
    let x = most_frequent_count as f64;

    // ln C(N, x) = ln Γ(N+1) − ln Γ(x+1) − ln Γ(N-x+1)
    // We use Rust's `f64::ln_gamma` (stabilised in std since 1.71 behind
    // the `ln_gamma` method – but it's actually available via the lgamma
    // libc function).  For portability we use a manual Stirling approx
    // when values are large and direct computation when small.
    ln_binomial(n, x)
}

/// Compute the combinatorial entropy directly from a token stream.
///
/// Counts all symbols, identifies the most frequent, then evaluates
/// the log-binomial.
pub fn combinatorial_entropy_from_tokens(primes: &[u64]) -> f64 {
    if primes.is_empty() {
        return 0.0;
    }
    let mut counts: HashMap<u64, usize> = HashMap::new();
    for &p in primes {
        *counts.entry(p).or_insert(0) += 1;
    }
    let most_frequent = *counts.values().max().unwrap_or(&0);
    combinatorial_entropy(primes.len(), most_frequent)
}

/// Blended entropy that uses the combinatorial form for small token
/// sets (≤ 64 tokens) and Shannon for larger ones, with a smooth
/// cross-fade in between.
pub fn adaptive_entropy(primes: &[u64]) -> f64 {
    let n = primes.len();
    if n == 0 {
        return 0.0;
    }
    let shannon = shannon_entropy(primes);
    if n > 128 {
        return shannon;
    }
    let comb = combinatorial_entropy_from_tokens(primes);
    // Normalise the combinatorial value to a comparable scale.
    let comb_normalised = if n > 1 {
        comb / (n as f64).ln()
    } else {
        0.0
    };
    if n <= 64 {
        // Prefer combinatorial for tiny sets.
        comb_normalised
    } else {
        // Blend between 64 and 128.
        let t = (n as f64 - 64.0) / 64.0;
        (1.0 - t) * comb_normalised + t * shannon
    }
}

// ── Log-binomial helper ───────────────────────────────────────────

/// ln C(n, k) computed via the log-gamma function.
fn ln_binomial(n: f64, k: f64) -> f64 {
    ln_gamma(n + 1.0) - ln_gamma(k + 1.0) - ln_gamma(n - k + 1.0)
}

/// Lanczos approximation of ln Γ(x) for x > 0.
/// Accurate to ~15 significant digits.
fn ln_gamma(x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    // Lanczos coefficients (g = 7, n = 9).
    const COEFFS: [f64; 9] = [
        0.999_999_999_999_809_93,
        676.520_368_121_885_1,
        -1_259.139_216_722_403,
        771.323_428_777_653_13,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_571_6e-6,
        1.505_632_735_149_311_6e-7,
    ];
    const G: f64 = 7.0;

    if x < 0.5 {
        // Reflection formula.
        let pi = std::f64::consts::PI;
        return (pi / (pi * x).sin()).ln() - ln_gamma(1.0 - x);
    }

    let z = x - 1.0;
    let mut sum = COEFFS[0];
    for (i, &c) in COEFFS.iter().enumerate().skip(1) {
        sum += c / (z + i as f64);
    }
    let t = z + G + 0.5;
    0.5 * (2.0 * std::f64::consts::PI).ln() + (t.ln() * (z + 0.5)) - t + sum.ln()
}

// ── Non-Hermitian decay ───────────────────────────────────────────

/// Apply exponential decay to a complex state vector.
pub fn apply_non_hermitian_decay(
    state_vector: &VectorComplex,
    decay_rate: f64,
    delta_time: f64,
) -> VectorComplex {
    let factor = Complex::new((1.0 - decay_rate).powf(delta_time), 0.0);
    state_vector.iter().map(|c| c * factor).collect()
}

// ── Persistence-theory metrics ────────────────────────────────────

/// Reversibility η: average mutual information between the current
/// document vector and its historical snapshots.
pub fn calculate_reversibility(
    doc_vector: &[f64],
    historical_vectors: &[Vec<f64>],
) -> f64 {
    if historical_vectors.is_empty() {
        return 1.0;
    }
    historical_vectors
        .iter()
        .map(|past| mutual_information(doc_vector, past))
        .sum::<f64>()
        / historical_vectors.len() as f64
}

/// Entropy pressure Q: tendency toward disorder based on age and
/// update frequency.
pub fn entropy_pressure(doc_age: f64, update_frequency: f64, trend_decay: f64) -> f64 {
    update_frequency * trend_decay * doc_age.exp()
}

/// Buffering capacity T: resistance to collapse via redundancy and
/// symmetry.
pub fn buffering_capacity(doc_vector: &[f64]) -> f64 {
    let redundancy = calculate_redundancy(doc_vector);
    let symmetry = calculate_symmetry(doc_vector);
    redundancy + symmetry
}

/// Apply fragility to a resonance score given entropy pressure.
pub fn apply_fragility(resonance: f64, fragility: f64, pressure: f64) -> f64 {
    resonance * (-fragility * pressure).exp()
}

/// Persistence score  S(η) = exp[−α (1−η) (Q / T)]
pub fn persistence_score(
    reversibility: f64,
    pressure: f64,
    buffering: f64,
    fragility: f64,
) -> f64 {
    if buffering <= 0.0 {
        return 0.0;
    }
    ((-fragility) * (1.0 - reversibility) * (pressure / buffering)).exp()
}

/// Convenience wrapper: compute a full resonant persistence score.
pub fn resonant_persistence_score(
    doc_vector: &[f64],
    historical_vectors: &[Vec<f64>],
    doc_age: f64,
    update_freq: f64,
    trend_decay: f64,
    fragility: f64,
) -> f64 {
    let rev = calculate_reversibility(doc_vector, historical_vectors);
    let ep = entropy_pressure(doc_age, update_freq, trend_decay);
    let buf = buffering_capacity(doc_vector);
    persistence_score(rev, ep, buf, fragility)
}

// ── Tests ─────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shannon_uniform_distribution() {
        // 4 distinct primes each appearing once → log₂(4) = 2.0
        let tokens = vec![2, 3, 5, 7];
        let h = shannon_entropy(&tokens);
        assert!((h - 2.0).abs() < 1e-10);
    }

    #[test]
    fn shannon_single_symbol() {
        let tokens = vec![2, 2, 2, 2];
        let h = shannon_entropy(&tokens);
        assert!((h - 0.0).abs() < 1e-10);
    }

    #[test]
    fn combinatorial_small_n() {
        // C(4, 2) = 6 → ln(6) ≈ 1.7918
        let h = combinatorial_entropy(4, 2);
        assert!((h - 6.0_f64.ln()).abs() < 1e-6);
    }

    #[test]
    fn combinatorial_edge_cases() {
        assert_eq!(combinatorial_entropy(0, 0), 0.0);
        assert_eq!(combinatorial_entropy(5, 6), 0.0); // x > N
    }

    #[test]
    fn persistence_score_positive() {
        let s = persistence_score(0.8, 0.5, 1.0, 0.3);
        assert!(s > 0.0 && s <= 1.0);
    }

    #[test]
    fn adaptive_entropy_consistency() {
        // For very large token sets, adaptive should match Shannon.
        let tokens: Vec<u64> = (0..200).map(|i| (i % 50) + 2).collect();
        let a = adaptive_entropy(&tokens);
        let s = shannon_entropy(&tokens);
        assert!((a - s).abs() < 0.01);
    }
}
