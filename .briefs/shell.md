# Worker: shell (the rhun extension around `render`)

Read `.briefs/COMMON.md` first, then `AGENTS.md`, `.agents/skills/rhun-extension/SKILL.md` and
its `reference/` pages `manifest.md`, `contributions.md`, `ui.md`, `rust.md`, `testing.md`,
`distribution.md`. You own `src/main.rs`, `extension.ini`, `tests/*` (not `tests/fixtures`),
`README.md`, `AGENTS.md`, `CLAUDE.md`, `.github/**`, `icon.png`.

`src/main.rs` and `extension.ini` are still the template's hello-world (say/upper/greet, a status
item, `[language.Shell]`): replace all of it. Call `markdown_pdf::render(markdown, base_dir,
&Options)`; in your worktree it is a stub that returns fake bytes starting with `%PDF-`, which is
enough for everything you build. The real renderer can take a second or more.

## Behaviour

- Title "Markdown PDF". Commands: `export` = "Markdown: Export to PDF" (pick a default key that
  `print-keys` shows as free of built-in conflicts, e.g. ctrl+alt+p) and `export_as` =
  "Markdown: Export to PDF As…" (asks for the output path, prefilled if the API allows, relative
  paths against the source's folder, `.pdf` appended when missing).
- Where the command can be run from: the palette and the key (the active document); the
  editor's context menu, a tab's menu, and an explorer row's menu, each only for Markdown files
  (`.md .markdown .mdown .mkd`, by `when` clause); from the explorer the file may not be open.
  With `command-args` the menu target gives the path or document; use it.
- The Markdown text: for an open document, the editor's current text (`ext.text(doc)`, so
  unsaved changes are exported; say nothing special about that); for a file that is not open,
  read it from disk. A document that is not Markdown (by extension, or by language for an
  untitled one) gets a short refusal message, not an export. Untitled Markdown documents work:
  `base_dir` is `None`.
- Output: next to the source, same name with `.pdf` (`notes.md` -> `notes.pdf`), overwritten if
  it exists, written atomically (a temp file in the same folder, then rename). The extension is
  sandboxed: `[needs] project = write` lets it write inside the project only. When that write
  fails (a file outside the project, no project, an untitled document), fall back to
  `$RHUN_STATE/exports/NAME.pdf` and say that path in the message. Never write anywhere else.
- Permissions: `documents = read`, `project = write`; nothing else (no network, no home, no
  run). `on = command`. Subscribe only to what you need to map a document id to its path and
  language (`opened` for the Markdown patterns, and `*` only if untitled Markdown requires it:
  check the spec on what an untitled document matches).
- Settings (`[settings]`, mapped onto `Options`): `paper` (choice: a4 letter legal a5; default
  a4), `margin` (int 5-50, default 20, mm), `font_size` (int 8-16, default 11), `font` (string,
  empty = built-in), `toc` (bool, default no), `page_numbers` (bool, default yes).
- Rendering runs on a worker thread (`Ext` is `Clone + Send`), so the handler keeps reading. One
  export per source path at a time (a second request for the same file while one runs says so
  and does nothing); different files may run together. With `progress` agreed show
  "Exporting NAME.pdf…" in the status bar and end it on every path; with `notify` agreed finish
  with a card "Exported NAME.pdf" with the folder as its detail line, or an error card with
  render's message (first lines, within the limits); without those features fall back to
  `toast`. If the SDK offers a way to hold the process alive while busy (`idle`), you do not
  need it: do not set `idle = stop`.
- After a successful export there is no way to open a PDF from an extension (`open-url` is
  http(s) only, `open` is text files): do not try, and do not ask for `run = xdg-open`.
- No status item, no views, no `[language.*]`. Keep the manifest small.

## Tests

- Unit tests for the pure parts (output path, the export-as path rules, settings -> Options,
  the Markdown check, menu target parsing).
- `tests/basic.txt` / `tests/run.sh` / `tests/basic.expected`, headless against the real rhun
  (`rhun` is on PATH, 0.20.1): the manifest's commands, keys and menu rows (`print-keys`,
  `print-menu`, `print-contrib-problems` must be empty); export from the palette of an open
  `.md` (then `run.sh` checks `proj/NAME.pdf` exists and starts with `%PDF-`), from the editor
  menu, from the explorer on a file that is not open (if a headless control can open that menu),
  of a file outside the project (the fallback path under the state folder), of an untitled
  document, of a `.txt` (refused), with a changed setting; `print-notes`/`print-toast` for the
  messages. Remove the template's status-item click dance from `run.sh`. Keep every run in its
  own HOME/XDG dirs as the template does.
- rhun confines extensions with Landlock and user namespaces. If headless rhun or the extension
  cannot start inside your own sandbox, do not fight it and do not weaken the tests: write the
  tests carefully, say in the report that you could not run them, and the integrator will.
- `tests/check.sh` needs Go, which is not installed: leave the script, note it unrun.
- `.github/workflows`: keep the template's CI and release; only adjust what the new
  dependencies need (the build is heavy now; `src/fonts` is embedded, not shipped) and check
  `tests/layout.sh` ships nothing it should not.
- README.md for users: what it does, the commands and menus, settings, where the PDF goes
  (including the sandbox fallback), what Markdown is supported (CommonMark, GFM tables, task
  lists, strikethrough, footnotes, front matter title/author/date, local images; remote images
  are not fetched), built with Typst, fonts and their licenses. No marketing voice.
  Update AGENTS.md/CLAUDE.md's layout table to the real layout.
