# Worker: convert (Markdown -> Typst markup)

Read `.briefs/COMMON.md` first. You own `src/convert.rs` (and `src/convert/**` if you split it).

Implement `markdown_to_typst(markdown, resolve_image) -> Document` with pulldown-cmark 0.13
(already a dependency, default features off). Keep the public signatures and the `Document`
struct exactly as the stub has them.

## What to support

CommonMark plus GFM: headings 1-6 (ATX and setext), paragraphs, soft and hard breaks, emphasis,
strong, strikethrough, inline code, fenced and indented code blocks (the info string's first word
is the language; none means plain), block quotes (nested too), bullet and numbered lists (nested,
loose and tight, a numbered list's start number), task lists, tables with column alignment,
links (inline, reference, autolinks; a link to `#fragment` or a relative `.md` file is still
emitted as a link or, when Typst could not follow it, as plain text: never a compile error),
images, footnotes (a reference becomes `#footnote[..]` with the definition's content; a
reference without a definition is plain text), thematic breaks, YAML front matter (strip it from
the body; `title`, `author`, `date` go into `Document`, quotes removed; a hand-written parser for
those three top-level scalar keys is enough), inline and block HTML (never emitted raw:
`<br>` is a line break, `<sub>`, `<sup>`, `<kbd>`, `<mark>`, `<b>/<strong>`, `<i>/<em>`,
`<code>`, `<del>/<s>` map to the obvious elements when simply nested, comments vanish, anything
else loses its tags and keeps its text), math when written `$..$`/`$$..$$` is shown as inline or
block raw text (do not translate LaTeX). Smart punctuation off.

## The hard part: the output must ALWAYS compile

Any byte sequence in, valid Typst markup out. Text must be escaped for Typst markup mode: at
least `\ # $ * _ ` < > @ = - + / ~ [ ] ' "` in the positions where they are special (line-start
markers `= - + /`, term lists, `//` and `/* */` comments, `http://` autolink, `<label>`,
`@ref`, smart quotes, `~`, `--`/`---`/`...` shorthands). Prefer function-call forms
(`#strong[..]`, `#emph[..]`, `#link("..")[..]`, `#list(..)`/`#enum(..)` or carefully indented
`-`/`+` markers) wherever delimiter forms are ambiguous (intraword emphasis, adjacent markers).
String literals (`"..."`: URLs, paths, alt text) need `\` and `"` escaped and no raw newlines.
Raw blocks must use a fence longer than any backtick run inside them; inline code containing
backticks likewise (or `#raw("..")`). Content in `[..]` arguments must have balanced/escaped
brackets. Table cells may hold any inline content, `|` and newlines included.

## Verifying

- Unit tests per construct (exact expected markup for the simple ones).
- Compile tests: `src/pdf.rs` is a stub in your worktree, so build a small test-only harness
  (`#[cfg(test)]`, in a file you own) that compiles your output with the real `typst` crate:
  a minimal `World` using `typst-kit`'s embedded fonts and a four-line preamble defining the
  helpers of the contract. Assert zero errors for: a kitchen-sink fixture covering everything
  above (put it in `tests/fixtures/convert/kitchen-sink.md`; it becomes the project's sample),
  the CommonMark spec's nasty cases you can think of, and a pile of adversarial inputs
  (every ASCII punctuation character alone, doubled and at line start; unbalanced brackets and
  backticks; deeply nested lists and quotes; a table with pipes and code in cells; HTML soup;
  an empty document; only front matter; 2 MB of text finishing in well under a second).
- Report how many inputs you compiled and any construct you chose to degrade.

Keep it fast and allocation-light, one pass over pulldown-cmark's events. No panics: no
`unwrap` on anything the input controls.
