//! Markdown to a Typst document body.

use pulldown_cmark::{Alignment, CodeBlockKind, Event, Options, Parser, Tag};
use std::collections::HashMap;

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

#[derive(Clone)]
enum Node<'a> {
    Group(Tag<'a>, Vec<Node<'a>>),
    Leaf(Event<'a>),
}

/// Converts Markdown (CommonMark + GFM tables, task lists, strikethrough, footnotes, and YAML
/// front matter) to Typst markup. `resolve_image` is called once per image with the URL as the
/// Markdown has it (percent-decoded) and answers the path to give `#md-image`, or `None` when
/// the image cannot be embedded. Never fails: whatever the input, the output compiles.
pub fn markdown_to_typst(
    markdown: &str,
    resolve_image: &mut dyn FnMut(&str) -> Option<String>,
) -> Document {
    let (body, mut doc) = front_matter(markdown);
    let opts = Options::ENABLE_TABLES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_MATH;
    let mut frames: Vec<(Tag<'_>, Vec<Node<'_>>)> = Vec::new();
    let mut roots = Vec::new();
    for event in Parser::new_ext(body, opts) {
        match event {
            Event::Start(tag) => frames.push((tag, Vec::new())),
            Event::End(_) => {
                if let Some((tag, children)) = frames.pop() {
                    let node = Node::Group(tag, children);
                    if let Some((_, parent)) = frames.last_mut() {
                        parent.push(node);
                    } else {
                        roots.push(node);
                    }
                }
            }
            leaf => {
                if let Some((_, children)) = frames.last_mut() {
                    children.push(Node::Leaf(leaf));
                } else {
                    roots.push(Node::Leaf(leaf));
                }
            }
        }
    }
    let mut footnotes = HashMap::new();
    for node in &roots {
        if let Node::Group(Tag::FootnoteDefinition(name), content) = node {
            footnotes.insert(name.as_ref(), content.as_slice());
        }
    }
    let mut renderer = Renderer {
        resolve_image,
        footnotes,
        active_footnotes: Vec::new(),
    };
    renderer.blocks(&roots, &mut doc.typst, 0);
    doc
}

fn front_matter(markdown: &str) -> (&str, Document) {
    let Some(rest) = markdown
        .strip_prefix("---\n")
        .or_else(|| markdown.strip_prefix("---\r\n"))
    else {
        return (markdown, Document::default());
    };
    let mut offset = 0;
    let mut metadata = Document::default();
    let mut keys = 0;
    for line in rest.split_inclusive('\n') {
        offset += line.len();
        let line = line.trim_end_matches(['\r', '\n']);
        if line == "---" || line == "..." {
            return if keys > 0 {
                (&rest[offset..], metadata)
            } else {
                (markdown, Document::default())
            };
        }
        if !yaml_like(line) {
            // a document that merely starts with a thematic break
            return (markdown, Document::default());
        }
        if line.split_once(':').is_some() {
            keys += 1;
        }
        if let Some((key, value)) = line.split_once(':') {
            let value = value.trim();
            let value = if (value.starts_with('"') && value.ends_with('"'))
                || (value.starts_with('\'') && value.ends_with('\''))
            {
                value.get(1..value.len().saturating_sub(1)).unwrap_or("")
            } else {
                value
            };
            match key.trim() {
                "title" => metadata.title = Some(value.to_owned()),
                "author" => metadata.author = Some(value.to_owned()),
                "date" => metadata.date = Some(value.to_owned()),
                _ => {}
            }
        }
    }
    (markdown, Document::default())
}

/// Whether a line can belong to a YAML block: blank, a comment, a continuation (indented or a
/// list item), or `key: value` with a plain key.
fn yaml_like(line: &str) -> bool {
    if line.trim().is_empty() || line.starts_with([' ', '\t', '-']) {
        return true;
    }
    match line.split_once(':') {
        Some((key, _)) => {
            !key.is_empty()
                && key
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ' '))
        }
        None => false,
    }
}

