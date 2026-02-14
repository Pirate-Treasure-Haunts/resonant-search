// src/quantum_types.rs
//
// Quantum-inspired data types and linear algebra utilities.
// Provides complex matrix/vector operations used by the resonance
// and persistence scoring subsystems.

use nalgebra::DMatrix;
use num_complex::Complex;

// ── Type aliases ──────────────────────────────────────────────────

/// Complex-valued matrix (density matrices, Hamiltonians, etc.).
pub type MatrixComplex = DMatrix<Complex<f64>>;

/// Complex-valued vector (state vectors).
pub type VectorComplex = Vec<Complex<f64>>;

// ── Matrix utilities ──────────────────────────────────────────────

/// Trace of a square complex matrix.
pub fn trace(matrix: &MatrixComplex) -> Complex<f64> {
    let n = matrix.nrows().min(matrix.ncols());
    (0..n).map(|i| matrix[(i, i)]).sum()
}

/// Construct a density matrix ρ = |ψ⟩⟨ψ| from a state vector.
pub fn density_matrix(state: &VectorComplex) -> MatrixComplex {
    let n = state.len();
    let mut rho = MatrixComplex::zeros(n, n);
    for i in 0..n {
        for j in 0..n {
            rho[(i, j)] = state[i] * state[j].conj();
        }
    }
    rho
}

// ── Information-theoretic helpers ─────────────────────────────────

/// Mutual information between two probability distributions of equal length.
///
/// Assumes independence for the joint distribution (simplified model).
/// Returns 0.0 when the distributions differ in length.
pub fn mutual_information(p1: &[f64], p2: &[f64]) -> f64 {
    if p1.len() != p2.len() {
        return 0.0;
    }

    let mut entropy_p1 = 0.0_f64;
    let mut entropy_p2 = 0.0_f64;
    let mut joint_entropy = 0.0_f64;

    for (&a, &b) in p1.iter().zip(p2.iter()) {
        if a > 0.0 {
            entropy_p1 -= a * a.log2();
        }
        if b > 0.0 {
            entropy_p2 -= b * b.log2();
        }
        let joint = a * b;
        if joint > 0.0 {
            joint_entropy -= joint * joint.log2();
        }
    }

    entropy_p1 + entropy_p2 - joint_entropy
}

/// Redundancy: proportion of duplicate elements in the vector (0..1).
pub fn calculate_redundancy(vec: &[f64]) -> f64 {
    let n = vec.len();
    if n <= 1 {
        return 0.0;
    }
    let mut seen = std::collections::HashSet::new();
    for &v in vec {
        // Discretise to 6 decimal places for floating-point comparison.
        seen.insert(format!("{v:.6}"));
    }
    1.0 - (seen.len() as f64 / n as f64)
}

/// Symmetry: how close the vector is to being palindromic (0..1).
pub fn calculate_symmetry(vec: &[f64]) -> f64 {
    let n = vec.len();
    if n <= 1 {
        return 1.0;
    }
    let half = n / 2;
    let score: f64 = (0..half)
        .map(|i| {
            let a = vec[i];
            let b = vec[n - 1 - i];
            let max_val = a.abs().max(b.abs());
            if max_val > 0.0 {
                1.0 - (a - b).abs() / max_val
            } else {
                1.0
            }
        })
        .sum();
    score / half as f64
}

// ── Hamiltonian / dissipator construction ─────────────────────────

/// Build a simple Hamiltonian from energy levels with nearest-neighbour
/// coupling.
pub fn create_hamiltonian(energy_levels: &[f64], coupling: f64) -> MatrixComplex {
    let n = energy_levels.len();
    let mut h = MatrixComplex::zeros(n, n);
    for (i, &e) in energy_levels.iter().enumerate() {
        h[(i, i)] = Complex::new(e, 0.0);
    }
    for i in 0..n.saturating_sub(1) {
        h[(i, i + 1)] = Complex::new(coupling, 0.0);
        h[(i + 1, i)] = Complex::new(coupling, 0.0);
    }
    h
}

/// Simple decay (Lindblad jump) operator targeting a specific state.
pub fn create_dissipator(size: usize, target: usize, rate: f64) -> MatrixComplex {
    let mut l = MatrixComplex::zeros(size, size);
    if target < size {
        l[(0, target)] = Complex::new(rate.sqrt(), 0.0);
    }
    l
}

// ── Lindblad master-equation evolution ────────────────────────────

/// One Euler step of the Lindblad master equation:
///
///   dρ/dt = -i[H, ρ] + Σ_k (L_k ρ L_k† − ½{L_k†L_k, ρ})
///
/// Returns the updated density matrix.
pub fn lindblad_evolution(
    state: &MatrixComplex,
    hamiltonian: &MatrixComplex,
    dissipators: &[MatrixComplex],
    dt: f64,
) -> MatrixComplex {
    let minus_i = Complex::new(0.0, -1.0);
    let half = Complex::new(0.5, 0.0);
    let dt_c = Complex::new(dt, 0.0);

    // Coherent (unitary) part: -i [H, ρ]
    let commutator = hamiltonian * state - state * hamiltonian.adjoint();
    let unitary_part = commutator.map(|c| minus_i * c);

    // Dissipative part
    let mut dissipative = MatrixComplex::zeros(state.nrows(), state.ncols());
    for l in dissipators {
        let l_adj = l.adjoint();
        let l_adj_l = &l_adj * l;
        let term1 = l * state * &l_adj;
        let anti = &l_adj_l * state + state * &l_adj_l;
        let anti_half = anti.map(|c| half * c);
        dissipative += term1 - anti_half;
    }

    let deriv = (&unitary_part + &dissipative).map(|c| dt_c * c);
    state + deriv
}
