//! What the user can choose about the PDF. The extension fills this from its `[settings]`.

/// The page size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Paper {
    #[default]
    A4,
    Letter,
    Legal,
    A5,
}

impl Paper {
    /// Typst's name for it, as `#set page(paper: "...")` takes it.
    pub fn typst_name(self) -> &'static str {
        match self {
            Paper::A4 => "a4",
            Paper::Letter => "us-letter",
            Paper::Legal => "us-legal",
            Paper::A5 => "a5",
        }
    }

    /// From a setting's value (`a4`, `letter`, `legal`, `a5`, any case); `None` when unknown.
    pub fn parse(s: &str) -> Option<Paper> {
        match s.trim().to_ascii_lowercase().as_str() {
            "a4" => Some(Paper::A4),
            "letter" | "us-letter" => Some(Paper::Letter),
            "legal" | "us-legal" => Some(Paper::Legal),
            "a5" => Some(Paper::A5),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub paper: Paper,
    /// Page margin on every side, millimetres (5 to 50).
    pub margin_mm: u32,
    /// Body text size, points (8 to 16).
    pub font_size_pt: u32,
    /// Body font family. Empty: the built-in sans (Source Sans 3). A name that is not found
    /// among the embedded and system fonts falls back to the built-in one, never an error.
    pub font_family: String,
    /// A table of contents (from the headings) before the text.
    pub toc: bool,
    /// "N / M" centred in the footer.
    pub page_numbers: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            paper: Paper::A4,
            margin_mm: 20,
            font_size_pt: 11,
            font_family: String::new(),
            toc: false,
            page_numbers: true,
        }
    }
}
