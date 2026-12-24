//! A made-up Obsidian vault called "Home" (S01.05): each note's path and
//! text. No real note is here.

/// Frontmatter, every kind of link, and what only looks like one.
const GARDEN: &str = "---
title: The garden
aliases: [Yard, 庭]
tags:
  - plans/spring
created: 2026-03-01
---
# Garden

See [[Windows]], [[日本語/計画 🌱|the plan]], [[Windows#Old|there]] and [[Windows^b1]].
![[beds.png|300]] and [a page](https://example.com/a_(b)?q=1#x), #plans/spring

```md
[[Not a link]]
```
- [ ] dig ^b2
";

/// Chinese, Japanese (also with a mark written as a character of its own),
/// Korean, Arabic, and an emoji of several characters.
const PLAN: &str = "---\n別名: 計画\n---\n# 計画\n\n中文筆記。日本語のメモ、か\u{3099}。\
한국어 메모. ملاحظة. 👩\u{200d}🌾 [[Plans/Garden|庭]]\n";

/// From another system: a byte order mark, its line ends, and none at the end.
const WINDOWS: &str = "\u{feff}# Windows\r\n\r\n## Old\r\ntwo spaces  \r\n\ttab ^b1";

/// The vault. The first note is the one that [`LATER`] changes.
pub const VAULT: &[(&str, &str)] = &[
    ("Home/Plans/Garden.md", GARDEN),
    ("Home/Empty.md", ""),
    ("Home/Windows.md", WINDOWS),
    ("Home/日本語/計画 🌱.md", PLAN),
];

/// [`VAULT`] later: the first note has other words, and there is a new one.
pub const LATER: &[(&str, &str)] = &[
    ("Home/Plans/Garden.md", "Sold the garden. [[Windows]]\n"),
    ("Home/Empty.md", ""),
    ("Home/New.markdown", "new"),
    ("Home/Windows.md", WINDOWS),
    ("Home/日本語/計画 🌱.md", PLAN),
];
