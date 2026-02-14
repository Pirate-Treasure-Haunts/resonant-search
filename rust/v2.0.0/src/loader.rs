// src/loader.rs
//
// Local document loader.  Replaces the async web crawler with
// synchronous recursive file-system traversal.
//
// Supported formats:
//   .txt   — plain text
//   .md    — markdown (indexed as raw text)
//   .html  — extracts visible text, strips tags
//   .pdf   — extracts text via pdf-extract
//   .docx  — extracts text from OOXML (zip + xml)
//   .rs    — Rust source (indexed with comments and identifiers)
//   .py    — Python source
//   .toml  — TOML config
//   .json  — JSON data
//   .csv   — CSV data

use std::fs;
use std::path::{Path, PathBuf};
use std::panic::{catch_unwind, AssertUnwindSafe};

use log::{info, warn};
use walkdir::WalkDir;

use crate::error::{ResonantError, Result};

/// A document loaded from the local file system.
#[derive(Debug, Clone)]
pub struct LocalDocument {
    /// File path (relative or absolute).
    pub path: PathBuf,
    /// Display title (derived from file name).
    pub title: String,
    /// Extracted text content.
    pub text: String,
}

/// Recognised file extensions.
///
/// Focused on documents and human-readable content.  Source code that's
/// mostly syntax rather than prose is excluded (c, cpp, hpp, rs, ts, sh,
/// toml, yaml, yml).  Python kept for docstrings, JS kept for comments
/// in hand-written files (minified bundles filtered by size cap).
const SUPPORTED_EXTENSIONS: &[&str] = &[
    "txt", "md", "html", "htm",
    "py", "js",
    "json", "csv",
    "pdf", "docx",
];

/// Maximum file size on disk for most text-like formats (2 MiB).
/// Larger files are often binaries, minified bundles, or generated data.
const MAX_FILE_SIZE_DEFAULT: u64 = 2 * 1024 * 1024;

/// File-size caps by type.
///
/// PDFs/DOCX can be legitimately larger while still containing useful
/// human-readable text.  Keep a tighter cap for code/data-ish formats.
const MAX_FILE_SIZE_PDF: u64 = 25 * 1024 * 1024; // 25 MiB
const MAX_FILE_SIZE_DOCX: u64 = 15 * 1024 * 1024; // 15 MiB
const MAX_FILE_SIZE_HTML: u64 = 5 * 1024 * 1024; // 5 MiB

/// Maximum extracted text length to accept (100 k chars).
/// Files whose extracted text exceeds this are skipped entirely so
/// they don't waste a slot in the user's document limit.
const MAX_TEXT_CHARS: usize = 100_000;

/// Default maximum number of documents to index per directory.
/// Set to 0 for unlimited.
const DEFAULT_MAX_DOCS: usize = 50_000;

/// Load all supported files under `root`, recursively.
///
/// Returns a `Vec<LocalDocument>` of successfully read files.
/// Errors on individual files are logged and skipped.
/// Stops after `max_docs` documents (pass `0` for unlimited).
pub fn load_directory(root: &Path) -> Result<Vec<LocalDocument>> {
    load_directory_with_limit(root, DEFAULT_MAX_DOCS)
}

/// Load with an explicit document limit.
pub fn load_directory_with_limit(root: &Path, max_docs: usize) -> Result<Vec<LocalDocument>> {
    if !root.is_dir() {
        return Err(ResonantError::Index(format!(
            "'{}' is not a directory",
            root.display()
        )));
    }

    let limit = if max_docs == 0 { usize::MAX } else { max_docs };

    let mut docs = Vec::new();
    let mut scanned: usize = 0;
    let mut skipped: usize = 0;
    let mut errors: usize = 0;

    for entry in WalkDir::new(root)
        .follow_links(true)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }

        // Skip hidden files and common non-content directories.
        if is_hidden_or_ignored(path) {
            continue;
        }

        // Check extension.
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();

        if !SUPPORTED_EXTENSIONS.contains(&ext.as_str()) {
            continue;
        }

        scanned += 1;

        // Stop if we've hit the document limit.
        if docs.len() >= limit {
            info!("Reached document limit ({limit}), stopping scan.");
            break;
        }

        // Print progress every 100 files so the user knows we're alive.
        if scanned % 100 == 0 {
            eprint!("\r  Scanned {scanned} files, indexed {} so far...", docs.len());
        }

        // Skip huge files (with per-type caps).
        if let Ok(meta) = fs::metadata(path) {
            let max_size = max_allowed_file_size(&ext);
            if meta.len() > max_size {
                warn!("Skipping large file: {}", path.display());
                skipped += 1;
                continue;
            }
        }

        // Some third-party parsers (notably PDF font/encoding handling) can
        // panic on malformed inputs.  Don't crash the entire indexing run.
        let loaded = catch_unwind(AssertUnwindSafe(|| load_single_file(path)));

        match loaded {
            Ok(Ok(doc)) => {
                let text_len = doc.text.trim().len();
                if text_len == 0 {
                    skipped += 1;
                } else if text_len > MAX_TEXT_CHARS {
                    log::debug!(
                        "Skipping oversized text ({} chars): {}",
                        text_len,
                        path.display()
                    );
                    skipped += 1;
                } else {
                    docs.push(doc);
                }
            }
            Ok(Err(e)) => {
                warn!("Failed to load {}: {}", path.display(), e);
                errors += 1;
            }
            Err(_) => {
                warn!("Extractor panicked; skipping file: {}", path.display());
                errors += 1;
            }
        }
    }

    // Clear the progress line and print final summary.
    if scanned >= 100 {
        eprint!("\r{}\r", " ".repeat(60));
    }
    info!(
        "Loaded {} documents from {} (scanned: {}, skipped: {}, errors: {})",
        docs.len(),
        root.display(),
        scanned,
        skipped,
        errors
    );
    Ok(docs)
}

