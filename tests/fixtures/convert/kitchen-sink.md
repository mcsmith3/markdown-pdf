---
title: "Markdown to PDF"
author: 'Matthew Smith'
date: 2026-12-10
---

# Heading one
Heading two
-----------

## Emphasis and links

Plain *emphasis*, **strong**, ~~deleted~~, `inline code`, $x^2$.
An [external link](https://example.com/a?q=x), [relative](other.md), [fragment](#heading-one),
<https://example.org>, and a reference [link][ref].

[ref]: https://example.com/reference

One soft
break and one hard  
break. <br> Also <sub>subscript</sub>, <sup>superscript</sup>, <mark>highlight</mark>,
<b>bold</b>, <i>italic</i>, <del>deleted</del>, <code>code</code>, <kbd>key</kbd>.

> A quote
> > A nested quote with **strong**.

- First
- [x] Checked
- [ ] Unchecked
  - Nested

3. Third
4. Fourth

| Left | Middle | Right |
| :--- | :----: | ----: |
| a\|b | `x|y` | **bold** |

![Image alt](missing%20picture.png)

```rust extra
fn main() {
    println!("backticks: ```");
}
```

    indented block

$$x + y$$

Text with a footnote[^note] and a missing reference[^absent].

[^note]: Footnote with *emphasis*.

---

<div>Unknown tags keep their text.</div>
<!-- This vanishes. -->
