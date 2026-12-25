//! Text for a generated page. What a record says is somebody's words, never
//! markup: every character that could start a link, an embed, HTML, a
//! property, a tag or a plugin's syntax is escaped.

use rikuri_domain::Timestamp;

/// Longest readable part of a file name, in characters and in bytes (a name
/// may have 255 bytes, and an ID follows).
const NAME_CHARS: usize = 80;
const NAME_BYTES: usize = 160;

/// `text` as one line that Markdown shows as it is.
pub(crate) fn inline(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            c if is_line_break(c) || c == '\t' => out.push(' '),
            // CommonMark: a backslash makes any ASCII punctuation literal
            c if "\\`*_[]{}<>#$%&|~=^!".contains(c) => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out
}

/// `text` as a quotation, line by line.
pub(crate) fn quote(text: &str) -> String {
    let lines: Vec<&str> = text.split(is_line_break).map(str::trim).collect();
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        let next = lines.get(i + 1).is_some_and(|n| !n.is_empty());
        out.push('>');
        if !line.is_empty() {
            out.push(' ');
            out.push_str(&start_of_line(&inline(line)));
            if next {
                out.push('\\'); // a line break
            }
        }
        out.push('\n');
    }
    out
}

/// What makes a list or a rule only at the start of a line.
fn start_of_line(line: &str) -> String {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    match line.as_bytes().get(digits) {
        Some(b'-' | b'+') if digits == 0 => format!("\\{line}"),
        Some(b'.' | b')') if digits > 0 => format!("{}\\{}", &line[..digits], &line[digits..]),
        _ => line.to_owned(),
    }
}

/// `text` as a property's value: a JSON string is a YAML one too.
pub(crate) fn property(text: &str) -> String {
    let quoted = serde_json::Value::from(text).to_string();
    // line breaks for YAML, though not for JSON
    quoted
        .replace('\u{85}', "\\u0085")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// A link to the page at `path`, from a page in a folder beside it or, with
/// `up` empty, from the top.
pub(crate) fn link(label: &str, up: &str, path: &str) -> String {
    let mut target = up.to_owned();
    for b in path.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'/' => {
                target.push(char::from(b));
            }
            b => target.push_str(&format!("%{b:02X}")),
        }
    }
    format!("[{}]({target})", inline(label))
}

/// The readable part of a file name: `text` without what a file system, a
/// link or a reader's eye could take for something else.
pub(crate) fn file_name(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().take(NAME_CHARS) {
        let c = match c {
            c if c.is_control() || is_invisible(c) => continue,
            c if "/\\:*?\"<>|#^[]%".contains(c) || c.is_whitespace() => ' ',
            c => c,
        };
        if out.len() + c.len_utf8() > NAME_BYTES {
            break;
        }
        if c != ' ' || !out.ends_with(' ') {
            out.push(c);
        }
    }
    // hidden names are not pages
    let name = out.trim_matches([' ', '.']);
    match name {
        "" => "Untitled".into(),
        name => name.into(),
    }
}

/// The beginning of a text, as its name.
pub(crate) fn excerpt(text: &str) -> String {
    const CHARS: usize = 80;
    let line = text.split(is_line_break).map(str::trim);
    let line = line.into_iter().find(|l| !l.is_empty()).unwrap_or_default();
    match line.char_indices().nth(CHARS) {
        Some((end, _)) => format!("{}…", line[..end].trim_end()),
        None if line.len() < text.trim().len() => format!("{line}…"),
        None => line.to_owned(),
    }
}

/// `2026-12-25T01:02:03Z`.
pub(crate) fn time(t: Timestamp) -> String {
    const DAY: i64 = 24 * 60 * 60;
    let seconds = t.millis().div_euclid(1000);
    let (days, rest) = (seconds.div_euclid(DAY), seconds.rem_euclid(DAY));
    // days since 0000-03-01, in eras of 400 years: the leap day comes last
    let days = days + 719_468;
    let (era, day) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let (month, next) = if month < 10 {
        (month + 3, 0)
    } else {
        (month - 9, 1)
    };
    let year = year + era * 400 + next;
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    )
}