/// Load a single file and extract its text content.
pub fn load_single_file(path: &Path) -> Result<LocalDocument> {
    let title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("untitled")
        .to_string();

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    let text = match ext.as_str() {
        "pdf" => extract_pdf_text(path)?,
        "docx" => extract_docx_text(path)?,
        "html" | "htm" => {
            let raw = read_to_string_lossy(path)?;
            strip_html_tags(&raw)
        }
        _ => read_to_string_lossy(path)?,
    };

    Ok(LocalDocument {
        path: path.to_path_buf(),
        title,
        text,
    })
}

/// Read a file to `String`, replacing any invalid UTF-8 sequences with
/// the Unicode replacement character instead of failing.  This handles
/// Windows-1252, Latin-1 and other legacy-encoded source files that
/// are otherwise valid text.
fn read_to_string_lossy(path: &Path) -> Result<String> {
    let bytes = fs::read(path)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

// ── PDF extraction ────────────────────────────────────────────────

/// Extract text from a PDF file using `pdf-extract`.
fn extract_pdf_text(path: &Path) -> Result<String> {
    let bytes = fs::read(path)?;
    // `pdf-extract` can panic on certain malformed/edge-case PDFs
    // (often font encoding parsing). Treat those as a soft failure.
    let extracted = catch_unwind(AssertUnwindSafe(|| pdf_extract::extract_text_from_mem(&bytes)));
    match extracted {
        Ok(Ok(text)) => Ok(collapse_whitespace(&text)),
        Ok(Err(e)) => {
            warn!("PDF extraction failed for {}: {}", path.display(), e);
            Ok(String::new())
        }
        Err(_) => {
            warn!("PDF extraction panicked for {}, skipping.", path.display());
            Ok(String::new())
        }
    }
}

fn max_allowed_file_size(ext: &str) -> u64 {
    match ext {
        "pdf" => MAX_FILE_SIZE_PDF,
        "docx" => MAX_FILE_SIZE_DOCX,
        "html" | "htm" => MAX_FILE_SIZE_HTML,
        _ => MAX_FILE_SIZE_DEFAULT,
    }
}

// ── DOCX extraction ──────────────────────────────────────────────

/// Extract text from a `.docx` file.
///
/// A `.docx` is a ZIP archive containing XML.  The main body lives in
/// `word/document.xml`.  We also scan headers, footers, and footnotes
/// for completeness.
fn extract_docx_text(path: &Path) -> Result<String> {
    let file = fs::File::open(path)?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| {
        ResonantError::Index(format!("Failed to open docx as zip: {e}"))
    })?;

    let mut full_text = String::new();

    // The parts that contain readable content.
    let content_parts = [
        "word/document.xml",
        "word/header1.xml",
        "word/header2.xml",
        "word/header3.xml",
        "word/footer1.xml",
        "word/footer2.xml",
        "word/footer3.xml",
        "word/footnotes.xml",
        "word/endnotes.xml",
    ];

    for part_name in content_parts {
        if let Ok(mut entry) = archive.by_name(part_name) {
            let mut buf = Vec::new();
            if std::io::Read::read_to_end(&mut entry, &mut buf).is_ok() {
                let xml = String::from_utf8_lossy(&buf);
                let text = extract_text_from_docx_xml(&xml);
                if !text.is_empty() {
                    if !full_text.is_empty() {
                        full_text.push('\n');
                    }
                    full_text.push_str(&text);
                }
            }
        }
    }

    Ok(full_text)
}

