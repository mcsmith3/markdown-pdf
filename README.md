# Markdown PDF

A rhun extension that exports Markdown to PDF. It converts Markdown to Typst markup and builds the PDF in the extension; no browser, Pandoc, or LaTeX installation is needed.

## Export

Open a Markdown file and run **Markdown: Export to PDF** from the command palette or press `Ctrl+Alt+P`. The command also appears in the editor context menu, tab menu, and file row menu in the explorer. **Markdown: Export to PDF As…** prompts for an output path. A relative path is resolved from the Markdown file's folder, and `.pdf` is added unless the path already ends in it, so the Markdown source is never replaced.

The default output is beside the source file: `notes.md` becomes `notes.pdf`. Existing PDFs are replaced atomically. Open documents export their current text, including edits that have not been saved. An explorer file can be exported without opening it. Supported source extensions are `.md`, `.markdown`, `.mdown`, and `.mkd`; an untitled document with the Markdown language can also be exported.

The extension may write only inside rhun's current project. If the source is outside the project, there is no project, or a project write fails, it saves under the extension's state folder at `$RHUN_STATE/exports/NAME.pdf`. Untitled documents use `Untitled.pdf` there. The completion message shows the destination folder. An Export As path outside the project also uses the state folder with the requested file name.

## Settings

Change these on the extension's page in rhun:

| Setting | Default | Values |
| --- | --- | --- |
| Paper | A4 | A4, Letter, Legal, A5 |
| Margin | 20 mm | 5–50 mm |
| Font size | 11 pt | 8–16 pt |
| Font family | built-in | A font name; empty uses Source Sans 3 |
| Table of contents | off | on or off |
| Page numbers | on | on or off |

## Markdown and fonts

The renderer supports CommonMark text and structure, GitHub Flavored Markdown tables, task lists and strikethrough, footnotes, front matter title, author and date, and local images. Relative image paths are resolved from the source file's folder. Remote images are not fetched. An untitled document has no folder for relative images.

PDFs are built with [Typst](https://typst.app/). Source Sans 3 is embedded in the extension binary; its [SIL Open Font License](src/fonts/LICENSE-SourceSans3.md) is copied into release packages as `LICENSE-SourceSans3.md`. A configured system font may be used when available; if it is unavailable, the built-in font is used.

## Development

The extension uses the [rhun extension protocol](https://rhun.app/extensions/v1/) and the `rhun-ext` Rust crate. Run `cargo test`, `cargo clippy --all-targets -- -D warnings`, and `sh tests/run.sh` to test it. [AGENTS.md](AGENTS.md) describes the repository layout and release loop.
