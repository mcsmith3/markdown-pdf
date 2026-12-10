//! Typst markup -> PDF bytes. STUB: the `pdf` worker replaces the bodies, keeping the signatures.
//!
//! Owns the preamble (page, fonts, the look of headings, code, tables, quotes, links) and the
//! helpers `convert` emits calls to: `md-image`, `md-missing-image`, `md-checkbox`, `md-rule`
//! (see src/convert.rs and BRIEF.md).

use std::path::{Path, PathBuf};

use crate::convert::Document;
use crate::Options;

/// The files a document may pull in: images, by the names `resolve_image` handed out.
pub struct Assets {
    #[allow(dead_code)]
    base_dir: Option<PathBuf>,
}

impl Assets {
    pub fn new(base_dir: Option<&Path>) -> Assets {
        Assets {
            base_dir: base_dir.map(Path::to_path_buf),
        }
    }

    /// `url` is an image's URL as the Markdown has it, percent-decoded: a path relative to
    /// `base_dir`, an absolute path, or a `file://` URL. Answers the path to write in
    /// `#md-image("...")` (any string the `compile` of this same `Assets` will find again), or
    /// `None` when it cannot be embedded: remote (`http:`, `https:`, `data:`), missing,
    /// unreadable, or not a format Typst reads (PNG, JPEG, GIF, WebP, SVG).
    pub fn resolve_image(&mut self, url: &str) -> Option<String> {
        let _ = url;
        None
    }
}

/// Compiles the document to PDF bytes. The error is plain text for the user (Typst's
/// diagnostics, one per line), never a panic.
pub fn compile(doc: &Document, assets: &Assets, opts: &Options) -> Result<Vec<u8>, String> {
    let _ = (assets, opts);
    // stub: not a real PDF, enough for the extension's plumbing to be tested
    Ok(format!("%PDF-1.7\n% stub\n{}\n%%EOF\n", doc.typst).into_bytes())
}
