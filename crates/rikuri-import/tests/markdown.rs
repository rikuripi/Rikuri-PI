//! S01.05: what the Markdown importer makes of a folder of notes, and what
//! it refuses.

use rikuri_domain::MAX_TITLE_CHARS;
use rikuri_import::ImportErrorCode::{Malformed, NotRecognized};
use rikuri_import::*;
use rikuri_testkit::markdown::VAULT;

fn file<'a>(path: &'a str, bytes: &'a [u8]) -> SnapshotFile<'a> {
    SnapshotFile { path, bytes }
}

#[test]
fn a_note_is_kept_as_it_is_and_known_by_its_path() {
    let files: Vec<_> = VAULT.iter().map(|(p, t)| file(p, t.as_bytes())).collect();
    let checked = read(&Markdown, &files).unwrap();
    assert_eq!(checked.candidates().len(), VAULT.len());
    for (note, (path, text)) in checked.candidates().iter().zip(VAULT) {
        assert_eq!(note.external_id, *path);
        assert_eq!(note.original, text.as_bytes(), "{path}");
        assert_eq!(note.body, Body::Note);
    }
    let titles: Vec<_> = checked
        .candidates()
        .iter()
        .map(|c| c.title.as_deref().unwrap())
        .collect();
    let expected = [
        "Home/Plans/Garden",
        "Home/Empty",
        "Home/Windows",
        "Home/日本語/計画 🌱",
    ];
    assert_eq!(titles, expected);
    assert_eq!(checked.left_out(), LeftOut::default());
}

#[test]
fn of_a_long_path_the_title_has_the_end() {
    let title = |path: &str| {
        let checked = read(&Markdown, &[file(path, b"")]).unwrap().candidates()[0].clone();
        assert_eq!(checked.external_id, path);
        checked.title.unwrap().into_owned()
    };
    let name = "é".repeat(MAX_TITLE_CHARS - 2);
    assert_eq!(title(&format!("V/{name}.md")), format!("V/{name}"));
    assert_eq!(title(&format!("VW/{name}.md")), format!("W/{name}"));
}

/// T01.04: one that cannot be read refuses all, and says which it is.
#[test]
fn what_is_not_a_note_is_refused_with_its_place() {
    let cut = &"計画".as_bytes()[..4];
    for (path, bytes, code) in [
        ("Home/b.md", cut, Malformed),
        ("Home/b.md", b"\xff\xfeP\0", Malformed),
        ("Home/b.png", b"", NotRecognized),
        ("Home/board.canvas", b"{}", NotRecognized),
        ("b.md", b"", NotRecognized),
    ] {
        let e = read(&Markdown, &[file("Home/a.md", b"a"), file(path, bytes)]).unwrap_err();
        assert_eq!((e.code, e.item), (code, Some(1)), "{path}");
    }
    assert_eq!(read(&Markdown, &[]).unwrap_err().code, NotRecognized);
}

/// ADR 0022 §4: a page Rikuri generated is not a note, also after an editor
/// wrote its properties anew. What only speaks of one is, and so is a page
/// whose owner took the mark out.
#[test]
fn a_generated_page_is_refused_and_a_note_about_one_is_not() {
    let page = "---\nid: source_1\ngenerator: rikuri-projection/3\n---\n\n# Tea\n";
    let code = |text: &str| {
        let files = [file("Home/a.md", b"a"), file("Home/b.md", text.as_bytes())];
        match read(&Markdown, &files) {
            Ok(_) => None,
            Err(e) => Some((e.code, e.item)),
        }
    };
    for text in [
        page.to_owned(),
        page.replace("/3", "/12"),
        page.replace('\n', "\r\n"),
        format!("\u{feff}{page}"),
        page.replace("rikuri-projection/3", "\"rikuri-projection/3\""),
        page.replace("rikuri-projection/3", "'rikuri-projection/3'"),
        page.replace("generator: ", "generator:   "),
        page.replace("id: source_1\n", "tags:\n  - tea\n"),
        page.replace("---\n\n", "---  \n\n"),
        page.replace("# Tea", "# Tea\n\nMine: oolong."),
    ] {
        assert_eq!(code(&text), Some((NotRecognized, Some(1))), "{text:?}");
    }
    for text in [
        page.replace("generator: rikuri-projection/3\n", ""),
        page.replace("rikuri-projection/3", "pandoc"),
        page.replace("rikuri-projection/3", "my-rikuri-projection/3"),
        page.replace("generator:", "made with:"),
        page.replace("generator:", "  generator:"),
        format!("My page says:\n\n{page}"),
        format!("---\ntitle: Pages\n---\n\n{page}"),
        format!("---\ntitle: Pages\n---\n\n    {page}"),
        "---\n\ngenerator: rikuri-projection/3 is what it says\n".to_owned(),
        "generator: rikuri-projection/3\n".to_owned(),
    ] {
        assert_eq!(code(&text), None, "{text:?}");
    }
}
