# Worker: pdf (Typst markup -> PDF bytes)

Read `.briefs/COMMON.md` first. You own `src/pdf.rs` (and `src/pdf/**`), `src/fonts/**` and
`examples/**`. Keep the public signatures exactly as the stub has them: `Assets::new`,
`Assets::resolve_image`, `compile`.

## Build

1. A `typst::World` for one in-memory main file (preamble + `doc.typst`), compiled with
   `typst::compile` and exported with `typst_pdf::pdf`. Read the 0.15.1 sources for the current
   API (`World`, `Library`, `LibraryExt`, `Source`, `FileId`/`VirtualPath`, `PdfOptions`,
   `typst-kit`'s font helpers): it changed from older versions. No packages (`@preview/..`), no
   network, no file access except the images `resolve_image` approved.
2. Fonts, loaded once per process (`OnceLock`), never an error:
   - the six Source Sans 3 files in `src/fonts/` via `include_bytes!` (the default body font);
   - typst-kit's embedded fonts (Libertinus Serif, New Computer Modern, DejaVu Sans Mono);
   - system fonts through typst-kit's `scan-fonts`, as fallbacks for scripts and emoji the
     embedded ones lack, and for `Options::font_family`. The extension runs in a kernel sandbox
     (Landlock) with `HOME` pointing at an empty state folder, so scanning may find nothing or
     hit unreadable folders: it must degrade silently and must not slow a first export by more
     than a few hundred ms (load lazily if typst-kit allows; measure it).
   `Options::font_family` empty or not found means Source Sans 3. Code is DejaVu Sans Mono.
3. `Assets`: `resolve_image(url)` accepts a path relative to `base_dir`, an absolute path or a
   `file://` URL (the caller has percent-decoded it); refuses `http:`, `https:`, `data:`,
   anything missing, unreadable, over 32 MB, or not PNG/JPEG/GIF/WebP/SVG (sniff the bytes, do
   not trust the extension). It hands out a virtual name (your choice, e.g. `/img/3.png`) that
   your World serves from memory or disk, so `..` and absolute paths work without widening
   Typst's root. `base_dir = None` (an untitled document) refuses relative paths.
4. The preamble, from `Options` and `Document`:
   - page: `opts.paper.typst_name()`, `opts.margin_mm` on all sides, footer "N / M" centred in
     small muted text when `opts.page_numbers`;
   - `#set document(title:, author:)` from the front matter; when `doc.title` is set, a title
     block at the top (title large, author and date under it, muted) ; `#outline()` titled
     "Contents" after it when `opts.toc`;
   - text: `opts.font_size_pt`, `lang: "en"`, justified off, comfortable leading and paragraph
     spacing (Markdown paragraphs are separated by space, not indented);
   - a clean, modern, GitHub-README-like look: headings in semibold with space above, level 1
     and 2 with a thin rule under them; links in blue; inline code on a light grey rounded
     background; code blocks in a light grey rounded box with padding, DejaVu Sans Mono about
     0.85em, syntax highlighted (Typst does it for known languages), long lines wrap, a block
     may break across pages; tables with a bold header row, thin light-grey rules, cell
     padding, full width only when wide, header repeated on page breaks; block quotes with a
     grey bar on the left and muted text; lists with sensible indent, nested markers; footnotes;
     images scaled down to the text width and never up, never taller than the page;
   - the four helpers of the contract (COMMON.md): `md-image`, `md-missing-image`,
     `md-checkbox`, `md-rule`. `md-image` must work inline and alone in a paragraph.
   - PDF bookmarks (outline) from headings come free with Typst headings: check they are there.
5. Errors: `compile` returns `Err` with Typst's diagnostics as plain text lines (message, and the
   line of the body when the span resolves). Warnings are ignored. No panics; the release
   profile is `panic = "abort"`, so anything that could panic on odd input matters.
6. `examples/md2pdf.rs`: `cargo run --example md2pdf -- IN.md [OUT.pdf] [--paper letter]
   [--toc] [--margin 20] [--size 11] [--font NAME] [--no-page-numbers]` calling
   `markdown_pdf::render`. In your worktree `convert` is still the stub (escaped text only), so
   test `compile` directly with hand-written bodies; the example becomes useful after the merge.

## Verifying

- Tests with a hand-written Typst body that uses everything in the contract's list (every
  standard element convert may emit, all four helpers, a PNG and an SVG you generate in the
  test, a missing image, a 60-row table, a 200-line code block, deep nesting, CJK and emoji
  text): `compile` is `Ok`, the bytes start with `%PDF-` and `pdftotext` (installed) finds the
  expected words. Each `Paper`, margins 5 and 50, sizes 8 and 16, toc on/off, page numbers
  on/off, a font family that does not exist. A body with a Typst error gives a readable `Err`.
- LOOK at the result: `pdftoppm -png -r 70 out.pdf page` and view the pages. Fix what looks
  wrong (overflowing tables or code, cramped spacing, missing glyph boxes, ugly title block).
  Iterate until it looks like something you would hand to a client.
- Time a compile of a ~10-page document in a debug and (once, at the end) a release build, and
  the first-call cost of font loading; put the numbers in the report.
- Thread safety: `compile` will be called from a worker thread; `Assets` is built and used on
  that same thread.
