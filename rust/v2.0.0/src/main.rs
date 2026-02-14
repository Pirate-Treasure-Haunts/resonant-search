// src/main.rs
//
// Interactive CLI for the quantum-resonant local search engine.
//
// Usage:
//   cargo run --release [-- <directory>]
//
// If no directory is given on the command line, the user is prompted.
// After indexing, an interactive search loop runs until the user
// types "quit".

mod engine;
mod entropy;
mod error;
mod loader;
mod prime_hilbert;
mod quantum_types;
mod tokenizer;

use std::io::{self, Write};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use engine::{EngineConfig, ResonantEngine};

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .format_timestamp_secs()
        .init();

    if let Err(e) = run() {
        eprintln!("Fatal error: {e}");
        std::process::exit(1);
    }
}

fn run() -> error::Result<()> {
    println!("═══════════════════════════════════════════════════════");
    println!("  Quantum-Resonant Local Search Engine  v0.2.0");
    println!("═══════════════════════════════════════════════════════");

    // ── Configure scoring ─────────────────────────────────────────
    let mut config = EngineConfig::default();

    println!("\n┌─ Scoring Configuration ─────────────────────────────┐");

    config.use_quantum = ask_yes_no("  Enable quantum-inspired scoring?", true);
    config.use_persistence = ask_yes_no("  Enable persistence-theory scoring?", true);

    if config.use_persistence {
        if let Some(f) = ask_float("  Fragility α (0.01–1.0)", 0.2) {
            config.fragility = f.clamp(0.01, 1.0);
        }
        if let Some(w) = ask_float("  Entropy weight (0.01–1.0)", 0.1) {
            config.entropy_weight = w.clamp(0.01, 1.0);
        }
    }

    let use_resonant = ask_yes_no("  Use resonant segmentation? (else word-mode)", false);
    config.segment_mode = if use_resonant {
        "resonant".to_string()
    } else {
        "word".to_string()
    };

    println!("└─────────────────────────────────────────────────────┘");

    // ── Build engine ──────────────────────────────────────────────
    let mut engine = ResonantEngine::with_config(config);

    // ── Determine directory to index ──────────────────────────────
    let dir = directory_from_args_or_prompt()?;

    let max_docs = ask_usize("Max documents to index (0 = unlimited)", 50_000);

    println!("\nIndexing documents under: {}", dir.display());
    let count = if max_docs == 0 {
        engine.load_directory(&dir)?
    } else {
        engine.load_directory_with_limit(&dir, max_docs)?
    };
    println!("Indexed {count} documents.\n");

    if engine.is_empty() {
        println!("No documents found.  Check the path and try again.");
        return Ok(());
    }

    // ── Interactive search loop ───────────────────────────────────
    println!("Ready.  Enter a query, or type one of:");
    println!("  quit       — exit");
    println!("  export     — export index to CSV");
    println!("  stats      — show index statistics\n");

    // ── Graceful termination (Ctrl+C / console close) ───────────
    // Exit cleanly with code 0 so `cargo run` doesn't report it as an error.
    let stop = Arc::new(AtomicBool::new(false));
    {
        let stop = Arc::clone(&stop);
        // If handler setup fails (very rare), keep running without it.
        let _ = ctrlc::set_handler(move || {
            stop.store(true, Ordering::SeqCst);
        });
    }

    loop {
        if stop.load(Ordering::SeqCst) {
            println!("\nGoodbye.");
            break;
        }

        print!("search> ");
        io::stdout().flush()?;

        let mut input = String::new();
        let n = io::stdin().read_line(&mut input)?;
        if n == 0 {
            // stdin closed (e.g., console closed / piped input ended)
            println!("\nGoodbye.");
            break;
        }
        let query = input.trim();

        if query.is_empty() {
            continue;
        }

        match query.to_lowercase().as_str() {
            "quit" | "exit" | "q" => {
                println!("Goodbye.");
                break;
            }
            "export" => {
                let path = "data/index_export.csv";
                std::fs::create_dir_all("data").ok();
                match engine.export_csv(path) {
                    Ok(()) => println!("Exported to {path}"),
                    Err(e) => eprintln!("Export failed: {e}"),
                }
                continue;
            }
            "stats" => {
                print_stats(&engine);
                continue;
            }
            _ => {}
        }

        let results = engine.search(query, 10);
        engine.apply_quantum_jump(query, 0.2);

        if results.is_empty() {
            println!("  No matches.\n");
            continue;
        }

        let cfg = engine.config();

        println!();
        for (i, r) in results.iter().enumerate() {
            println!("  [{}] {}", i + 1, r.title);
            println!("      Path:       {}", r.path);
            println!("      Resonance:  {:.4}", r.resonance);
            println!("      Δ Entropy:  {:.4}", r.delta_entropy);
            println!("      Std Score:  {:.4}", r.score);

            if cfg.use_quantum {
                println!("      Quantum:    {:.4}", r.quantum_score);
            }
            if cfg.use_persistence {
                println!("      Persist:    {:.4}", r.persistence_score);
            }

            let combined = compute_combined(r, cfg);
            println!("      Combined:   {:.4}", combined);
            println!("      Preview:    {}", r.snippet);
            println!();
        }
    }

    Ok(())
}