fn is_line_break(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// Characters that show nothing, or turn around the text after them.
fn is_invisible(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_starts_a_list_is_escaped() {
        for (text, quoted) in [
            ("5-3", "> 5-3\n"),
            (".5 g", "> .5 g\n"),
            (") so", "> ) so\n"),
            ("5. five", "> 5\\. five\n"),
            ("5) five", "> 5\\) five\n"),
            ("- one", "> \\- one\n"),
        ] {
            assert_eq!(quote(text), quoted);
        }
    }

    #[test]
    fn a_file_name_uses_all_the_bytes_it_may() {
        let kana = "\u{304b}".repeat(60);
        // 53 of three bytes, and one of one: 160
        let full = format!("{}a", "\u{304b}".repeat(53));
        assert_eq!(file_name(&full), full);
        assert_eq!(file_name(&kana).len(), 159);
    }

    #[test]
    fn words_are_never_markup() {
        assert_eq!(
            inline("![[x]] <img> `=1` #tag $a$ %%b%% a::b\n---"),
            "\\!\\[\\[x\\]\\] \\<img\\> \\`\\=1\\` \\#tag \\$a\\$ \\%\\%b\\%\\% a::b ---"
        );
        assert_eq!(
            inline("a|b &amp; \\ {x} ~c~ ==d== e^f"),
            "a\\|b \\&amp; \\\\ \\{x\\} \\~c\\~ \\=\\=d\\=\\= e\\^f"
        );
        assert_eq!(inline("東京と 한국어 naïve"), "東京と 한국어 naïve");
    }

    #[test]
    fn a_quotation_keeps_its_lines_and_starts_nothing() {
        assert_eq!(
            quote("one\n- two\r\n\n1. three\n2) four\n+ five\n12 six\n    seven"),
            "> one\\\n> \\- two\n>\n>\n> 1\\. three\\\n> 2\\) four\\\n> \\+ five\\\n> 12 six\\\n> seven\n"
        );
    }

    #[test]
    fn a_property_is_one_quoted_line() {
        assert_eq!(property("a: \"b\"\n--- # c"), r#""a: \"b\"\n--- # c""#);
        assert_eq!(
            property("a\u{2028}b\u{2029}c\u{85}"),
            r#""a\u2028b\u2029c\u0085""#
        );
        assert_eq!(property("東京"), "\"東京\"");
    }

    #[test]
    fn a_link_escapes_its_label_and_its_target() {
        assert_eq!(
            link("a](x)", "../", "concepts/a (b) é.md"),
            "[a\\](x)](../concepts/a%20%28b%29%20%C3%A9.md)"
        );
    }

    #[test]
    fn a_file_name_is_safe_anywhere() {
        assert_eq!(file_name("../../etc: a|b\\c"), "etc a b c");
        assert_eq!(file_name(" .hidden. "), "hidden");
        assert_eq!(file_name("a\u{202e}b\u{200b}c\u{7}\td"), "abcd");
        assert_eq!(file_name("?*"), "Untitled");
        assert_eq!(file_name(&"x".repeat(200)).len(), 80);
        assert_eq!(file_name(&"東".repeat(80)).len(), 159);
        assert_eq!(file_name("東京 タワー"), "東京 タワー");
    }

    #[test]
    fn an_excerpt_says_that_there_is_more() {
        assert_eq!(excerpt("  one  "), "one");
        assert_eq!(excerpt("\n one \ntwo"), "one…");
        assert_eq!(excerpt(&"東".repeat(80)), "東".repeat(80));
        assert_eq!(excerpt(&"東".repeat(81)), format!("{}…", "東".repeat(80)));
    }

    #[test]
    fn times_are_the_calendars() {
        for (ms, shown) in [
            (0, "1970-01-01T00:00:00Z"),
            (-1, "1969-12-31T23:59:59Z"),
            (951_782_400_000, "2000-02-29T00:00:00Z"),
            (951_868_799_999, "2000-02-29T23:59:59Z"),
            (951_868_800_000, "2000-03-01T00:00:00Z"),
            (1_798_160_523_456, "2026-12-25T01:02:03Z"),
            (-2_203_891_200_000, "1900-03-01T00:00:00Z"),
            (-62_167_219_200_000, "0000-01-01T00:00:00Z"),
        ] {
            assert_eq!(time(Timestamp(ms)), shown);
        }
        time(Timestamp(i64::MAX));
        time(Timestamp(i64::MIN));
    }
}
