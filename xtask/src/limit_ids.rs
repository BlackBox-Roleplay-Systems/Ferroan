// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `docs/limits/` holds one file per limit id: every id in
//! `catalog.rs` has a `docs/limits/<id>.md`, every file there holds a row
//! for its own id and no other, and each const must be named from a Rust
//! file outside `ferroan-diag` (D-Q790 moved the rows out of `LIMITS.md`,
//! which keeps the prose and points at the folder).

use std::fs;
use std::path::Path;

const SKIP: &[&str] = &[".git", "target", ".scratch"];

pub(crate) fn check(root: &Path) -> bool {
    let catalog = root.join("crates/ferroan-diag/src/catalog.rs");
    let dir = root.join("docs/limits");
    let consts = match fs::read_to_string(&catalog) {
        Ok(text) => parse_consts(&text),
        Err(error) => {
            eprintln!("limits: could not read {}: {error}", catalog.display());
            return false;
        }
    };
    let mut problems = Vec::new();
    let mut listed = Vec::new();
    let mut files = Vec::new();
    match fs::read_dir(&dir) {
        Ok(entries) => {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    problems.push(format!(
                        "docs/limits holds the directory {}; limit entries are files",
                        path.display()
                    ));
                } else if path.extension().is_some_and(|ext| ext == "md") {
                    files.push(path);
                } else {
                    problems.push(format!(
                        "docs/limits holds the stale file {}",
                        path.file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default()
                    ));
                }
            }
        }
        Err(error) => {
            eprintln!("limits: could not read {}: {error}", dir.display());
            return false;
        }
    }
    files.sort();
    for path in &files {
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => {
                problems.push(format!("docs/limits/{stem}.md is unreadable: {error}"));
                continue;
            }
        };
        let ids = parse_table(&text);
        if ids.is_empty() || ids.iter().any(|id| *id != stem) {
            problems.push(format!(
                "docs/limits/{stem}.md does not hold a row for `{stem}`"
            ));
            continue;
        }
        listed.push(stem);
    }
    for (name, id) in &consts {
        if !listed.iter().any(|row| row == id) {
            problems.push(format!("`{id}` ({name}) has no docs/limits/{id}.md"));
        }
    }
    for id in &listed {
        if !consts.iter().any(|(_, const_id)| const_id == id) {
            problems.push(format!(
                "docs/limits/{id}.md is stale: `{id}` is not in catalog.rs"
            ));
        }
    }
    let mut sources = Vec::new();
    collect_rust(root, &mut sources);
    for (name, id) in &consts {
        let used = sources.iter().any(|text| contains_ident(text, name));
        if !used {
            problems.push(format!(
                "{name} (`{id}`) has no call site outside ferroan-diag"
            ));
        }
    }
    if problems.is_empty() {
        return true;
    }
    for problem in &problems {
        eprintln!("limits: {problem}");
    }
    false
}

fn parse_consts(text: &str) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("pub const ") else {
            continue;
        };
        let Some((name, rest)) = rest.split_once(':') else {
            continue;
        };
        let Some(id) = rest.split('"').nth(1) else {
            continue;
        };
        if !id.is_empty() {
            rows.push((name.trim().to_owned(), id.to_owned()));
        }
    }
    rows
}

/// The back-quoted first cells of every table row in one entry file.
fn parse_table(text: &str) -> Vec<String> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if !line.starts_with('|') {
            continue;
        }
        let mut cells = line.split('|');
        let _ = cells.next();
        let Some(cell) = cells.next() else {
            continue;
        };
        let cell = cell.trim();
        if let Some(id) = cell
            .strip_prefix('`')
            .and_then(|rest| rest.strip_suffix('`'))
            && !id.is_empty()
        {
            rows.push(id.to_owned());
        }
    }
    rows
}

fn collect_rust(dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if SKIP.contains(&name) || name == "ferroan-diag" {
            continue;
        }
        if path.is_dir() {
            collect_rust(&path, out);
            continue;
        }
        if path.extension().is_some_and(|ext| ext == "rs")
            && let Ok(text) = fs::read_to_string(&path)
        {
            out.push(text);
        }
    }
}

fn contains_ident(text: &str, name: &str) -> bool {
    let bytes = text.as_bytes();
    let needle = name.as_bytes();
    let mut start = 0;
    while let Some(offset) = text[start..].find(name) {
        let at = start + offset;
        let before_ok = at == 0 || !is_ident(bytes[at - 1]);
        let after = at + needle.len();
        let after_ok = after >= bytes.len() || !is_ident(bytes[after]);
        if before_ok && after_ok {
            return true;
        }
        start = at + name.len();
    }
    false
}

fn is_ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_ids_of_one_entry_file() {
        let text =
            "# `http.post-body`\n\n| id | value |\n| --- | --- |\n| `http.post-body` | 1 MiB |\n";
        assert_eq!(parse_table(text), vec!["http.post-body".to_owned()]);
    }

    #[test]
    fn parses_consts_of_the_catalog() {
        let text = "pub const POST_BODY: &str = \"http.post-body\";\npub const OTHER: u32 = 1;\n";
        assert_eq!(
            parse_consts(text),
            vec![("POST_BODY".to_owned(), "http.post-body".to_owned())]
        );
    }

    #[test]
    fn the_tree_holds_one_file_per_catalog_id() {
        // The real invariant: `check` passes on this tree.
        assert!(check(&crate::repo_root()));
    }
}
