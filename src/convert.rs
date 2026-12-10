//! Markdown -> Typst markup. STUB: the `convert` worker replaces the body, keeping the signatures.
//!
//! The markup this module emits is compiled by `pdf::compile` after its preamble, so it may use
//! Typst's standard elements and these helpers the preamble defines (the contract between the
//! two modules; see BRIEF.md):
//!
//! - `#md-image("PATH", alt: "ALT")`      an image; PATH is what `resolve_image` returned
//! - `#md-missing-image("ALT", "URL")`    an image `resolve_image` refused (remote, missing)
//! - `#md-checkbox(true|false)`           a task list item's box, inline
//! - `#md-rule()`                         a thematic break

/// A converted document: the body markup and what the front matter said.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Document {
    /// Typst markup for the document body (no preamble, no `#set` rules).
    pub typst: String,
    /// From YAML front matter (`title:`, `author:`, `date:`), when present. Plain text.
    pub title: Option<String>,
    pub author: Option<String>,
    pub date: Option<String>,
}

/// Converts Markdown (CommonMark + GFM tables, task lists, strikethrough, footnotes, and YAML
/// front matter) to Typst markup. `resolve_image` is called once per image with the URL as the
/// Markdown has it (percent-decoded) and answers the path to give `#md-image`, or `None` when
/// the image cannot be embedded. Never fails: whatever the input, the output compiles.
pub fn markdown_to_typst(
    markdown: &str,
    resolve_image: &mut dyn FnMut(&str) -> Option<String>,
) -> Document {
    let _ = resolve_image;
    // stub: every line as a paragraph of escaped text
    let mut typst = String::new();
    for line in markdown.lines() {
        for c in line.chars() {
            if !c.is_alphanumeric() && !c.is_whitespace() {
                typst.push('\\');
            }
            typst.push(c);
        }
        typst.push_str("\n\n");
    }
    Document {
        typst,
        ..Document::default()
    }
}
