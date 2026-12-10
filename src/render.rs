//! Markdown in, PDF bytes out: the one call the extension makes.

use std::path::Path;

use crate::{convert, pdf, Options};

/// Renders `markdown` to a PDF. `base_dir` is the folder of the Markdown file (relative image
/// paths resolve against it; `None` for an untitled document: local images are then left out).
/// The error is one or more plain-text lines fit to show the user.
pub fn render(markdown: &str, base_dir: Option<&Path>, opts: &Options) -> Result<Vec<u8>, String> {
    let mut assets = pdf::Assets::new(base_dir);
    let doc = convert::markdown_to_typst(markdown, &mut |url| assets.resolve_image(url));
    pdf::compile(&doc, &assets, opts)
}
