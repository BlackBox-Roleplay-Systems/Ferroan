// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `cargo xtask docs <list>` prints the combined view of one of the
//! one-file-per-entry folders (D-Q790) for reading: `limits` prints the
//! rows of `docs/limits/` as the one table `docs/LIMITS.md` used to hold,
//! `notices`, `bugs` and `testing` print their folders' entry files in
//! name order, and `decisions` prints an index of `docs/decisions/`.
//! Nothing is written to the repository: a generated index would be a
//! shared list again, and that is what D-Q790 moved the entries out of.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// The lists `docs` prints, in the order the usage names them.
pub(crate) const LISTS: &[&str] = &["limits", "notices", "decisions", "bugs", "testing"];

pub(crate) fn run(list: Option<&str>) -> ExitCode {
    let Some(list) = list else {
        eprintln!(
            "usage: cargo xtask docs <list>   (one of: {})",
            LISTS.join(", ")
        );
        return ExitCode::from(2);
    };
    if !LISTS.contains(&list) {
        eprintln!(
            "docs: unknown list `{list}`; the lists are: {}",
            LISTS.join(", ")
        );
        return ExitCode::from(2);
    }
    match view(&crate::repo_root(), list) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(problem) => {
            eprintln!("docs: {problem}");
            ExitCode::FAILURE
        }
    }
}

/// The combined view of one list's folder.
pub(crate) fn view(root: &Path, list: &str) -> Result<String, String> {
    match list {
        "limits" => limits_view(&root.join("docs/limits")),
        "notices" => concat_view(&root.join("notice")),
        "decisions" => decisions_view(&root.join("docs/decisions")),
        "bugs" => concat_view(&root.join("docs/tranquillity-bugs")),
        "testing" => concat_view(&root.join("docs/testing/oracles")),
        _ => Err(format!(
            "unknown list `{list}`; the lists are: {}",
            LISTS.join(", ")
        )),
    }
}