// ── Helpers ───────────────────────────────────────────────────────

fn directory_from_args_or_prompt() -> error::Result<std::path::PathBuf> {
    // Check command-line args first.
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 {
        let p = std::path::PathBuf::from(&args[1]);
        if p.is_dir() {
            return Ok(p);
        }
        eprintln!("'{}' is not a directory.", args[1]);
    }

    // Prompt the user.
    print!("Enter directory to index: ");
    io::stdout().flush()?;
    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    let trimmed = input.trim();

    let p = std::path::PathBuf::from(if trimmed.is_empty() { "." } else { trimmed });
    if !p.is_dir() {
        return Err(error::ResonantError::Index(format!(
            "'{}' is not a directory",
            p.display()
        )));
    }
    Ok(p)
}

fn ask_yes_no(prompt: &str, default: bool) -> bool {
    let hint = if default { "[Y/n]" } else { "[y/N]" };
    print!("{prompt} {hint} ");
    io::stdout().flush().ok();
    let mut buf = String::new();
    io::stdin().read_line(&mut buf).ok();
    let ans = buf.trim().to_lowercase();
    if ans.is_empty() {
        return default;
    }
    ans.starts_with('y')
}

fn ask_float(prompt: &str, default: f64) -> Option<f64> {
    print!("{prompt} [default: {default}]: ");
    io::stdout().flush().ok();
    let mut buf = String::new();
    io::stdin().read_line(&mut buf).ok();
    let trimmed = buf.trim();
    if trimmed.is_empty() {
        Some(default)
    } else {
        trimmed.parse::<f64>().ok()
    }
}

fn ask_usize(prompt: &str, default: usize) -> usize {
    print!("{prompt} [default: {default}]: ");
    io::stdout().flush().ok();
    let mut buf = String::new();
    io::stdin().read_line(&mut buf).ok();
    let trimmed = buf.trim();
    if trimmed.is_empty() {
        default
    } else {
        trimmed.parse::<usize>().unwrap_or(default)
    }
}

fn compute_combined(r: &engine::SearchResult, cfg: &EngineConfig) -> f64 {
    match (cfg.use_quantum, cfg.use_persistence) {
        (true, true) => r.score * 0.50 + r.quantum_score * 0.25 + r.persistence_score * 0.25,
        (true, false) => r.score * 0.70 + r.quantum_score * 0.30,
        (false, true) => r.score * 0.70 + r.persistence_score * 0.30,
        (false, false) => r.score,
    }
}

fn print_stats(engine: &ResonantEngine) {
    let cfg = engine.config();
    println!("\n┌─ Index Statistics ─────────────────────────────────┐");
    println!("  Documents:    {}", engine.len());
    println!("  Quantum:      {}", if cfg.use_quantum { "on" } else { "off" });
    println!("  Persistence:  {}", if cfg.use_persistence { "on" } else { "off" });
    println!("  Fragility:    {:.3}", cfg.fragility);
    println!("  Entropy wt:   {:.3}", cfg.entropy_weight);
    println!("  Segmentation: {}", cfg.segment_mode);
    println!("└─────────────────────────────────────────────────────┘\n");
}
