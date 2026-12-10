//! Compile an in-memory Typst document to PDF. Only images approved by `Assets` are visible.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, OnceLock};

use typst::diag::{FileError, FileResult, SourceDiagnostic};
use typst::foundations::{Bytes, Datetime};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World, WorldExt};
use typst_kit::fonts::FontStore;

use crate::convert::Document;
use crate::Options;

const MAX_IMAGE: u64 = 32 * 1024 * 1024;
const SOURCE_FONTS: [&[u8]; 6] = [
    include_bytes!("fonts/SourceSans3-Regular.otf"),
    include_bytes!("fonts/SourceSans3-It.otf"),
    include_bytes!("fonts/SourceSans3-Semibold.otf"),
    include_bytes!("fonts/SourceSans3-SemiboldIt.otf"),
    include_bytes!("fonts/SourceSans3-Bold.otf"),
    include_bytes!("fonts/SourceSans3-BoldIt.otf"),
];

static BASE_FONTS: OnceLock<FontStore> = OnceLock::new();
static SYSTEM_FONTS: OnceLock<FontStore> = OnceLock::new();
static LIBRARY: LazyLock<LazyHash<Library>> = LazyLock::new(|| LazyHash::new(Library::default()));

fn build_fonts(with_system: bool) -> FontStore {
    let mut store = FontStore::new();
    for data in SOURCE_FONTS {
        for font in Font::iter(Bytes::new(data)) {
            let info = font.info().clone();
            store.push((font, info));
        }
    }
    store.extend(typst_kit::fonts::embedded());
    if with_system {
        // Font paths are lazy: scanning reads their metadata, not their complete outlines.
        store.extend(typst_kit::fonts::system());
    }
    store
}

fn fonts(with_system: bool) -> &'static FontStore {
    if with_system {
        SYSTEM_FONTS.get_or_init(|| build_fonts(true))
    } else {
        BASE_FONTS.get_or_init(|| build_fonts(false))
    }
}

fn needs_system_fonts(doc: &Document, opts: &Options) -> bool {
    let requested = opts.font_family.trim().to_lowercase();
    let custom = !requested.is_empty() && !fonts(false).book().contains_family(&requested);
    custom
        || std::iter::once(doc.typst.as_str())
            .chain(doc.title.as_deref())
            .chain(doc.author.as_deref())
            .chain(doc.date.as_deref())
            .any(|s| s.chars().any(|c| c as u32 > 0x024f && !base_covers(c)))
}

/// Whether one of the embedded fonts has a glyph for `c`. Dashes, curly quotes, arrows and the
/// like are there, so ordinary prose never pays for the system font scan (seconds on a machine
/// with many fonts); only scripts and emoji the embedded fonts lack do. Answers are remembered.
fn base_covers(c: char) -> bool {
    static SEEN: LazyLock<Mutex<HashMap<char, bool>>> = LazyLock::new(Default::default);
    if c.is_whitespace() || c.is_control() {
        return true;
    }
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    *seen.entry(c).or_insert_with(|| {
        let store = fonts(false);
        (0..)
            .map_while(|i| store.font(i))
            .any(|font| font.info().coverage.contains(c as u32))
    })
}

fn wrap_code_lines(body: &str, opts: &Options) -> String {
    let page_mm: u32 = match opts.paper {
        crate::Paper::A4 => 210,
        crate::Paper::Letter | crate::Paper::Legal => 216,
        crate::Paper::A5 => 148,
    };
    let width_mm = page_mm
        .saturating_sub(opts.margin_mm.saturating_mul(2))
        .saturating_sub(7);
    let columns = ((width_mm as f64 / (opts.font_size_pt as f64 * 0.18)).floor() as usize).max(12);
    let mut output = String::with_capacity(body.len());
    let mut fence = None::<usize>;
    for line in body.split_inclusive('\n') {
        let bare = line.trim_end_matches('\n');
        let trimmed = bare.trim_start();
        let ticks = trimmed.bytes().take_while(|&b| b == b'`').count();
        if ticks >= 3 && fence.is_none() {
            fence = Some(ticks);
            output.push_str(line);
            continue;
        }
        if fence.is_some_and(|n| ticks == n && trimmed[ticks..].trim().is_empty()) {
            fence = None;
            output.push_str(line);
            continue;
        }
        if fence.is_some() {
            let mut count = 0;
            for c in bare.chars() {
                if count >= columns {
                    output.push('\n');
                    count = 0;
                }
                output.push(c);
                count += 1;
            }
            if line.ends_with('\n') {
                output.push('\n');
            }
        } else {
            output.push_str(line);
        }
    }
    output
}

