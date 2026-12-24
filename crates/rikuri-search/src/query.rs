//! What is searched for, and how text is cut into words.
//!
//! FTS5's own tokenizer takes an unbroken run of Chinese, Japanese or Korean
//! as one word, so nothing inside a sentence would be found. Each such
//! character is therefore set apart by spaces, in the index and in the query,
//! where a run becomes a phrase.

use crate::SearchError;

/// Longest query, in characters.
pub const MAX_QUERY_CHARS: usize = 200;

/// A query: words that must all be there, in any order, and phrases in
/// `"quotes"` whose words must be next to each other. It has no other
/// syntax; everything typed is looked for, never interpreted.
pub struct Query {
    /// The same in FTS5's language, as nothing but quoted strings.
    pub(crate) fts: String,
}

impl Query {
    pub fn parse(text: &str) -> Result<Query, SearchError> {
        if text.chars().count() > MAX_QUERY_CHARS {
            return Err(SearchError::Invalid(format!(
                "a query has at most {MAX_QUERY_CHARS} characters"
            )));
        }
        let mut parts: Vec<String> = Vec::new();
        for (i, piece) in text.split(['"', '\u{201c}', '\u{201d}']).enumerate() {
            // every second piece is between quotes; an open quote reaches to the end
            if i % 2 == 1 {
                parts.push(spaced(piece));
            } else {
                parts.extend(piece.split_whitespace().map(spaced));
            }
        }
        parts.retain(|p| p.chars().any(char::is_alphanumeric));
        if parts.is_empty() {
            return Err(SearchError::Invalid(
                "a query needs at least one letter or digit".into(),
            ));
        }
        let quoted: Vec<String> = parts.iter().map(|p| format!("\"{p}\"")).collect();
        Ok(Query {
            fts: quoted.join(" "),
        })
    }
}

/// Whether `c` is written without spaces between words. Combining sound
/// marks (U+3099, U+309A) belong to the character before them.
fn stands_alone(c: char) -> bool {
    matches!(c,
        '\u{3005}'..='\u{3007}'
        | '\u{3041}'..='\u{3096}'
        | '\u{309d}'..='\u{30ff}'
        | '\u{31f0}'..='\u{31ff}'
        | '\u{3400}'..='\u{4dbf}'
        | '\u{4e00}'..='\u{9fff}'
        | '\u{ac00}'..='\u{d7a3}'
        | '\u{f900}'..='\u{faff}'
        | '\u{ff66}'..='\u{ff9d}'
        | '\u{20000}'..='\u{3ffff}')
}

/// `text` as the index sees it. NUL ends a string for part of FTS5, so it
/// becomes a space of the same length.
pub(crate) fn spaced(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\0' => out.push(' '),
            c if stands_alone(c) => out.extend([' ', c, ' ']),
            c => out.push(c),
        }
    }
    out
}

/// The characters of `text` that `from..to`, bytes of `spaced(text)`, came
/// from: the first, and the one after the last.
pub(crate) fn unspaced(text: &str, from: usize, to: usize) -> (usize, usize) {
    let (mut at, mut start, mut end) = (0, None, 0);
    for (i, c) in text.chars().enumerate() {
        let pad = usize::from(stands_alone(c));
        at += pad;
        if at >= to {
            break;
        }
        if at >= from {
            start.get_or_insert(i);
            end = i + 1;
        }
        at += c.len_utf8() + pad;
    }
    (start.unwrap_or(end), end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fts(text: &str) -> String {
        Query::parse(text).map_or_else(|e| e.to_string(), |q| q.fts)
    }

    #[test]
    fn a_query_is_only_quoted_strings() {
        for (typed, expected) in [
            ("blue suitcase", r#""blue" "suitcase""#),
            (r#"piano "blue suitcase""#, r#""piano" "blue suitcase""#),
            ("\u{201c}blue suitcase\u{201d}", r#""blue suitcase""#),
            (r#"an "open quote"#, r#""an" "open quote""#),
            ("a OR b* NOT (c)", r#""a" "OR" "b*" "NOT" "(c)""#),
            ("text:secret ^x + - y", r#""text:secret" "^x" "y""#),
            ("x\0y", r#""x y""#),
            ("東京 cat", r#"" 東  京 " "cat""#),
        ] {
            assert_eq!(fts(typed), expected, "{typed:?}");
        }
    }

    #[test]
    fn a_query_with_nothing_to_find_or_too_long_is_refused() {
        for typed in ["", "  ", "\"\"", "!? -- \u{1f512}"] {
            assert!(fts(typed).contains("at least one letter"), "{typed:?}");
        }
        assert!(Query::parse(&"é".repeat(MAX_QUERY_CHARS)).is_ok());
        assert!(fts(&"é".repeat(MAX_QUERY_CHARS + 1)).contains("at most 200"));
    }

    #[test]
    fn a_place_in_the_spaced_text_is_found_in_the_original() {
        let text = "ab東京c\0é";
        let wide = spaced(text);
        assert_eq!(wide, "ab 東  京 c é");
        for (part, expected) in [
            ("ab", (0, 2)),
            ("東  京", (2, 4)),
            ("京 c", (3, 5)),
            ("é", (6, 7)),
            (wide.as_str(), (0, 7)),
        ] {
            let from = wide.find(part).unwrap();
            assert_eq!(unspaced(text, from, from + part.len()), expected, "{part}");
        }
    }
}