/// Pull visible text out of OOXML (docx) content.
///
/// In the OOXML schema, text runs live inside `<w:t>` elements and
/// paragraph breaks are `<w:p>`.  We do a simple state-machine parse
/// rather than pulling in a full XML crate.
fn extract_text_from_docx_xml(xml: &str) -> String {
    let mut result = String::new();
    let mut in_t_tag = false;
    let mut chars = xml.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '<' {
            // Collect the tag name.
            let mut tag = String::new();
            for tc in chars.by_ref() {
                if tc == '>' {
                    break;
                }
                tag.push(tc);
            }

            let tag_lower = tag.to_lowercase();

            if tag_lower.starts_with("w:t") && !tag_lower.starts_with("w:tab") {
                // Opening <w:t> or <w:t xml:space="preserve">
                if !tag_lower.contains('/') {
                    in_t_tag = true;
                }
            } else if tag_lower == "/w:t" {
                in_t_tag = false;
            } else if tag_lower.starts_with("w:p")
                && !tag_lower.starts_with("w:ppr")
                && !tag_lower.starts_with("w:pstyle")
                && !tag_lower.contains('/')
            {
                // New paragraph — insert a newline.
                if !result.is_empty() && !result.ends_with('\n') {
                    result.push('\n');
                }
            } else if tag_lower.starts_with("w:tab") || tag_lower == "w:tab/" {
                result.push('\t');
            } else if tag_lower.starts_with("w:br") {
                result.push('\n');
            }
        } else if in_t_tag {
            result.push(ch);
        }
    }

    collapse_whitespace(&result)
}

/// Collapse runs of whitespace into single spaces / newlines.
fn collapse_whitespace(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_ws = false;
    for ch in s.chars() {
        if ch == '\n' {
            if !prev_ws {
                out.push('\n');
            }
            prev_ws = true;
        } else if ch.is_whitespace() {
            if !prev_ws {
                out.push(' ');
            }
            prev_ws = true;
        } else {
            out.push(ch);
            prev_ws = false;
        }
    }
    out.trim().to_string()
}

// ── Helpers ───────────────────────────────────────────────────────

/// Minimal HTML tag stripper (no external dependency).
/// Extracts text between tags and collapses whitespace.
fn strip_html_tags(html: &str) -> String {
    let mut result = String::with_capacity(html.len());
    let mut in_tag = false;
    let mut in_script = false;
    let mut in_style = false;

    let lower = html.to_lowercase();
    let chars: Vec<char> = html.chars().collect();
    let lower_chars: Vec<char> = lower.chars().collect();

    let mut i = 0;
    while i < chars.len() {
        if in_tag {
            if chars[i] == '>' {
                in_tag = false;
            }
            i += 1;
            continue;
        }

        if chars[i] == '<' {
            // Check for <script> or <style>
            let remaining: String = lower_chars[i..].iter().take(10).collect();
            if remaining.starts_with("<script") {
                in_script = true;
            } else if remaining.starts_with("<style") {
                in_style = true;
            } else if remaining.starts_with("</script") {
                in_script = false;
            } else if remaining.starts_with("</style") {
                in_style = false;
            }
            in_tag = true;
            i += 1;
            continue;
        }

        if !in_script && !in_style {
            result.push(chars[i]);
        }
        i += 1;
    }

    // Collapse whitespace.
    let mut collapsed = String::with_capacity(result.len());
    let mut prev_ws = false;
    for ch in result.chars() {
        if ch.is_whitespace() {
            if !prev_ws {
                collapsed.push(' ');
            }
            prev_ws = true;
        } else {
            collapsed.push(ch);
            prev_ws = false;
        }
    }

    collapsed.trim().to_string()
}

/// Returns `true` for hidden files/directories and common
/// non-content paths (node_modules, target, .git, etc.).
fn is_hidden_or_ignored(path: &Path) -> bool {
    for component in path.components() {
        if let Some(name) = component.as_os_str().to_str() {
            if name.starts_with('.') {
                return true;
            }
            if matches!(
                name,
                "node_modules" | "target" | "__pycache__" | ".git" | "dist" | "build"
            ) {
                return true;
            }
        }
    }
    false
}

// ── Tests ─────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_tags_basic() {
        let html = "<html><body><h1>Title</h1><p>Hello world</p></body></html>";
        let text = strip_html_tags(html);
        assert!(text.contains("Title"));
        assert!(text.contains("Hello world"));
        assert!(!text.contains('<'));
    }

    #[test]
    fn strip_tags_script() {
        let html = "<p>Before</p><script>var x = 1;</script><p>After</p>";
        let text = strip_html_tags(html);
        assert!(text.contains("Before"));
        assert!(text.contains("After"));
        assert!(!text.contains("var x"));
    }

    #[test]
    fn hidden_path_detection() {
        assert!(is_hidden_or_ignored(Path::new("/home/.git/config")));
        assert!(is_hidden_or_ignored(Path::new("project/node_modules/foo.js")));
        assert!(!is_hidden_or_ignored(Path::new("project/src/main.rs")));
    }

    #[test]
    fn docx_xml_extraction() {
        let xml = r#"<w:p><w:r><w:t>Hello</w:t></w:r><w:r><w:t> world</w:t></w:r></w:p>
                      <w:p><w:r><w:t>Second paragraph</w:t></w:r></w:p>"#;
        let text = extract_text_from_docx_xml(xml);
        assert!(text.contains("Hello world"));
        assert!(text.contains("Second paragraph"));
    }

    #[test]
    fn collapse_whitespace_works() {
        assert_eq!(collapse_whitespace("  hello   world  "), "hello world");
        assert_eq!(collapse_whitespace("a\n\n\nb"), "a\nb");
    }
}