/// The files a document may pull in: images, by the names `resolve_image` handed out.
pub struct Assets {
    base_dir: Option<PathBuf>,
    images: HashMap<String, Bytes>,
}

impl Assets {
    pub fn new(base_dir: Option<&Path>) -> Assets {
        Assets {
            base_dir: base_dir.map(Path::to_path_buf),
            images: HashMap::new(),
        }
    }

    /// Resolve a local image, sniff its format, and retain its bytes under a virtual path.
    pub fn resolve_image(&mut self, url: &str) -> Option<String> {
        let path = if let Some(path) = url.strip_prefix("file://") {
            let path = path.strip_prefix("localhost").unwrap_or(path);
            if !path.starts_with('/') {
                return None;
            }
            // file:///C:/dir/a.png names C:/dir/a.png on Windows
            let drive = path.as_bytes().get(1).is_some_and(u8::is_ascii_alphabetic)
                && path.as_bytes().get(2) == Some(&b':');
            PathBuf::from(if cfg!(windows) && drive {
                &path[1..]
            } else {
                path
            })
        } else {
            // Reject URI schemes, including data and remote URLs, without treating a colon in
            // an ordinary file name as a scheme.
            // A single letter before the colon is a Windows drive (C:\dir\a.png), not a scheme.
            if url.split_once(':').is_some_and(|(scheme, _)| {
                scheme.len() > 1
                    && scheme
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
            }) {
                return None;
            }
            let p = Path::new(url);
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                self.base_dir.as_ref()?.join(p)
            }
        };
        let file = File::open(path).ok()?;
        if file.metadata().ok()?.len() > MAX_IMAGE {
            return None;
        }
        let mut data = Vec::new();
        file.take(MAX_IMAGE + 1).read_to_end(&mut data).ok()?;
        if data.len() as u64 > MAX_IMAGE {
            return None;
        }
        let ext = image_kind(&data)?;
        let name = format!("/img/{}.{}", self.images.len() + 1, ext);
        self.images.insert(name.clone(), Bytes::new(data));
        Some(name)
    }
}

fn image_kind(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("png");
    }
    if data.starts_with(b"\xff\xd8\xff") {
        return Some("jpg");
    }
    if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        return Some("gif");
    }
    if data.len() >= 12 && data.starts_with(b"RIFF") && &data[8..12] == b"WEBP" {
        return Some("webp");
    }
    // SVG may have an XML declaration, comments or leading whitespace. Typst validates it.
    if let Ok(text) = std::str::from_utf8(data) {
        let head = text.trim_start_matches('\u{feff}').trim_start();
        if head.contains("<svg") {
            return Some("svg");
        }
    }
    None
}

struct PdfWorld<'a> {
    main: FileId,
    source: Source,
    images: &'a HashMap<String, Bytes>,
    fonts: &'static FontStore,
}

impl World for PdfWorld<'_> {
    fn library(&self) -> &LazyHash<Library> {
        &LIBRARY
    }
    fn book(&self) -> &LazyHash<FontBook> {
        self.fonts.book()
    }
    fn main(&self) -> FileId {
        self.main
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main {
            Ok(self.source.clone())
        } else {
            Err(FileError::NotFound(PathBuf::from(
                id.vpath().get_with_slash(),
            )))
        }
    }
    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if id == self.main {
            return Ok(Bytes::from_string(self.source.text().to_owned()));
        }
        if !matches!(id.root(), VirtualRoot::Project) {
            return Err(FileError::AccessDenied);
        }
        self.images
            .get(id.vpath().get_with_slash())
            .cloned()
            .ok_or_else(|| FileError::NotFound(PathBuf::from(id.vpath().get_with_slash())))
    }
    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.font(index)
    }
    fn today(&self, _: Option<typst::foundations::Duration>) -> Option<Datetime> {
        None
    }
}

