# Working on this rhun extension

This repository is an extension for the rhun editor, written in Rust on the `rhun-ext` crate.
rhun starts the program and talks to it over standard input and output with a line protocol;
there is no in-process API. These are the instructions for a coding agent working here.

## Read first
- The protocol, written for agents:
  https://raw.githubusercontent.com/rhun-editor/extension-protocol/main/v1/v1.md: sections 1-3
  always, then the section of each thing you touch (2 manifest, 5 permissions, 6 documents and
  edits, 7 limits, 8 messages, 10 testing, 11 releases, 12 views, completion, signature help, definition, references, symbols, code
  actions, rename, format).
- The SDK reference and recipes: `.claude/skills/rhun-extension/reference/rust.md` (the same
  skill is in `.agents/skills/rhun-extension` for Codex, and in the `rhun` plugin of
  rhun-editor/skills).

## Layout
| Path | What |
| --- | --- |
| `extension.ini` | command, key, menu, setting, subscription and permission declarations |
| `src/main.rs` | rhun handler, prompts, export jobs and atomic file output |
| `src/lib.rs`, `src/options.rs`, `src/render.rs` | renderer API and options |
| `src/convert.rs`, `src/convert/` | Markdown to Typst conversion |
| `src/pdf.rs`, `src/pdf/`, `src/fonts/` | Typst compilation and embedded fonts |
| `tests/run.sh`, `tests/basic.txt`, `tests/basic.expected` | isolated headless rhun test |
| `tests/check.sh`, `tests/layout.sh` | conformance checker and release package layout |
| `.github/workflows/ci.yml`, `release.yml` | CI and tagged releases |

## Loop
1. `cargo clippy --all-targets -- -D warnings && cargo test`
2. `sh tests/run.sh [RHUN]` (rhun on `PATH` or `~/.local/bin/rhun`; install it from
   https://rhun.app). Update `tests/basic.txt` and `tests/basic.expected` with every behavior
   you add: a command's effect shows in `print-doc`, `print-toast`, `print-marks`,
   `print-views`, `print-complete`, `print-palette` (section 10 lists them).
3. `sh tests/check.sh`: every line must be `ok`.
4. For anything drawn (a view, a chart): add `shot PATH` to a script and look at the picture.

## Rules
- Never write to standard output (`println!`): it is the protocol's pipe. Use `eprintln!` for
  logs; rhun keeps them in the extension's state folder.
- Positions are 1-based lines and 1-based **byte** columns. Ranges are half-open.
- An edit names the version it was made for; `stale` means the user typed meanwhile: fetch the
  text again and retry once, never loop.
- Commands in `extension.ini` and in `invoke` must match (the palette shows the manifest's); a
  `[keys]`, `[menu.*]` or `[status]` entry names a command by its local name.
- Ask only for the permissions you use (`[needs]`): the install dialog lists them in plain words.
- Keep messages few: do not answer every keystroke with a request; redraw a view only when what
  it shows changed.
- Tests never touch the user's rhun: every run gets its own `HOME`, `XDG_CONFIG_HOME` and
  `XDG_STATE_HOME` (tests/run.sh does this). Never kill processes by name.
- Releasing: the same version in `extension.ini` and `Cargo.toml`, commit, tag `vVERSION`.