/// The folder's `.md` entry files, sorted by path. A viewer reads; the
/// staleness checks own what else a folder may hold.
fn md_files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let read =
        fs::read_dir(dir).map_err(|error| format!("could not read {}: {error}", dir.display()))?;
    let mut files = Vec::new();
    for entry in read {
        let entry = entry.map_err(|error| format!("could not read {}: {error}", dir.display()))?;
        let path = entry.path();
        if path.is_file() && path.extension().is_some_and(|ext| ext == "md") {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn read_md(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| format!("could not read {}: {error}", path.display()))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// The folder's entry files concatenated: each file's text with its
/// trailing blank lines trimmed, one blank line between entries.
fn concat_view(dir: &Path) -> Result<String, String> {
    let mut out = String::new();
    for path in md_files(dir)? {
        let text = read_md(&path)?;
        out.push_str(text.trim_end());
        out.push_str("\n\n");
    }
    Ok(out)
}

/// The rows of `docs/limits/` as one table: the shared header, the shared
/// separator and every entry file's row, files in name order.
fn limits_view(dir: &Path) -> Result<String, String> {
    let files = md_files(dir)?;
    if files.is_empty() {
        return Err(format!("{} holds no entry files", dir.display()));
    }
    let mut header: Option<String> = None;
    let mut separator: Option<String> = None;
    let mut rows: Vec<String> = Vec::new();
    for path in &files {
        let name = file_name(path);
        let (file_header, file_separator, file_rows) = table_lines(&read_md(path)?);
        if file_rows.is_empty() {
            return Err(format!("{name} holds no table row"));
        }
        match (&header, &file_header) {
            (Some(first), Some(other)) if first != other => {
                return Err(format!("{name} has a different table header: {other}"));
            }
            _ => header = file_header.or(header),
        }
        match (&separator, &file_separator) {
            (Some(first), Some(other)) if first != other => {
                return Err(format!("{name} has a different table separator: {other}"));
            }
            _ => separator = file_separator.or(separator),
        }
        rows.extend(file_rows);
    }
    let mut out = String::new();
    let Some(header) = header else {
        return Err("the entry files hold no table header".to_owned());
    };
    out.push_str(&header);
    out.push('\n');
    if let Some(separator) = separator {
        out.push_str(&separator);
        out.push('\n');
    }
    for row in &rows {
        out.push_str(row);
        out.push('\n');
    }
    Ok(out)
}

/// An index of `docs/decisions/`: every decision's number, its Decision
/// column and the file that holds it, files in name order.
fn decisions_view(dir: &Path) -> Result<String, String> {
    let files = md_files(dir)?;
    if files.is_empty() {
        return Err(format!("{} holds no entry files", dir.display()));
    }
    let mut rows: Vec<String> = Vec::new();
    for path in &files {
        let name = file_name(path);
        let (_, _, data) = table_lines(&read_md(path)?);
        let Some(first) = data.first() else {
            return Err(format!("{name} holds no table row"));
        };
        let mut cells = first.split('|').skip(1);
        let id = cells.next().map(str::trim).unwrap_or_default();
        let title = cells.next().map(str::trim).unwrap_or_default();
        if id.is_empty() || title.is_empty() {
            return Err(format!("{name} has no number and title"));
        }
        rows.push(format!("| {id} | {title} | `{name}` |"));
    }
    let mut out = String::from("| # | Decision | File |\n| --- | --- | --- |\n");
    for row in &rows {
        out.push_str(row);
        out.push('\n');
    }
    Ok(out)
}

/// One entry file's table split into its header, its separator and its
/// data rows, each kept as the raw trimmed line.
fn table_lines(text: &str) -> (Option<String>, Option<String>, Vec<String>) {
    let mut header = None;
    let mut separator = None;
    let mut data = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if !line.starts_with('|') {
            continue;
        }
        if header.is_none() {
            header = Some(line.to_owned());
        } else if separator.is_none() && is_separator(line) {
            separator = Some(line.to_owned());
        } else {
            data.push(line.to_owned());
        }
    }
    (header, separator, data)
}

/// A table separator row: every cell dashes, optionally with colons.
fn is_separator(line: &str) -> bool {
    line.trim_matches('|').split('|').all(|cell| {
        let cell = cell.trim();
        !cell.is_empty() && cell.chars().all(|c| c == '-' || c == ':')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_one_entry_table_into_header_separator_and_rows() {
        let text =
            "# `asset.x`\n\n| id | value |\n| --- | --- |\n| `asset.x` | 1 |\n| `asset.x` | 2 |\n";
        let (header, separator, rows) = table_lines(text);
        assert_eq!(header.as_deref(), Some("| id | value |"));
        assert_eq!(separator.as_deref(), Some("| --- | --- |"));
        assert_eq!(rows, vec!["| `asset.x` | 1 |", "| `asset.x` | 2 |"]);
    }

    #[test]
    fn tells_a_separator_row_from_a_data_row() {
        assert!(is_separator("| --- | :-: | ---: |"));
        assert!(!is_separator("| id | value |"));
        assert!(!is_separator("| `asset.x` | 1 MiB |"));
    }

    #[test]
    fn the_real_tree_prints_every_list() {
        let root = crate::repo_root();
        let limits = view(&root, "limits").expect("limits");
        assert!(limits.starts_with(
            "| id | value | where | soft or hard | configurable | C# at the pin |\n\
             | --- |"
        ));
        assert!(limits.lines().count() > 458, "the limits table lost rows");
        let decisions = view(&root, "decisions").expect("decisions");
        assert!(decisions.starts_with("| # | Decision | File |\n| --- | --- | --- |\n"));
        assert!(decisions.contains("| D101 | Initial root updates and Task callback timing | `D101-initial-root-updates-and.md` |"));
        let notices = view(&root, "notices").expect("notices");
        assert!(notices.contains("Benthic's metaverse crates"));
        let bugs = view(&root, "bugs").expect("bugs");
        assert!(bugs.contains("# TB102"));
        let testing = view(&root, "testing").expect("testing");
        assert!(testing.contains("cargo xtask access generate"));
    }

    #[test]
    fn an_unknown_list_is_an_error() {
        let err = view(&crate::repo_root(), "nope").expect_err("unknown list");
        assert!(err.contains("unknown list"));
    }
}