struct Renderer<'a, 'b> {
    resolve_image: &'b mut dyn FnMut(&str) -> Option<String>,
    footnotes: HashMap<&'a str, &'a [Node<'a>]>,
    active_footnotes: Vec<String>,
}

impl Renderer<'_, '_> {
    fn blocks(&mut self, nodes: &[Node<'_>], out: &mut String, depth: usize) {
        if depth > 128 {
            let mut fallback = String::new();
            plain(nodes, &mut fallback);
            text_expr(&fallback, out);
            return;
        }
        for node in nodes {
            match node {
                Node::Group(Tag::FootnoteDefinition(_), _) => {}
                Node::Group(Tag::Paragraph, children) => {
                    self.inlines(children, out, depth + 1);
                    out.push_str("\n\n");
                }
                Node::Group(Tag::Heading { level, .. }, children) => {
                    for _ in 0..(*level as usize) {
                        out.push('=');
                    }
                    out.push(' ');
                    self.inlines(children, out, depth + 1);
                    out.push_str("\n\n");
                }
                Node::Group(Tag::CodeBlock(kind), children) => {
                    let mut code = String::new();
                    plain(children, &mut code);
                    let lang = match kind {
                        CodeBlockKind::Indented => "",
                        CodeBlockKind::Fenced(info) => info.split_whitespace().next().unwrap_or(""),
                    };
                    raw_block(&code, lang, out);
                    out.push_str("\n\n");
                }
                Node::Group(Tag::BlockQuote(_), children) if depth > 12 => {
                    self.blocks(children, out, depth);
                }
                Node::Group(Tag::BlockQuote(_), children) => {
                    out.push_str("#quote(block: true)[\n");
                    self.blocks(children, out, depth + 1);
                    out.push_str("]\n\n");
                }
                Node::Group(Tag::List(_), children) if depth > 12 => {
                    for child in children {
                        if let Node::Group(Tag::Item, item) = child {
                            self.blocks(item, out, depth);
                        }
                    }
                }
                Node::Group(Tag::List(start), children) => {
                    if let Some(start) = start {
                        out.push_str(&format!("#enum(start: {}, ", start.min(&(i64::MAX as u64))));
                    } else {
                        out.push_str("#list(");
                    }
                    for child in children {
                        if let Node::Group(Tag::Item, item) = child {
                            out.push_str("[\n");
                            self.blocks(item, out, depth + 1);
                            out.push_str("], ");
                        }
                    }
                    out.push_str(")\n\n");
                }
                Node::Group(Tag::Item, children) => self.blocks(children, out, depth + 1),
                Node::Group(Tag::Table(align), children) => {
                    let columns = align.len().max(1);
                    out.push_str(&format!("#table(columns: {columns}, align: ("));
                    for alignment in align {
                        out.push_str(match alignment {
                            Alignment::Right => "right,",
                            Alignment::Center => "center,",
                            _ => "left,",
                        });
                    }
                    if align.is_empty() {
                        out.push_str("left,");
                    }
                    out.push_str("), ");
                    for row in children {
                        match row {
                            Node::Group(Tag::TableHead, cells) => {
                                out.push_str("table.header(");
                                self.table_cells(cells, out, depth + 1);
                                out.push_str("), ");
                            }
                            Node::Group(Tag::TableRow, cells) => {
                                self.table_cells(cells, out, depth + 1)
                            }
                            _ => {}
                        }
                    }
                    out.push_str(")\n\n");
                }
                Node::Group(Tag::HtmlBlock, children) => {
                    let mut html = String::new();
                    plain(children, &mut html);
                    html_render(&html, out);
                    out.push_str("\n\n");
                }
                Node::Group(_, children) => self.blocks(children, out, depth + 1),
                Node::Leaf(Event::Rule) => out.push_str("#md-rule()\n\n"),
                Node::Leaf(Event::DisplayMath(math)) => {
                    raw_block(math, "", out);
                    out.push_str("\n\n");
                }
                Node::Leaf(Event::TaskListMarker(checked)) => {
                    out.push_str(if *checked {
                        "#md-checkbox(true) "
                    } else {
                        "#md-checkbox(false) "
                    });
                }
                Node::Leaf(_) => self.inlines(std::slice::from_ref(node), out, depth + 1),
            }
        }
    }

    fn table_cells(&mut self, cells: &[Node<'_>], out: &mut String, depth: usize) {
        for cell in cells {
            if let Node::Group(Tag::TableCell, children) = cell {
                out.push('[');
                self.inlines(children, out, depth + 1);
                out.push_str("], ");
            }
        }
    }

    fn inlines(&mut self, nodes: &[Node<'_>], out: &mut String, depth: usize) {
        if depth > 128 {
            let mut fallback = String::new();
            plain(nodes, &mut fallback);
            text_expr(&fallback, out);
            return;
        }
        let mut html_stack: Vec<&str> = Vec::new();
        for node in nodes {
            if html_stack.last() == Some(&"raw")
                && !matches!(
                    node,
                    Node::Leaf(Event::Text(_) | Event::Html(_) | Event::InlineHtml(_))
                )
            {
                let mut text = String::new();
                plain(std::slice::from_ref(node), &mut text);
                string_inner(&text, out);
                continue;
            }
            match node {
                Node::Group(Tag::Emphasis, children) => self.wrap("emph", children, out, depth),
                Node::Group(Tag::Strong, children) => self.wrap("strong", children, out, depth),
                Node::Group(Tag::Strikethrough, children) => {
                    self.wrap("strike", children, out, depth)
                }
                Node::Group(Tag::Superscript, children) => self.wrap("super", children, out, depth),
                Node::Group(Tag::Subscript, children) => self.wrap("sub", children, out, depth),
                Node::Group(Tag::Link { dest_url, .. }, children) => {
                    if safe_link(dest_url) {
                        out.push_str("#link(");
                        string_lit(dest_url, out);
                        out.push_str(")[");
                        self.inlines(children, out, depth + 1);
                        out.push(']');
                    } else {
                        self.inlines(children, out, depth + 1);
                    }
                }
                Node::Group(Tag::Image { dest_url, .. }, children) => {
                    let mut alt = String::new();
                    plain(children, &mut alt);
                    let url = percent_decode(dest_url);
                    if let Some(path) = (self.resolve_image)(&url) {
                        out.push_str("#md-image(");
                        string_lit(&path, out);
                        out.push_str(", alt: ");
                        string_lit(&alt, out);
                        out.push(')');
                    } else {
                        out.push_str("#md-missing-image(");
                        string_lit(&alt, out);
                        out.push_str(", ");
                        string_lit(&url, out);
                        out.push(')');
                    }
                }
                Node::Group(Tag::Paragraph, children) => self.inlines(children, out, depth + 1),
                Node::Group(_, children) => self.inlines(children, out, depth + 1),
                Node::Leaf(Event::Text(s)) => {
                    if html_stack.last() == Some(&"raw") {
                        string_inner(s, out);
                    } else {
                        text_expr(s, out);
                    }
                }
                Node::Leaf(Event::Code(s) | Event::InlineMath(s)) => {
                    out.push_str("#raw(");
                    string_lit(s, out);
                    out.push(')');
                }
                Node::Leaf(Event::DisplayMath(s)) => {
                    out.push_str("#raw(");
                    string_lit(s, out);
                    out.push_str(", block: true)");
                }
                Node::Leaf(Event::SoftBreak) => out.push(' '),
                Node::Leaf(Event::HardBreak) => out.push_str("#linebreak()"),
                Node::Leaf(Event::TaskListMarker(checked)) => out.push_str(if *checked {
                    "#md-checkbox(true) "
                } else {
                    "#md-checkbox(false) "
                }),
                Node::Leaf(Event::FootnoteReference(name)) => {
                    if let Some(&content) = self.footnotes.get(name.as_ref()) {
                        if !self
                            .active_footnotes
                            .iter()
                            .any(|active| *active == name.as_ref())
                        {
                            self.active_footnotes.push(name.to_string());
                            out.push_str("#footnote[");
                            self.blocks(content, out, depth + 1);
                            out.push(']');
                            self.active_footnotes.pop();
                        } else {
                            text_expr(name, out);
                        }
                    } else {
                        text_expr(&format!("[^{name}]"), out);
                    }
                }
                Node::Leaf(Event::Html(s) | Event::InlineHtml(s)) => {
                    html_fragment(s, out, &mut html_stack)
                }
                Node::Leaf(Event::Rule) => out.push_str("#md-rule()"),
                Node::Leaf(Event::Start(_) | Event::End(_)) => {}
            }
        }
        for tag in html_stack {
            out.push_str(if tag == "raw" { "\")" } else { "]" });
        }
    }

    fn wrap(&mut self, name: &str, children: &[Node<'_>], out: &mut String, depth: usize) {
        out.push('#');
        out.push_str(name);
        out.push('[');
        self.inlines(children, out, depth + 1);
        out.push(']');
    }
}

fn safe_link(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    ["https://", "http://", "mailto:", "ftp://"]
        .iter()
        .any(|p| lower.starts_with(p))
        && !url.chars().any(char::is_whitespace)
}

fn text_expr(s: &str, out: &mut String) {
    if !s.is_empty() {
        out.push_str("#text(");
        string_lit(s, out);
        out.push(')');
    }
}

fn string_lit(s: &str, out: &mut String) {
    out.push('"');
    string_inner(s, out);
    out.push('"');
}

fn string_inner(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
}

fn plain(nodes: &[Node<'_>], out: &mut String) {
    let mut stack = vec![nodes.iter()];
    while let Some(items) = stack.last_mut() {
        match items.next() {
            Some(Node::Group(_, children)) => stack.push(children.iter()),
            Some(Node::Leaf(
                Event::Text(s)
                | Event::Code(s)
                | Event::Html(s)
                | Event::InlineHtml(s)
                | Event::InlineMath(s)
                | Event::DisplayMath(s),
            )) => out.push_str(s),
            Some(Node::Leaf(Event::SoftBreak | Event::HardBreak)) => out.push('\n'),
            Some(_) => {}
            None => {
                stack.pop();
            }
        }
    }
}

fn raw_block(code: &str, language: &str, out: &mut String) {
    let longest = code.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest.max(2) + 1);
    out.push_str(&fence);
    for c in language
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '+'))
    {
        out.push(c);
    }
    out.push('\n');
    out.push_str(code);
    if !code.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&fence);
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(a), Some(b)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                decoded.push((a * 16 + b) as u8);
                i += 3;
                continue;
            }
        }
        decoded.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn html_render(html: &str, out: &mut String) {
    let mut stack = Vec::new();
    html_fragment(html, out, &mut stack);
    for tag in stack {
        out.push_str(if tag == "raw" { "\")" } else { "]" });
    }
}

fn html_fragment(html: &str, out: &mut String, stack: &mut Vec<&str>) {
    let mut rest = html;
    while !rest.is_empty() {
        if let Some(start) = rest.find('<') {
            html_text(&rest[..start], out, stack);
            rest = &rest[start..];
        } else {
            html_text(rest, out, stack);
            break;
        }
        if rest.starts_with("<!--") {
            if let Some(end) = rest.find("-->") {
                rest = &rest[end + 3..];
                continue;
            }
            break;
        }
        let Some(end) = rest.find('>') else {
            html_text(rest, out, stack);
            break;
        };
        let tag = rest[1..end].trim();
        rest = &rest[end + 1..];
        let closing = tag.starts_with('/');
        let name = tag
            .trim_start_matches('/')
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let typst = match name.as_str() {
            "b" | "strong" => Some("strong"),
            "i" | "em" => Some("emph"),
            "del" | "s" => Some("strike"),
            "sub" => Some("sub"),
            "sup" => Some("super"),
            "mark" => Some("highlight"),
            "code" | "kbd" => Some("raw"),
            _ => None,
        };
        if name == "br" {
            out.push_str("#linebreak()");
        } else if let Some(typst) = typst {
            if closing {
                if stack.last() == Some(&typst) {
                    stack.pop();
                    out.push_str(if typst == "raw" { "\")" } else { "]" });
                }
            } else {
                if typst == "raw" {
                    out.push_str("#raw(\"");
                } else {
                    out.push('#');
                    out.push_str(typst);
                    out.push('[');
                }
                stack.push(typst);
            }
        }
    }
}

fn html_text(text: &str, out: &mut String, stack: &[&str]) {
    if stack.last() == Some(&"raw") {
        string_inner(text, out);
    } else {
        text_expr(text, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};
    use typst::diag::{FileError, FileResult};
    use typst::foundations::{Bytes, Datetime};
    use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
    use typst::text::{Font, FontBook};
    use typst::utils::LazyHash;
    use typst::{Library, LibraryExt, World};
    use typst_kit::fonts::{self, FontStore};

    struct TestWorld {
        library: LazyHash<Library>,
        source: Source,
        fonts: FontStore,
    }

    impl TestWorld {
        fn new(body: &str) -> Self {
            let id = FileId::new(RootedPath::new(
                VirtualRoot::Project,
                VirtualPath::new("/test.typ").expect("test path"),
            ));
            let preamble = "#let md-image(path, alt: \"\") = [image]\n#let md-missing-image(alt, url) = [missing image]\n#let md-checkbox(checked) = [box]\n#let md-rule() = line(length: 100%)\n";
            let source = Source::new(id, format!("{preamble}\n{body}"));
            let mut fonts = FontStore::new();
            fonts.extend(fonts::embedded());
            Self {
                library: LazyHash::new(Library::default()),
                source,
                fonts,
            }
        }
    }

    impl World for TestWorld {
        fn library(&self) -> &LazyHash<Library> {
            &self.library
        }
        fn book(&self) -> &LazyHash<FontBook> {
            self.fonts.book()
        }
        fn main(&self) -> FileId {
            self.source.id()
        }
        fn source(&self, id: FileId) -> FileResult<Source> {
            if id == self.source.id() {
                Ok(self.source.clone())
            } else {
                Err(FileError::NotFound(PathBuf::from("missing")))
            }
        }
        fn file(&self, _: FileId) -> FileResult<Bytes> {
            Err(FileError::NotFound(PathBuf::from("missing")))
        }
        fn font(&self, index: usize) -> Option<Font> {
            self.fonts.font(index)
        }
        fn today(&self, _: Option<typst::foundations::Duration>) -> Option<Datetime> {
            None
        }
    }

    fn compile(markdown: &str) {
        let doc = markdown_to_typst(markdown, &mut |_| None);
        let world = TestWorld::new(&doc.typst);
        let result = typst::compile(&world);
        match result.output {
            Ok(paged) => {
                let _ = typst_pdf::pdf(&paged, &typst_pdf::PdfOptions::default());
            }
            Err(errors) => panic!(
                "Typst errors for {markdown:?}: {errors:#?}\nGenerated:\n{}",
                doc.typst
            ),
        }
    }

    #[test]
    fn simple_constructs() {
        let doc = markdown_to_typst("# Hi\n\nA *B* and **C**.", &mut |_| None);
        assert_eq!(doc.typst, "= #text(\"Hi\")\n\n#text(\"A \")#emph[#text(\"B\")]#text(\" and \")#strong[#text(\"C\")]#text(\".\")\n\n");
        let doc = markdown_to_typst(
            "---\ntitle: 'Hello'\nauthor: Matt\ndate: 2026\n---\n\nText",
            &mut |_| None,
        );
        assert_eq!(doc.title.as_deref(), Some("Hello"));
        assert_eq!(doc.author.as_deref(), Some("Matt"));
        assert_eq!(doc.date.as_deref(), Some("2026"));
        assert_eq!(doc.typst, "#text(\"Text\")\n\n");
        let mut calls = Vec::new();
        let image = markdown_to_typst("![a \"quote\"](a%20b.png)", &mut |url| {
            calls.push(url.to_owned());
            Some("resolved\\path".to_owned())
        });
        assert_eq!(calls, ["a b.png"]);
        assert_eq!(
            image.typst,
            "#md-image(\"resolved\\\\path\", alt: \"a \\\"quote\\\"\")\n\n"
        );
        let html = markdown_to_typst("a <b>bold <code>x#y</code></b>.", &mut |_| None);
        assert_eq!(
            html.typst,
            "#text(\"a \")#strong[#text(\"bold \")#raw(\"x#y\")]#text(\".\")\n\n"
        );
    }

    #[test]
    fn leading_rule_is_not_front_matter() {
        let doc = markdown_to_typst(
            "---\n# Title\n\nSome text here\n\n---\n\nAfter",
            &mut |_| None,
        );
        assert!(doc.typst.contains("Title") && doc.typst.contains("Some text here"));
        assert_eq!(doc.title, None);
        let doc = markdown_to_typst("---\n---\nBody", &mut |_| None);
        assert!(doc.typst.contains("Body"));
        let doc = markdown_to_typst("---\ntitle: T\ntags:\n  - a\n  - b\n---\nBody", &mut |_| {
            None
        });
        assert_eq!(doc.title.as_deref(), Some("T"));
        assert_eq!(doc.typst, "#text(\"Body\")\n\n");
    }

    #[test]
    fn markup_inside_html_code_compiles() {
        for input in [
            "<code>*a* `b` \"c\" [d](https://e.f) ![g](h.png)</code>",
            "<kbd>**Ctrl**</kbd> + <kbd>~~x~~</kbd>",
            "<code>a  \nb[^1]</code>\n\n[^1]: note \"q\"",
            "<code>unclosed *em*",
        ] {
            compile(input);
        }
    }

    #[test]
    fn exact_inline_and_block_markup() {
        let convert = |input| markdown_to_typst(input, &mut |_| None).typst;
        assert_eq!(convert("*x*"), "#emph[#text(\"x\")]\n\n");
        assert_eq!(convert("**x**"), "#strong[#text(\"x\")]\n\n");
        assert_eq!(convert("~~x~~"), "#strike[#text(\"x\")]\n\n");
        assert_eq!(convert("`x`"), "#raw(\"x\")\n\n");
        assert_eq!(
            convert("a  \nb"),
            "#text(\"a\")#linebreak()#text(\"b\")\n\n"
        );
        assert_eq!(convert("---"), "#md-rule()\n\n");
        assert_eq!(
            convert("[x](https://example.com)"),
            "#link(\"https://example.com\")[#text(\"x\")]\n\n"
        );
        assert_eq!(convert("[x](other.md)"), "#text(\"x\")\n\n");
        assert_eq!(
            convert("> x"),
            "#quote(block: true)[\n#text(\"x\")\n\n]\n\n"
        );
        assert_eq!(convert("- x"), "#list([\n#text(\"x\")], )\n\n");
        assert_eq!(convert("3. x"), "#enum(start: 3, [\n#text(\"x\")], )\n\n");
        assert_eq!(
            convert("![x](x.png)"),
            "#md-missing-image(\"x\", \"x.png\")\n\n"
        );
    }

    #[test]
    fn compile_kitchen_sink() {
        compile(include_str!("../tests/fixtures/convert/kitchen-sink.md"));
    }

    #[test]
    fn compile_adversarial() {
        let cases = [
            "",
            "---\ntitle: Empty\n---\n",
            "[unbalanced\n\n```\ncode",
            "[link](#fragment) [file](other.md)",
            "a ```code` x",
            "<b>bold <i>italic</i></b>",
            "<div>unknown <b>bold</b> text</div>",
            "> quote\n> > nested",
            "- one\n  - two\n    - three",
            "| A | B |\n| --- | --- |\n| `a|b` | x\\|y |",
            "18446744073709551615. huge number",
            "[empty](http://) [space](<https://a b>)",
            "[punct](https://example.com/a%20b?q=\")",
        ];
        for case in cases {
            compile(case);
        }
        for byte in 33u8..=126 {
            let c = byte as char;
            for text in [
                c.to_string(),
                c.to_string().repeat(2),
                format!("{c} start\nnext"),
            ] {
                compile(&text);
            }
        }
        let mut quotes = String::new();
        for depth in 1..=32 {
            quotes.push_str(&"> ".repeat(depth));
            quotes.push_str("nested\n");
        }
        compile(&quotes);
        let mut lists = String::new();
        for depth in 0..32 {
            lists.push_str(&"  ".repeat(depth));
            lists.push_str("- nested\n");
        }
        compile(&lists);
    }

    #[test]
    fn large_input_fast() {
        let input = "Lorem ipsum dolor sit amet.\n".repeat(80_000);
        let start = Instant::now();
        let doc = markdown_to_typst(&input, &mut |_| None);
        assert!(!doc.typst.is_empty());
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "{:?}",
            start.elapsed()
        );
    }
}