fn typst_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

fn preamble(doc: &Document, fonts: &FontStore, opts: &Options) -> String {
    let font = if !opts.font_family.trim().is_empty()
        && fonts
            .book()
            .contains_family(&opts.font_family.to_lowercase())
    {
        opts.font_family.as_str()
    } else {
        "Source Sans 3"
    };
    let title = doc
        .title
        .as_deref()
        .map(typst_string)
        .unwrap_or_else(|| "\"\"".into());
    let author = doc
        .author
        .as_deref()
        .map(typst_string)
        .unwrap_or_else(|| "\"\"".into());
    let footer = if opts.page_numbers {
        "footer: context align(center)[#text(size: 8pt, fill: rgb(\"#7a8494\"))[#counter(page).display() / #counter(page).final().at(0)]],"
    } else {
        ""
    };
    let mut s = format!(
        r##"
#set document(title: {title}, author: {author})
#set page(paper: "{}", margin: {}mm, {footer})
#set text(font: ({}, "Libertinus Serif", "New Computer Modern", "DejaVu Sans Mono"), size: {}pt, lang: "en")
#set par(justify: false, leading: 0.72em, spacing: 1.1em, first-line-indent: 0pt)
#set heading(numbering: none)
#show heading: it => {{
  set text(weight: "semibold", fill: rgb("#202a38"))
  block(above: 1.6em, below: 0.9em, sticky: true)[
    #if it.level <= 2 {{
      stack(spacing: 0.45em, it, line(length: 100%, stroke: 0.5pt + rgb("#dce2e8")))
    }} else {{ it }}
  ]
}}
#show link: set text(fill: rgb("#1769aa"))
#show raw.where(block: false): it => box(fill: rgb("#f1f3f5"), radius: 2pt, inset: (x: 3pt, y: 1pt))[#text(font: "DejaVu Sans Mono", size: 0.85em)[#it]]
#show raw.where(block: true): it => block(width: 100%, breakable: true, fill: rgb("#f6f8fa"), radius: 4pt, inset: 9pt, above: 0.7em, below: 0.7em)[#set text(font: "DejaVu Sans Mono", size: 0.85em); #it]
#set table(stroke: (x: none, y: 0.5pt + rgb("#dce2e8")), inset: (x: 6pt, y: 5pt))
#show table.cell.where(y: 0): set text(weight: "semibold")
#show quote: it => block(width: 100%, inset: (left: 12pt, right: 5pt, top: 4pt, bottom: 4pt), stroke: (left: 2pt + rgb("#c7d0d9")), above: 0.8em, below: 0.8em)[#set text(fill: rgb("#586474")); #it.body]
#set list(indent: 1.25em, body-indent: 0.4em)
#set enum(indent: 1.25em, body-indent: 0.4em)
#let md-image(path, alt: "") = image(path, width: auto, height: auto, fit: "contain", alt: alt)
#let md-missing-image(alt, url) = text(fill: rgb("#7a8494"))[#if alt == "" {{ "[image]" }} else {{ alt }}]
#let md-checkbox(done) = box(width: 1.1em)[#if done {{ "☑" }} else {{ "☐" }}]
#let md-rule() = block(above: 0.8em, below: 0.8em)[#line(length: 100%, stroke: 0.6pt + rgb("#cbd3dc"))]
"##,
        opts.paper.typst_name(),
        opts.margin_mm,
        typst_string(font),
        opts.font_size_pt
    );
    if let Some(t) = &doc.title {
        s.push_str(&format!("\n#block(above: 0pt, below: 1.4em)[#text(size: 2em, weight: \"bold\", fill: rgb(\"#202a38\"))[{}]", escape_markup(t)));
        s.push_str("\n#linebreak()\n");
        if let Some(a) = &doc.author {
            s.push_str(&format!(
                "\n#text(fill: rgb(\"#687587\"))[{}]",
                escape_markup(a)
            ));
            if doc.date.is_some() {
                s.push_str("  ·  ");
            }
        }
        if let Some(d) = &doc.date {
            s.push_str(&format!(
                "\n#text(fill: rgb(\"#687587\"))[{}]",
                escape_markup(d)
            ));
        }
        s.push_str("\n]\n");
    }
    if opts.toc {
        s.push_str("\n#outline(title: [Contents])\n\n");
    }
    s
}

