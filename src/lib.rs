//! markdown-pdf: Markdown to PDF for the rhun editor, with no external tools.
//!
//! The pipeline is `convert` (Markdown -> Typst markup, pulldown-cmark) then `pdf` (Typst markup
//! -> PDF bytes, the Typst compiler as a library with embedded fonts); `render` joins the two.
//! `src/main.rs` is the rhun extension around it.

pub mod convert;
pub mod options;
pub mod pdf;
pub mod render;

pub use options::{Options, Paper};
pub use render::render;
