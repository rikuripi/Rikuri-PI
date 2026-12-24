//! The notes of a folder, for `rikuri import` (ADR 0021 §7). The folder is
//! only read, and only its notes are: hidden files and folders are passed
//! over, as Obsidian does, and a symbolic link in it is not followed.

use std::io::Write;
use std::path::Path;

use rikuri_domain::note_path;

/// The notes under `folder`, sorted by path. A path begins with `name`, or
/// else with the folder's own name.
pub fn notes(folder: &Path, name: Option<&str>) -> Result<Vec<(String, Vec<u8>)>, String> {
    let cannot = |path: &Path, e: std::io::Error| format!("cannot read {}: {e}", path.display());
    // `.` and a link to the folder have its own name too
    let real = folder.canonicalize().map_err(|e| cannot(folder, e))?;
    let own = real.file_name().and_then(|n| n.to_str());
    let name = name
        .or(own)
        .ok_or("the folder has no name that is text: give one with --vault")?;
    if matches!(name, "" | "." | "..") || name.contains(['/', '\0']) {
        return Err("--vault takes one name, without /".into());
    }
    let mut found = vec![];
    let (mut others, mut links) = (0u64, 0u64);
    let mut waiting = vec![(real.clone(), name.to_owned())];
    while let Some((dir, inside)) = waiting.pop() {
        for entry in std::fs::read_dir(&dir).map_err(|e| cannot(&dir, e))? {
            let entry = entry.map_err(|e| cannot(&dir, e))?;
            let path = entry.path();
            // not the kind of what a link points at
            let kind = entry.file_type().map_err(|e| cannot(&path, e))?;
            let name = entry.file_name();
            if name.as_encoded_bytes().starts_with(b".") {
                continue;
            }
            if kind.is_symlink() {
                links += 1;
                continue;
            }
            let is_note = kind.is_file() && note_path(&name.to_string_lossy()).is_some();
            if !is_note && !kind.is_dir() {
                others += 1;
                continue;
            }
            let name = name
                .to_str()
                .ok_or_else(|| format!("the name of {} is not text", path.display()))?;
            let inside = format!("{inside}/{name}");
            if is_note {
                let bytes = crate::read_export(&path).map_err(|e| cannot(&path, e))?;
                found.push((inside, bytes));
            } else {
                waiting.push((path, inside));
            }
        }
    }
    if (others, links) != (0, 0) {
        let _ = writeln!(
            std::io::stderr(),
            "rikuri: not sent: files that are not notes: {others}, symbolic links: {links}"
        );
    }
    if found.is_empty() {
        return Err(format!(
            "of a folder only the notes are imported, and there is no note (.md) in {}",
            folder.display()
        ));
    }
    found.sort_unstable();
    Ok(found)
}
