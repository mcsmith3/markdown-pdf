# markdown-pdf: a rhun extension that exports a Markdown file to PDF

rhun (https://rhun.app) is a small code editor. Its extensions are sandboxed native programs that
talk to it over stdin/stdout (a line protocol). This repository is `mcsmith3/markdown-pdf`, made
from rhun's Rust template. Read `AGENTS.md` first; the protocol skill is in
`.agents/skills/rhun-extension/` (SKILL.md + reference/*.md).

## Design (decided; do not revisit)

Self-contained: no pandoc, LaTeX or browser. One Rust binary:

    Markdown --[src/convert.rs: pulldown-cmark]--> Typst markup
             --[src/pdf.rs: typst + typst-pdf as libraries, embedded fonts]--> PDF bytes

`src/render.rs` joins them (`render(markdown, base_dir, &Options) -> Result<Vec<u8>, String>`),
`src/options.rs` holds `Options`/`Paper`, `src/lib.rs` declares the modules, `src/main.rs` is the
rhun extension. `src/convert.rs` and `src/pdf.rs` are STUBS with the final signatures; three
workers run in parallel, each in its own git worktree, each owning different files:

| Worker | Owns | Must not touch |
| --- | --- | --- |
| convert | `src/convert.rs`, `src/convert/**`, `tests/fixtures/convert/**` | everything else |
| pdf | `src/pdf.rs`, `src/pdf/**`, `src/fonts/**`, `examples/**`, `tests/fixtures/pdf/**` | everything else |
| shell | `src/main.rs`, `extension.ini`, `tests/*` (not `tests/fixtures`), `README.md`, `AGENTS.md`, `CLAUDE.md`, `.github/**`, `icon.png` | everything else |

Frozen for all: `src/lib.rs`, `src/options.rs`, `src/render.rs`, `Cargo.toml`, `Cargo.lock`, and
every public signature in the stubs. If you truly need a change there (a signature, a new
dependency), do not make it: say exactly what and why in your report and work around it meanwhile.

## The contract between convert and pdf

`convert` emits a document BODY in Typst markup. `pdf` prepends its preamble and compiles.
The body may use Typst's standard library and exactly these helpers, which the preamble defines:

| Helper | Meaning |
| --- | --- |
| `#md-image("PATH", alt: "ALT")` | an image. PATH is the string `resolve_image(url)` returned, passed through verbatim as a Typst string literal. Block-level when alone in a paragraph, inline otherwise: the helper must work in both places (it must not force a block) |
| `#md-missing-image("ALT", "URL")` | an image that could not be embedded; pdf shows the alt text as a muted placeholder |
| `#md-checkbox(true)` / `#md-checkbox(false)` | a task list item's box, inline at the start of the item |
| `#md-rule()` | a thematic break (`---`) |

Standard elements convert uses, so pdf styles them with set/show rules: headings `=` to `======`
(levels 1 to 6), `*strong*`/`#strong[]`, `_emph_`/`#emph[]`, `#strike[]`, `#link("url")[..]`,
inline raw and block raw with a language (```` ```rust ````), `#quote(block: true)[..]`, bullet
lists, numbered lists (`#enum(start: N, ..)` or `+`), `#table(columns: N, align: (..),
table.header(..), ..)`, `#footnote[..]`, `#linebreak()`/`\`, `#sub[]`, `#super[]`, `#highlight[]`,
`$..$` is NOT used (math, if any, is shown as raw text). Nothing else needs agreeing; if convert
needs a new helper it cannot have one: use standard elements.

## Rules

- This is a git worktree and its git metadata is outside your sandbox: do not run `git add`,
  `git commit`, `git stash`, `git checkout` or anything that writes git state. Just edit files.
  The integrator (Claude, in the main checkout) commits and merges.
- No network: every crate is already in `~/.cargo`; use `cargo --offline` if cargo tries to
  reach the registry. Do not add dependencies. To learn an API, read the crate's source under
  `~/.cargo/registry/src/*/` (typst 0.15.1, typst-pdf, typst-kit, typst-library, pulldown-cmark
  0.13, and rhun-ext under `~/.cargo/git/checkouts/`) instead of guessing from memory: these
  versions are newer than what you remember.
- A debug build is already in `target/`. Use debug builds and `cargo test` while working; the
  release profile (LTO) takes minutes.
- Before you finish: `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test`
  must pass for the files you own.
- Never write to stdout from library code (it is the protocol pipe in the extension).
- When done, write `.briefs/REPORT-<worker>.md`: what you built, what you verified and how (with
  the commands and their results), what you did not verify, and anything the other workers or the
  integrator must know. Report failures plainly. Then stop.