fn escape_markup(text: &str) -> String {
    let mut s = String::new();
    for c in text.chars() {
        if matches!(
            c,
            '\\' | '#' | '*' | '_' | '[' | ']' | '<' | '>' | '@' | '$'
        ) {
            s.push('\\');
        }
        s.push(c);
    }
    s
}

fn diagnostics(errors: &[SourceDiagnostic], world: &PdfWorld<'_>, body_line: usize) -> String {
    errors
        .iter()
        .map(|d| {
            let mut msg = d.message.to_string();
            if let Some(range) = world.range(d.span) {
                if let Some(line) = world.source.lines().byte_to_line(range.start) {
                    if line >= body_line {
                        let body = world.source.text().lines().nth(line).unwrap_or("").trim();
                        msg = format!(
                            "line {}: {}{}",
                            line - body_line + 1,
                            msg,
                            if body.is_empty() {
                                String::new()
                            } else {
                                format!(" — {body}")
                            }
                        );
                    } else {
                        msg = format!("preamble line {}: {msg}", line + 1);
                    }
                }
            }
            msg
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Compile the document to PDF bytes; errors include the source line where available.
pub fn compile(doc: &Document, assets: &Assets, opts: &Options) -> Result<Vec<u8>, String> {
    let fonts = fonts(needs_system_fonts(doc, opts));
    let prefix = preamble(doc, fonts, opts);
    let body_line = prefix.lines().count() + 1;
    let source = format!("{prefix}\n{}", wrap_code_lines(&doc.typst, opts));
    let main = RootedPath::new(
        VirtualRoot::Project,
        VirtualPath::new("/doc.typst").map_err(|e| e.to_string())?,
    )
    .intern();
    let world = PdfWorld {
        main,
        source: Source::new(main, source),
        images: &assets.images,
        fonts,
    };
    let result = typst::compile(&world);
    let document = result
        .output
        .map_err(|e| diagnostics(&e, &world, body_line))?;
    typst_pdf::pdf(&document, &typst_pdf::PdfOptions::default())
        .map_err(|e| diagnostics(&e, &world, body_line))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Paper;

    #[test]
    fn images_are_sniffed_and_virtualized() {
        let dir = std::env::temp_dir().join(format!("markdown-pdf-images-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("fake.jpg"), b"not an image").unwrap();
        std::fs::write(
            dir.join("icon.xyz"),
            b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"></svg>",
        )
        .unwrap();
        let mut assets = Assets::new(Some(&dir));
        assert!(assets.resolve_image("fake.jpg").is_none());
        assert!(assets.resolve_image("https://example.com/x.png").is_none());
        assert!(assets.resolve_image("data:image/png;base64,AA").is_none());
        assert!(assets.resolve_image("icon.xyz").unwrap().ends_with(".svg"));
        let absolute = dir.join("icon.xyz");
        assert!(assets.resolve_image(absolute.to_str().unwrap()).is_some());
        // /dir/icon.xyz on Unix, /C:/dir/icon.xyz on Windows
        let url_path = absolute.to_str().unwrap().replace('\\', "/");
        let url_path = if url_path.starts_with('/') {
            url_path
        } else {
            format!("/{url_path}")
        };
        assert!(assets
            .resolve_image(&format!("file://{url_path}"))
            .is_some());
        assert!(assets
            .resolve_image(&format!("file://localhost{url_path}"))
            .is_some());
        let oversized = dir.join("large.png");
        std::fs::File::create(&oversized)
            .unwrap()
            .set_len(MAX_IMAGE + 1)
            .unwrap();
        assert!(assets.resolve_image("large.png").is_none());
        assert!(Assets::new(None).resolve_image("icon.xyz").is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn pdf_smoke_and_options() {
        let doc = Document {
            title: Some("A Client Document".into()),
            author: Some("Matthew Smith".into()),
            date: Some("2026-12-10".into()),
            typst: "= Introduction\n\nHello *world*. See #link(\"https://example.com\")[the link].\n\n#md-checkbox(true) Done. #md-checkbox(false) Pending.\n\n#md-rule()\n\n#md-missing-image(\"Lost image\", \"https://example.com/lost\")\n\n#quote(block: true)[Quoted text.]\n\n#footnote[Footnote words.]\n".into(),
        };
        for paper in [Paper::A4, Paper::Letter, Paper::Legal, Paper::A5] {
            let mut opts = Options {
                paper,
                ..Options::default()
            };
            if paper == Paper::A5 {
                opts.toc = true;
                opts.page_numbers = false;
                opts.margin_mm = 5;
                opts.font_size_pt = 8;
                opts.font_family = "Nonexistent Font Family".into();
            }
            let bytes = compile(&doc, &Assets::new(None), &opts).unwrap();
            assert!(bytes.starts_with(b"%PDF-"));
            if paper == Paper::A4 {
                std::fs::write(std::env::temp_dir().join("markdown-pdf-smoke.pdf"), bytes).unwrap();
            }
        }
        let extreme = Options {
            margin_mm: 50,
            font_size_pt: 16,
            ..Options::default()
        };
        assert!(compile(&doc, &Assets::new(None), &extreme)
            .unwrap()
            .starts_with(b"%PDF-"));
    }

    #[test]
    fn errors_include_body_line() {
        let doc = Document {
            typst: "Hello\n\n#not_a_function()\n".into(),
            ..Document::default()
        };
        let err = compile(&doc, &Assets::new(None), &Options::default()).unwrap_err();
        assert!(
            err.contains("line 3") && err.contains("not_a_function"),
            "{err}"
        );
    }
    #[test]
    fn stress_document() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pdf");
        let mut assets = Assets::new(Some(&root));
        let png = assets.resolve_image("blue.png").unwrap();
        let svg = assets.resolve_image("green.svg").unwrap();
        let mut body = format!("= Stress Test\n\nA paragraph with *strong*, _emphasis_, #strike[deleted], #sub[sub], #super[super], #highlight[highlight], `inline code`, #link(\"https://example.com\")[a link], and CJK 日本語 中文 한국어 plus emoji 😀.\n\n#md-image(\"{png}\", alt: \"blue png\")\n\n#md-image(\"{svg}\", alt: \"green svg\")\n\n#md-missing-image(\"Lost image\", \"https://example.com\")\n\n#md-checkbox(true) Complete. #md-checkbox(false) Open.\n\n#md-rule()\n\n#quote(block: true)[A quoted sentence.]\n\n- First\n  - Nested\n    - Deeply nested\n- Second\n\n#enum(start: 3, [Third], [Fourth])\n\n#table(columns: 2, table.header([Name], [Value]),\n");
        for i in 0..60 {
            body.push_str(&format!("[Row {i}], [Value {i}],\n"));
        }
        body.push_str(")\n\n== Code\n\n```rust\n");
        body.push_str(&format!(
            "let very_long_line = \"{}\";\n",
            "abcdefghij".repeat(32)
        ));
        for i in 0..400 {
            body.push_str(&format!(
                "let value_{i} = {i}; // A line of source code for the stress document\n"
            ));
        }
        body.push_str("```\n\nA sentence with a footnote#footnote[Footnote content].\n");
        let doc = Document {
            typst: body,
            title: Some("Stress Test".into()),
            author: Some("PDF Worker".into()),
            date: Some("2026-12-10".into()),
        };
        let started = std::time::Instant::now();
        let bytes = compile(
            &doc,
            &assets,
            &Options {
                toc: true,
                ..Options::default()
            },
        )
        .unwrap();
        eprintln!("stress compile: {:?}", started.elapsed());
        assert!(bytes.starts_with(b"%PDF-"));
        std::fs::write(std::env::temp_dir().join("markdown-pdf-stress.pdf"), bytes).unwrap();
    }

    #[test]
    fn measure_font_startup() {
        let start = std::time::Instant::now();
        let store = fonts(true);
        eprintln!(
            "font startup: {:?}; {} families",
            start.elapsed(),
            store.book().families().count()
        );
    }

    #[test]
    fn measure_base_font_startup() {
        let start = std::time::Instant::now();
        let store = fonts(false);
        eprintln!(
            "base font startup: {:?}; {} families",
            start.elapsed(),
            store.book().families().count()
        );
    }
}
