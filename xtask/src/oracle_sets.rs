// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The class-level member census of the oracle projects that put one `partial`
//! type over several files (Q810).
//!
//! `tools/script-oracle/` makes every one of its recording sets a piece of one
//! `internal static partial class Program`, so two files that declare one
//! member name are one type with two definitions and the whole tool stops
//! compiling. Q493's `detected-identity` set collided with Q495's
//! `identity-getters` set that way — a `const string IdentityScript` against a
//! `static string IdentityScript(...)` method (CS0102) and two
//! `IdentityHarness(bool)` methods (CS0111) — and no merge conflict said so,
//! because the two files never touched one line. A `dotnet build` is the only
//! thing that notices, and no CI step ran one for the script oracle.
//!
//! Five projects under `tools/` share the shape, and [`PROJECTS`] lists them
//! with the type each shares: the script oracle's own `Program` across
//! `Program.cs` and every file in `Sets/`, `region-write-oracle`'s `Program`
//! across two files, `reference-oracle`'s `PacketCases` across two, the Jolt
//! record oracle's `RecordOracle` across 49 files in two directories — 48 in
//! `tools/jolt-config-oracle` and one linked from `tools/jolt-oracle` — and
//! `npc-oracle`'s five stub types across `Stubs.cs` and `BotStubs.cs`.
//!
//! This module reads those files as text and answers the question the compiler
//! would: which member names does more than one file claim, and can those
//! claims coexist? It needs no .NET, so it runs inside `cargo xtask check` on
//! every platform CI builds.
//!
//! The rule is the compiler's, and the census on the tree measures it: two
//! declarations of one name in one partial type are a collision unless every
//! one of them is a method and their parameter lists differ, because that is
//! the one shape C# accepts in a single partial type. The script oracle carries
//! names of that shape today (`Bits(uint)` against `Bits(float)`, four
//! `RunSection`s, and so on), and refusing them would mean
//! renaming private helpers in sets no row names. What the test refuses is the
//! shape that broke the tool: a name claimed twice where C# would report CS0102
//! or CS0111.
//!
//! The scan is textual, so it is only as good as its reading of C#:
//! [`structural`] blanks every comment and every string, character, verbatim,
//! raw and interpolated string literal — an interpolated string's holes are
//! skipped whole, so neither a brace nor a quote inside a replacement field
//! opens a block or ends the string — and [`declarations`] then counts braces
//! inside each partial type's body. A file whose braces do not balance after
//! that blanking is refused by name rather than mis-scanned, so a construct
//! this reader does not know fails the test with its own file in the message
//! instead of silently dropping a member.
//!
//! No count in this comment is a figure for the tree: the recording sets and the
//! cross-file overload names both grow with every merge that adds a set, and a
//! number written here is staled by the next such merge without reddening
//! anything. The measured counts, dated and named to a revision, are in
//! `docs/found/Q810.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};

/// One oracle project whose members several files share.
pub(crate) struct Project {
    /// What the message calls it.
    pub name: &'static str,
    /// The directories walked for `.cs` files, relative to the repository root.
    pub directories: &'static [&'static str],
    /// The one partial type censused, or `None` for every partial type a file
    /// declares, which is the shape `npc-oracle`'s stub doubles use.
    pub partial_type: Option<&'static str>,
}

/// The projects that put one partial type over several files. A new project of
/// that shape adds a row here and nowhere else.
pub(crate) const PROJECTS: &[Project] = &[
    Project {
        name: "script-oracle",
        directories: &["tools/script-oracle"],
        partial_type: Some("Program"),
    },
    Project {
        name: "region-write-oracle",
        directories: &["tools/region-write-oracle"],
        partial_type: Some("Program"),
    },
    Project {
        name: "reference-oracle",
        directories: &["tools/reference-oracle"],
        partial_type: Some("PacketCases"),
    },
    Project {
        name: "jolt record oracle",
        directories: &["tools/jolt-config-oracle", "tools/jolt-oracle"],
        partial_type: Some("RecordOracle"),
    },
    Project {
        name: "npc-oracle",
        directories: &["tools/npc-oracle"],
        partial_type: None,
    },
];

/// A member a set file declares directly inside a shared partial type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Declaration {
    /// The file, relative to the repository root.
    pub file: String,
    /// The 1-based line the declaration starts on.
    pub line: usize,
    /// The partial type the member belongs to, which is what keeps two
    /// projects' same-named members apart.
    pub owner: String,
    /// The member's name.
    pub name: String,
    /// What kind of member it is, which is what tells an overload pair apart
    /// from a name two different kinds of member claim.
    pub kind: Kind,
    /// A method's parameter lists with every parameter's name and default
    /// value removed, so `(bool yengine)` and `(bool flag)` read the same.
    /// Empty for the other kinds.
    pub signature: String,
}

/// The kind of a class-level declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A nested type: `private sealed class DetectedIdentitySet : RecordingSet`.
    Type,
    /// A field, property or constant: no parameter list of its own.
    Member,
    /// A method: a parameter list, whose signatures decide overloads.
    Method,
}

/// One member name claimed in a way the compiler refuses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Collision {
    /// The project the collision is in.
    pub project: String,
    /// The partial type that claims the name twice.
    pub owner: String,
    /// The claimed name.
    pub name: String,
    /// Why the claims cannot coexist, for the message.
    pub why: String,
    /// Every declaration of the name, each naming its file and line.
    pub entries: Vec<Declaration>,
}

/// Every declaration of one project, and the files that contributed one.
pub(crate) struct Census {
    /// The `.cs` files that declare the project's partial type, sorted.
    pub files: Vec<String>,
    /// Their class-level members.
    pub declarations: Vec<Declaration>,
}

/// The number of quotes that opens a C# 11 raw string literal.
const RAW_QUOTES: usize = 3;

/// The modifiers a class-level declaration can lead with, and the `partial`
/// keyword itself.
const MODIFIERS: [&str; 17] = [
    "abstract",
    "extern",
    "file",
    "internal",
    "new",
    "override",
    "partial",
    "private",
    "protected",
    "public",
    "readonly",
    "required",
    "sealed",
    "static",
    "unsafe",
    "virtual",
    "volatile",
];

/// The keywords that declare a type rather than a member of one.
const TYPE_KEYWORDS: [&str; 5] = ["class", "enum", "interface", "record", "struct"];

/// A span of the source that is code, and one that is a comment or a literal's
/// interior. Only code reaches the brace count.
enum Piece {
    /// One character of code, and the index after it.
    Code(usize),
    /// A span to blank, and its end index.
    Blank(usize),
}

/// True for a character that can be part of an identifier.
fn identifier_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// The length of the run of quote characters starting at `start`.
fn quote_run(chars: &[char], start: usize) -> usize {
    let mut run = 0;
    while start + run < chars.len() && chars[start + run] == '"' {
        run += 1;
    }
    run
}

/// The end of a `//` comment: its newline, or the end of the text.
fn line_comment_end(chars: &[char], start: usize) -> usize {
    let mut index = start;
    while index < chars.len() && chars[index] != '\n' {
        index += 1;
    }
    index
}

/// The end of a `/* */` comment: past its closer, or the end of the text.
fn block_comment_end(chars: &[char], start: usize) -> usize {
    let mut index = start + 2;
    while index + 1 < chars.len() && !(chars[index] == '*' && chars[index + 1] == '/') {
        index += 1;
    }
    if index + 1 < chars.len() {
        index + 2
    } else {
        chars.len()
    }
}

/// The end of a `"..."` string: past its closing quote, where a backslash
/// escapes the character after it.
fn quoted_end(chars: &[char], start: usize) -> usize {
    let mut index = start + 1;
    while index < chars.len() {
        match chars[index] {
            '\\' => index = (index + 2).min(chars.len()),
            '"' => return index + 1,
            _ => index += 1,
        }
    }
    chars.len()
}

/// The end of a verbatim `@"..."` string: past its closing quote, where `""`
/// is one quote and not the end.
fn verbatim_end(chars: &[char], start: usize) -> usize {
    let mut index = start + 2;
    while index < chars.len() {
        if chars[index] == '"' {
            if index + 1 < chars.len() && chars[index + 1] == '"' {
                index += 2;
                continue;
            }
            return index + 1;
        }
        index += 1;
    }
    chars.len()
}

/// The end of a raw string whose opening run is `run` quotes: past the first
/// maximal run of at least `run` quotes that closes it.
fn raw_end(chars: &[char], start: usize, run: usize) -> usize {
    let mut index = start + run;
    while index < chars.len() {
        if chars[index] == '"' {
            let found = quote_run(chars, index);
            if found >= run {
                return index + found;
            }
            index += found;
            continue;
        }
        index += 1;
    }
    chars.len()
}

/// The end of a `'c'` character literal, including `'\''`.
fn char_end(chars: &[char], start: usize) -> usize {
    let mut index = start + 1;
    while index < chars.len() {
        match chars[index] {
            '\\' => index = (index + 2).min(chars.len()),
            '\'' => return index + 1,
            _ => index += 1,
        }
    }
    chars.len()
}

/// The end of the string literal starting at `start`, or `None` when that
/// character starts neither a string nor a character literal.
fn string_end(chars: &[char], start: usize) -> Option<usize> {
    match chars[start] {
        '$' if start + 1 < chars.len() && (chars[start + 1] == '"' || chars[start + 1] == '@') => {
            Some(interpolated_end(chars, start))
        }
        '@' if start + 1 < chars.len() && chars[start + 1] == '"' => {
            Some(verbatim_end(chars, start))
        }
        '"' => {
            let run = quote_run(chars, start);
            Some(if run >= RAW_QUOTES {
                raw_end(chars, start, run)
            } else {
                quoted_end(chars, start)
            })
        }
        _ => None,
    }
}

/// The end of one `{hole}` of an interpolated string, from its opening brace.
/// The hole's braces are what is counted here; the strings inside it are
/// skipped whole, so a `? "null" : "held"` in a replacement field does not end
/// the string early.
fn hole_end(chars: &[char], start: usize) -> usize {
    let mut depth = 0usize;
    let mut index = start;
    while index < chars.len() {
        match chars[index] {
            '{' => {
                depth += 1;
                index += 1;
            }
            '}' => {
                depth = depth.saturating_sub(1);
                index += 1;
                if depth == 0 {
                    return index;
                }
            }
            '\'' => index = char_end(chars, index),
            _ => match string_end(chars, index) {
                Some(end) => index = end,
                None => index += 1,
            },
        }
    }
    chars.len()
}

/// The end of an interpolated `$"..."` or `$@"..."` string: the whole of it,
/// holes included. A hole is skipped as one span, so neither its braces nor a
/// quote inside it can end the string or open a block.
fn interpolated_end(chars: &[char], start: usize) -> usize {
    let mut index = start + 1;
    if index < chars.len() && chars[index] == '@' {
        index += 1;
    }
    if index >= chars.len() || chars[index] != '"' {
        // A `$` that does not introduce a string is code.
        return start + 1;
    }
    index += 1;
    while index < chars.len() {
        match chars[index] {
            '"' => return index + 1,
            '{' => {
                if index + 1 < chars.len() && chars[index + 1] == '{' {
                    index += 2;
                    continue;
                }
                index = hole_end(chars, index);
            }
            '}' => {
                if index + 1 < chars.len() && chars[index + 1] == '}' {
                    index += 2;
                    continue;
                }
                // A brace that closes nothing: the string ended earlier than
                // this reading thinks. Stop rather than desynchronise.
                return index + 1;
            }
            '\\' => index = (index + 2).min(chars.len()),
            _ => index += 1,
        }
    }
    chars.len()
}

/// What the character at `i` introduces: one character of code, or a span to
/// blank.
fn piece(chars: &[char], i: usize) -> Piece {
    let count = chars.len();
    if chars[i] == '/' && i + 1 < count {
        if chars[i + 1] == '/' {
            return Piece::Blank(line_comment_end(chars, i));
        }
        if chars[i + 1] == '*' {
            return Piece::Blank(block_comment_end(chars, i));
        }
    }
    if let Some(end) = string_end(chars, i) {
        return Piece::Blank(end);
    }
    if chars[i] == '\'' {
        return Piece::Blank(char_end(chars, i));
    }
    Piece::Code(i + 1)
}

/// The source with every comment and every literal's interior blanked, so a
/// brace, a parenthesis or a quote inside one cannot be read as code. Newlines
/// are kept, so a line number in the result is the line number in the file.
pub(crate) fn structural(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<char> = Vec::with_capacity(chars.len());
    let mut index = 0;
    while index < chars.len() {
        let (end, blank) = match piece(&chars, index) {
            Piece::Code(end) => (end, false),
            Piece::Blank(end) => (end, true),
        };
        if blank {
            out.extend(
                chars[index..end]
                    .iter()
                    .map(|&ch| if ch == '\n' { '\n' } else { ' ' }),
            );
        } else {
            out.push(chars[index]);
        }
        index = end;
    }
    out.into_iter().collect()
}

/// The identifier tokens of the code, each with the index it starts at.
fn identifiers(chars: &[char]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if identifier_char(chars[index]) {
            let start = index;
            while index < chars.len() && identifier_char(chars[index]) {
                index += 1;
            }
            out.push((start, chars[start..index].iter().collect()));
        } else {
            index += 1;
        }
    }
    out
}

/// Every `partial <type keyword> <name>` the code declares, with the index of
/// the `{` that opens each body, and the name. `only` keeps one name.
fn partial_bodies(chars: &[char], only: Option<&str>) -> Vec<(String, usize)> {
    let tokens = identifiers(chars);
    let mut out = Vec::new();
    let mut position = 0;
    while position + 3 <= tokens.len() {
        if tokens[position].1 != "partial" {
            position += 1;
            continue;
        }
        if !TYPE_KEYWORDS.contains(&tokens[position + 1].1.as_str()) {
            position += 1;
            continue;
        }
        let (name_start, name) = (tokens[position + 2].0, tokens[position + 2].1.clone());
        position += 3;
        if only.is_some_and(|wanted| wanted != name) {
            continue;
        }
        // The body opens at the first `{` after the name.
        let mut scan = name_start + name.chars().count();
        let mut body = None;
        while scan < chars.len() {
            if chars[scan] == '{' {
                body = Some(scan);
                break;
            }
            scan += 1;
        }
        if let Some(body) = body {
            out.push((name, body));
        }
    }
    out
}

/// The last identifier of `head` that sits outside every bracket, which is the
/// member's name: the modifiers, the type and a parameter list all come before
/// it, and a tuple or a generic argument list brackets what is not.
fn name_at_depth_zero(head: &str) -> Option<String> {
    let mut last: Option<String> = None;
    let mut depth = 0usize;
    let mut word = String::new();
    let mut word_depth = 0usize;
    let mut inside = false;
    for ch in head.chars() {
        if identifier_char(ch) {
            if !inside {
                inside = true;
                word.clear();
                word_depth = depth;
            }
            word.push(ch);
            continue;
        }
        if inside {
            inside = false;
            if word_depth == 0 {
                last = Some(word.clone());
            }
        }
        match ch {
            '(' | '[' | '<' => depth += 1,
            ')' | ']' | '>' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    if inside && word_depth == 0 {
        last = Some(word);
    }
    last
}

/// The declaration text cut where the member's name and type end: at the first
/// `=`, `;` or `{` outside every bracket, and before a generic constraint.
fn declaration_head(decl: &str) -> &str {
    let mut depth = 0usize;
    let mut cut = decl.len();
    for (offset, ch) in decl.char_indices() {
        if matches!(ch, '(' | '[' | '<') {
            depth += 1;
        } else if matches!(ch, ')' | ']' | '>') {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && (ch == '=' || ch == ';' || ch == '{') {
            cut = offset;
            break;
        }
    }
    let head = &decl[..cut];
    match head.find(" where ") {
        Some(offset) => &head[..offset],
        None => head,
    }
}

/// One parameter's type, with its name and its default value removed, so two
/// files that write `(bool yengine)` and `(bool flag)` read the same signature.
fn parameter_type(parameter: &str) -> String {
    let mut cut = parameter.len();
    let mut depth = 0usize;
    for (offset, ch) in parameter.char_indices() {
        if matches!(ch, '(' | '[' | '<') {
            depth += 1;
        } else if matches!(ch, ')' | ']' | '>') {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && ch == '=' {
            cut = offset;
            break;
        }
    }
    let without_default = parameter[..cut].trim();
    let words: Vec<&str> = without_default.split_whitespace().collect();
    if words.len() > 1 {
        words[..words.len() - 1].join(" ")
    } else {
        without_default.to_owned()
    }
}

/// A method's parameter list with each parameter's name removed. The last
/// top-level group is the parameter list: a tuple in the return type brackets
/// itself and comes earlier.
fn signature_of(head: &str) -> String {
    let mut groups: Vec<(usize, usize)> = Vec::new();
    let mut depth = 0usize;
    let mut start = None;
    for (offset, ch) in head.char_indices() {
        match ch {
            '(' => {
                if depth == 0 {
                    start = Some(offset);
                }
                depth += 1;
            }
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    if let Some(open) = start {
                        groups.push((open, offset + ch.len_utf8()));
                    }
                    start = None;
                }
            }
            _ => {}
        }
    }
    let Some((open, close)) = groups.last().copied() else {
        return String::new();
    };
    let inner = &head[open + 1..close - 1];
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    for ch in inner.chars() {
        match ch {
            '(' | '[' | '<' => {
                depth += 1;
                current.push(ch);
            }
            ')' | ']' | '>' => {
                depth = depth.saturating_sub(1);
                current.push(ch);
            }
            ',' if depth == 0 => {
                parts.push(std::mem::take(&mut current));
            }
            _ => current.push(ch),
        }
    }
    parts.push(current);
    parts
        .iter()
        .map(|part| parameter_type(part))
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

/// What one class-level declaration text declares: its name, its kind and, for
/// a method, its signature. `None` when the text names nothing, which happens
/// on a fragment rather than a declaration.
fn classify(decl: &str, file: &str, line: usize, owner: &str) -> Option<Declaration> {
    let words: Vec<&str> = decl.split_whitespace().collect();
    let mut cursor = 0;
    while cursor < words.len()
        && (MODIFIERS.contains(&words[cursor]) || words[cursor].starts_with('['))
    {
        cursor += 1;
    }
    let first = *words.get(cursor)?;
    if TYPE_KEYWORDS.contains(&first) {
        // `record struct` and `record class` carry two type keywords before the
        // name, so the keywords run until a word that is not one.
        let mut named = cursor + 1;
        while named < words.len() && TYPE_KEYWORDS.contains(&words[named]) {
            named += 1;
        }
        let name = words.get(named)?.split(['(', '<', ':', ',']).next()?;
        return Some(Declaration {
            file: file.to_owned(),
            line,
            owner: owner.to_owned(),
            name: name.to_owned(),
            kind: Kind::Type,
            signature: String::new(),
        });
    }
    let head = declaration_head(decl);
    let name = name_at_depth_zero(head)?;
    // The head is cut before any `=`, so what it ends with decides the kind: a
    // parameter list closes a method, and anything else is a field, a property
    // or a constant.
    let kind = if head.trim_end().ends_with(')') {
        Kind::Method
    } else {
        Kind::Member
    };
    let signature = if kind == Kind::Method {
        signature_of(head)
    } else {
        String::new()
    };
    Some(Declaration {
        file: file.to_owned(),
        line,
        owner: owner.to_owned(),
        name,
        kind,
        signature,
    })
}

/// What one file's scan produced.
pub(crate) struct Scanned {
    /// True when the file declares the partial type the project names, or any
    /// partial type when it names none. A file that declares none cannot clash
    /// and is not in the census's file list.
    pub declares: bool,
    /// The members it declares directly inside them.
    pub members: Vec<Declaration>,
}

/// Every member one file declares directly inside the partial types it names,
/// or inside the one named `only`. An error names the file and says why it was
/// not scanned: a brace count that does not balance after the literals were
/// blanked, which means this reader lost the file.
pub(crate) fn scan(file: &str, text: &str, only: Option<&str>) -> Result<Scanned, String> {
    let chars: Vec<char> = structural(text).chars().collect();
    let opens = chars.iter().filter(|&&ch| ch == '{').count();
    let closes = chars.iter().filter(|&&ch| ch == '}').count();
    if opens != closes {
        return Err(format!(
            "{file}: the scanner counted {opens} '{{' and {closes} '}}', so it lost the file and \
             its member census cannot be trusted"
        ));
    }
    let bodies = partial_bodies(&chars, only);
    let mut members = Vec::new();
    for (owner, body) in &bodies {
        members.extend(members_of(&chars, *body, file, owner));
    }
    Ok(Scanned {
        declares: !bodies.is_empty(),
        members,
    })
}

/// [`scan`]'s members, for a caller that reads one file.
pub(crate) fn declarations(
    file: &str,
    text: &str,
    only: Option<&str>,
) -> Result<Vec<Declaration>, String> {
    Ok(scan(file, text, only)?.members)
}

/// The members declared directly inside the partial type whose body opens at
/// `body`, which is one brace depth deeper than the file's. `body` is an index
/// into `chars`, the blanked code's char view, so the line count runs over that
/// view too: a `&str` slice indexed by a char position lands mid-character as
/// soon as the file carries one multi-byte character before the body.
fn members_of(chars: &[char], body: usize, file: &str, owner: &str) -> Vec<Declaration> {
    let mut out = Vec::new();
    let mut statement: Vec<char> = Vec::new();
    let mut line = 1 + chars[..body].iter().filter(|&&ch| ch == '\n').count();
    let mut statement_line = line;
    let mut at_line_start = true;
    let mut index = body;
    // One entry per open brace, `true` when the brace belongs to the statement
    // being read — an initializer or a lambda — rather than opening a block.
    // The first entry is the partial type's own body, which no member's text is.
    let mut braces: Vec<bool> = Vec::new();
    // The declaration's own bracket state. A `=` at bracket depth zero is what
    // tells an initializer's brace from a body's, and the last significant
    // character is what tells a parameter list's from a type name's.
    let mut brackets = 0usize;
    let mut saw_equals = false;
    let mut last_significant: Option<char> = None;
    while index < chars.len() {
        let depth = braces.len();
        let ch = chars[index];
        if ch == '\n' {
            line += 1;
            at_line_start = true;
            index += 1;
            continue;
        }
        // A preprocessor directive is not a member: `#region`, `#pragma` and
        // their kin run to the end of their line, and the words they carry are
        // not declarations.
        if depth == 1 && at_line_start && statement.is_empty() && ch == '#' {
            index += 1;
            while index < chars.len() && chars[index] != '\n' {
                index += 1;
            }
            at_line_start = false;
            continue;
        }
        if ch == '{' {
            // A brace opens a block only where a declaration head ends. Where
            // the statement already carries a top-level `=`, the brace belongs
            // to that statement: `new[] { … }`, `new Foo { … }`, a lambda's
            // body, or a collection initializer's element.
            let into_statement = depth == 1
                && !statement.is_empty()
                && !statement_is_body(saw_equals, last_significant);
            if depth == 1 && !statement.is_empty() && !into_statement {
                push_member(&mut out, &statement, file, owner, statement_line);
                statement.clear();
            }
            if into_statement {
                statement.push('{');
            }
            braces.push(into_statement);
            at_line_start = false;
            index += 1;
            continue;
        }
        if ch == '}' {
            braces.pop();
            if braces.is_empty() {
                // The partial type's own closing brace. What follows is the next
                // top level type of the file, and its members belong to it.
                break;
            }
            if depth > 1 && braces.last() == Some(&true) {
                // The initializer's own closing brace leaves the declaration.
                while statement
                    .last()
                    .is_some_and(|last| *last == ' ' || *last == '{')
                {
                    statement.pop();
                }
            }
            if depth == 1 {
                statement.clear();
                brackets = 0;
                saw_equals = false;
                last_significant = None;
            }
            at_line_start = false;
            index += 1;
            continue;
        }
        if depth != 1 {
            at_line_start = false;
            index += 1;
            continue;
        }
        if ch == ';' {
            if !statement.is_empty() {
                push_member(&mut out, &statement, file, owner, statement_line);
            }
            statement.clear();
            brackets = 0;
            saw_equals = false;
            last_significant = None;
            at_line_start = false;
            index += 1;
            continue;
        }
        if ch.is_whitespace() {
            if !statement.is_empty() && statement.last() != Some(&' ') {
                statement.push(' ');
            }
            index += 1;
            continue;
        }
        if statement.is_empty() {
            statement_line = line;
        }
        match ch {
            '(' | '[' | '<' => brackets += 1,
            ')' | ']' | '>' => brackets = brackets.saturating_sub(1),
            '=' if brackets == 0 => saw_equals = true,
            _ => {}
        }
        statement.push(ch);
        last_significant = Some(ch);
        at_line_start = false;
        index += 1;
    }
    out
}

/// True when a brace at the declaration's own depth opens a block rather than
/// belonging to the statement: the statement has no top-level `=`, and the last
/// significant character before the brace closes a parameter list, ends a base
/// list or is an identifier — a method's, a nested type's or a property's name.
fn statement_is_body(saw_equals: bool, last: Option<char>) -> bool {
    if saw_equals {
        return false;
    }
    match last {
        Some(')') | Some(':') => true,
        Some(ch) => identifier_char(ch),
        None => false,
    }
}

/// Classify one statement and record it when it names a member.
fn push_member(
    out: &mut Vec<Declaration>,
    statement: &[char],
    file: &str,
    owner: &str,
    line: usize,
) {
    if let Some(decl) = classify(&statement.iter().collect::<String>(), file, line, owner) {
        out.push(decl);
    }
}

/// A path as this module writes it: relative to the repository root, with
/// forward slashes.
///
/// `Path::display` writes the host's own separator, and on Windows the two
/// separators are both valid, so a path reached by walking directories carries
/// `\` where a `&str` of forward slashes joined to the same root keeps its own.
/// The census walks `Project::directories`, whose spelling is the table's, and
/// the coverage test walks `SETS`, so the two routes to one set file came out
/// spelled differently, the census's key and the test's comparison disagreed,
/// and the test failed on Windows alone while every host that writes `/` agreed.
/// A component carries no separator, so joining components with `/` is one
/// string on every host, and every key and every message that names a file here
/// goes through it.
fn relative_path(root: &Path, path: &Path) -> String {
    let Some(stripped) = path.strip_prefix(root).ok() else {
        // Nothing this module builds is outside the repository, so no key comes
        // from this arm; the path's own spelling is the only one available.
        return path.to_string_lossy().into_owned();
    };
    let mut text = String::new();
    for component in stripped.components() {
        match component {
            Component::Normal(part) => join_component(&mut text, &part.to_string_lossy()),
            Component::CurDir => join_component(&mut text, "."),
            Component::ParentDir => join_component(&mut text, ".."),
            // A path relative to the repository root yields neither of these.
            Component::Prefix(_) | Component::RootDir => {}
        }
    }
    text
}

/// One component, joined to the ones before it with a forward slash.
fn join_component(text: &mut String, piece: &str) {
    if !text.is_empty() {
        text.push('/');
    }
    text.push_str(piece);
}

/// The `.cs` files under `root`'s `directories`, sorted, each read and scanned.
pub(crate) fn census(root: &Path, project: &Project) -> Result<Census, String> {
    let mut paths = Vec::new();
    for directory in project.directories {
        collect_cs(&root.join(directory), &mut paths)
            .map_err(|error| format!("{}: {error}", project.name))?;
    }
    paths.sort();
    let mut files = Vec::new();
    let mut declarations = Vec::new();
    for path in paths {
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("could not read {}: {error}", path.display()))?;
        let relative = relative_path(root, &path);
        let scanned = scan(&relative, &text, project.partial_type)
            .map_err(|error| format!("{}: {error}", project.name))?;
        if scanned.declares {
            files.push(relative);
        }
        declarations.extend(scanned.members);
    }
    files.sort();
    Ok(Census {
        files,
        declarations,
    })
}

/// Every `.cs` file under `folder`, recursively.
fn collect_cs(folder: &Path, out: &mut Vec<std::path::PathBuf>) -> Result<(), String> {
    if !folder.is_dir() {
        return Err(format!("{} is not a directory", folder.display()));
    }
    for entry in std::fs::read_dir(folder)
        .map_err(|error| format!("could not read {}: {error}", folder.display()))?
    {
        let path = entry
            .map_err(|error| format!("could not read an entry of {}: {error}", folder.display()))?
            .path();
        if path.is_dir() {
            collect_cs(&path, out)?;
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("cs") {
            out.push(path);
        }
    }
    Ok(())
}

/// The names more than one declaration claims in one partial type and C# would
/// refuse. A name claimed by two or more methods whose signatures all differ is
/// an overload pair, which one partial type accepts, and is not reported.
pub(crate) fn collisions(project: &str, declarations: &[Declaration]) -> Vec<Collision> {
    let mut by_name: BTreeMap<(&str, &str), Vec<&Declaration>> = BTreeMap::new();
    for decl in declarations {
        by_name
            .entry((decl.owner.as_str(), decl.name.as_str()))
            .or_default()
            .push(decl);
    }
    by_name
        .into_iter()
        .filter_map(|((owner, name), entries)| {
            if entries.len() < 2 {
                return None;
            }
            let mut signatures = BTreeSet::new();
            let all_methods = entries
                .iter()
                .all(|decl| decl.kind == Kind::Method && signatures.insert(decl.signature.clone()));
            if all_methods {
                return None;
            }
            let mut kinds: BTreeSet<&str> = BTreeSet::new();
            for decl in &entries {
                kinds.insert(match decl.kind {
                    Kind::Type => "type",
                    Kind::Member => "member",
                    Kind::Method => "method",
                });
            }
            let why = if kinds.len() == 1 && kinds.contains("method") {
                "two methods share the name and the parameter types".to_owned()
            } else {
                let named = kinds
                    .iter()
                    .map(|kind| format!("{kind}s"))
                    .collect::<Vec<_>>()
                    .join(" and ");
                format!("the name is claimed by {named}, which cannot share one type")
            };
            Some(Collision {
                project: project.to_owned(),
                owner: owner.to_owned(),
                name: name.to_owned(),
                why,
                entries: entries.into_iter().cloned().collect(),
            })
        })
        .collect()
}

/// The readings of the collisions, each naming every file and line a merge
/// round has to change.
pub(crate) fn describe(collisions: &[Collision]) -> Vec<String> {
    collisions
        .iter()
        .map(|collision| {
            let places = collision
                .entries
                .iter()
                .map(|entry| format!("{}:{} {}", entry.file, entry.line, entry.name))
                .collect::<Vec<_>>();
            format!(
                "{} — {} `{}`: {}",
                collision.project,
                collision.owner,
                collision.name,
                places.join(", ")
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The script oracle's sets folder.
    const SETS: &str = "tools/script-oracle/Sets";

    /// The census of one project, and the collisions in it.
    fn read(project: &Project) -> (Census, Vec<Collision>) {
        let root = crate::repo_root();
        let census = census(&root, project).expect("the project's files could not be read");
        let collisions = collisions(project.name, &census.declarations);
        (census, collisions)
    }

    #[test]
    fn every_shared_partial_project_names_no_member_the_compiler_refuses() {
        let mut reported = Vec::new();
        let mut totals = Vec::new();
        for project in PROJECTS {
            let (census, collisions) = read(project);
            totals.push(format!(
                "{}: {} files, {} members",
                project.name,
                census.files.len(),
                census.declarations.len()
            ));
            reported.extend(describe(&collisions));
            // Not vacuous: a project whose files were not read at all would
            // report no collision either.
            assert!(
                !census.files.is_empty(),
                "{} contributed no file to the census",
                project.name
            );
            assert!(
                !census.declarations.is_empty(),
                "{} contributed no member to the census",
                project.name
            );
        }
        assert!(
            reported.is_empty(),
            "the sets claim members the compiler refuses:\n{}\ncensus: {}",
            reported.join("\n"),
            totals.join("; ")
        );
    }

    #[test]
    fn the_script_oracle_census_covers_every_set_file() {
        let project = PROJECTS
            .iter()
            .find(|project| project.name == "script-oracle")
            .expect("the script oracle is in the table");
        let (census, _) = read(project);
        let root = crate::repo_root();
        let mut set_files = Vec::new();
        collect_cs(&root.join(SETS), &mut set_files).expect("the sets folder could be listed");
        set_files.sort();
        assert!(
            set_files.len() >= 100,
            "only {} set files were found under {SETS}",
            set_files.len()
        );
        // Every set file declares the partial type, so every one of them must
        // be in the census: a file the scan stopped reading is a file whose
        // members no longer count, and a clash could hide inside it.
        //
        // The two routes to one file — the census walking `Project::directories`
        // and this test walking `SETS` — must render one key, which is what
        // `relative_path` gives them, and `no_census_key_carries_the_hosts_separator`
        // at the end of this module pins the spelling of both. Before it, the
        // walked path's own spelling was the key and the two routes disagreed on
        // Windows alone.
        for path in &set_files {
            let relative = relative_path(&root, path);
            assert!(
                census.files.contains(&relative),
                "{relative} is a set file and the census did not read it"
            );
        }
        assert!(
            census.files.len() >= set_files.len(),
            "the census read {} files against {} set files",
            census.files.len(),
            set_files.len()
        );
        assert!(
            census.declarations.len() >= 1000,
            "the census holds {} members, which is not a whole tool",
            census.declarations.len()
        );
        // The tool's own shared helpers live beside the sets. `Program.cs`
        // declares the same `partial class Program`, so a clash between it and a
        // set breaks the build the same way, and it is in the census as asserted
        // below. `EventTap.cs` and `RecordingSet.cs` declare their own `sealed`
        // and `abstract` classes, which are not partial, so they contribute no
        // member to `Program` and no name of theirs can clash with a set's: the
        // census reads every `.cs` file under the tool and keeps the ones that
        // declare the shared type, which is why its file count is the folder's
        // minus those three.
        assert!(
            census
                .files
                .iter()
                .any(|file| file == "tools/script-oracle/Program.cs"),
            "the tool's own Program.cs is not in the census: {}",
            census.files.join(", ")
        );
    }

    #[test]
    fn the_census_names_both_files_of_a_member_two_sets_claim() {
        // Q493's and Q495's shapes, reduced: a constant against a method of one
        // name (CS0102), and two methods of one signature (CS0111).
        let declarations = vec![
            Declaration {
                file: "tools/script-oracle/Sets/DetectedIdentity.cs".to_owned(),
                line: 149,
                owner: "Program".to_owned(),
                name: "IdentityScript".to_owned(),
                kind: Kind::Member,
                signature: String::new(),
            },
            Declaration {
                file: "tools/script-oracle/Sets/IdentityGetters.cs".to_owned(),
                line: 313,
                owner: "Program".to_owned(),
                name: "IdentityScript".to_owned(),
                kind: Kind::Method,
                signature: "(string Name, string Write, string Expr)[] cases".to_owned(),
            },
            Declaration {
                file: "tools/script-oracle/Sets/DetectedIdentity.cs".to_owned(),
                line: 217,
                owner: "Program".to_owned(),
                name: "IdentityHarness".to_owned(),
                kind: Kind::Method,
                signature: "bool".to_owned(),
            },
            Declaration {
                file: "tools/script-oracle/Sets/IdentityGetters.cs".to_owned(),
                line: 439,
                owner: "Program".to_owned(),
                name: "IdentityHarness".to_owned(),
                kind: Kind::Method,
                signature: "bool".to_owned(),
            },
        ];
        let found = collisions("script-oracle", &declarations);
        assert_eq!(found.len(), 2, "{:?}", describe(&found));
        let lines = describe(&found).join("\n");
        assert!(lines.contains("IdentityScript"), "{lines}");
        assert!(
            lines.contains("Sets/DetectedIdentity.cs:149")
                && lines.contains("Sets/IdentityGetters.cs:313"),
            "the message must name both files: {lines}"
        );
        assert!(lines.contains("IdentityHarness"), "{lines}");
        assert!(
            lines.contains("Sets/DetectedIdentity.cs:217")
                && lines.contains("Sets/IdentityGetters.cs:439"),
            "the message must name both files: {lines}"
        );
    }

    #[test]
    fn parameter_names_are_not_part_of_a_signature() {
        // Q493's and Q495's `IdentityHarness` pair is the same signature written
        // the same way; two files that write it differently still collide, so
        // the scan reduces a parameter to its type before the comparison.
        let first = "\
internal static partial class Program
{
    private static SchedulerHarness IdentityHarness(bool yengine) => null;
}
";
        let second = "\
internal static partial class Program
{
    private static SchedulerHarness IdentityHarness(bool flag) => null;
    private static SchedulerHarness Other(int count = 3, string text = \"\") => null;
}
";
        let mut census = Vec::new();
        for (file, text) in [
            ("tools/script-oracle/Sets/A.cs", first),
            ("tools/script-oracle/Sets/B.cs", second),
        ] {
            census.extend(declarations(file, text, Some("Program")).expect("a file must scan"));
        }
        let harness = census
            .iter()
            .filter(|decl| decl.name == "IdentityHarness")
            .collect::<Vec<_>>();
        assert_eq!(harness.len(), 2, "{census:#?}");
        assert_eq!(harness[0].signature, "bool");
        assert_eq!(harness[1].signature, harness[0].signature);
        let other = census
            .iter()
            .find(|decl| decl.name == "Other")
            .expect("there");
        assert_eq!(other.signature, "int, string", "{other:?}");
        let found = collisions("script-oracle", &census);
        assert_eq!(found.len(), 1, "{:?}", describe(&found));
        assert_eq!(found[0].name, "IdentityHarness");
        assert!(
            found[0].why.contains("parameter types"),
            "{:?}",
            found[0].why
        );
    }

    #[test]
    fn a_pair_of_overloads_is_not_a_clash() {
        // The script oracle's `Program` carries names like these, each claimed by
        // more than one file, and the compiler accepts them in one partial type:
        // the same name with different parameter lists.
        let method = |file: &str, line: usize, name: &str, signature: &str| Declaration {
            file: file.to_owned(),
            line,
            owner: "Program".to_owned(),
            name: name.to_owned(),
            kind: Kind::Method,
            signature: signature.to_owned(),
        };
        let declarations = vec![
            method("tools/script-oracle/Sets/CastRay.cs", 155, "Bits", "uint"),
            method(
                "tools/script-oracle/Sets/ParseString2List.cs",
                213,
                "Bits",
                "float",
            ),
            method(
                "tools/script-oracle/Sets/CastRay.cs",
                599,
                "RunSection",
                "StringBuilder, Plan, bool",
            ),
            method(
                "tools/script-oracle/Sets/OnRez.cs",
                176,
                "RunSection",
                "StringBuilder, Plan, bool",
            ),
        ];
        let found = collisions("script-oracle", &declarations);
        assert_eq!(
            found.len(),
            1,
            "only the shared signature is a clash: {:?}",
            describe(&found)
        );
        assert_eq!(found[0].name, "RunSection");
        assert!(found[0].why.contains("parameter types"), "{:?}", found[0]);
    }

    #[test]
    fn two_projects_same_named_members_are_not_one_clash() {
        // The script oracle's `Program` and the Jolt record oracle's
        // `RecordOracle` are different types in different projects, so a member
        // name they share is not a collision. The census groups by owner.
        let first = Declaration {
            file: "tools/script-oracle/Program.cs".to_owned(),
            line: 29,
            owner: "Program".to_owned(),
            name: "Shared".to_owned(),
            kind: Kind::Member,
            signature: String::new(),
        };
        let mut second = first.clone();
        second.file = "tools/jolt-config-oracle/RecordOracle.cs".to_owned();
        second.owner = "RecordOracle".to_owned();
        assert!(
            collisions("script-oracle", &[first.clone(), second.clone()]).is_empty(),
            "two types may each hold one member of a name"
        );
        // The same name twice inside one type is a collision, whichever type it
        // is: the Jolt record oracle's 48 parts are one `RecordOracle`.
        second.file = "tools/jolt-config-oracle/AvatarOracle.cs".to_owned();
        let mut first = first;
        first.owner = "RecordOracle".to_owned();
        let found = collisions("jolt record oracle", &[first, second]);
        assert_eq!(found.len(), 1, "{:?}", describe(&found));
        assert_eq!(found[0].owner, "RecordOracle");
    }

    #[test]
    fn a_nested_type_sharing_a_member_name_is_a_clash() {
        let declarations = vec![
            Declaration {
                file: "tools/script-oracle/Sets/A.cs".to_owned(),
                line: 71,
                owner: "Program".to_owned(),
                name: "Shared".to_owned(),
                kind: Kind::Type,
                signature: String::new(),
            },
            Declaration {
                file: "tools/script-oracle/Sets/B.cs".to_owned(),
                line: 40,
                owner: "Program".to_owned(),
                name: "Shared".to_owned(),
                kind: Kind::Member,
                signature: String::new(),
            },
        ];
        let found = collisions("script-oracle", &declarations);
        assert_eq!(found.len(), 1);
        assert!(found[0].why.contains("type"), "{:?}", found[0]);
    }

    #[test]
    fn the_scanner_blanks_a_brace_in_every_literal_shape() {
        // Each of these opens a block only in the file's text, never in its
        // code: a comment, an ordinary string, a verbatim string, a raw string,
        // an interpolated string, an interpolated string whose replacement
        // field holds a quote, and a character literal.
        let text = "\
// a comment with a { brace and a \" quote
/* a block { comment */
internal static partial class Program
{
    private const string Plain = \"{\";
    private const string Verbatim = @\"{\";
    private const string Raw = \"\"\"
    {
    \"\"\";
    private const string Interpolated = $\"a={1 + 2}b\";
    private const string Quoted = $\"{(flag ? \"null\" : \"held\")}\";
    private const char Brace = '{';
    private static int Value => 1;
}
";
        let code = structural(text);
        assert_eq!(
            code.matches('{').count(),
            1,
            "one brace of code, the type's own: {code}"
        );
        assert_eq!(code.matches('}').count(), 1, "{code}");
        let found = declarations("test.cs", text, Some("Program")).expect("the file must scan");
        assert_eq!(
            found
                .iter()
                .map(|decl| (decl.name.as_str(), decl.kind))
                .collect::<Vec<_>>(),
            vec![
                ("Plain", Kind::Member),
                ("Verbatim", Kind::Member),
                ("Raw", Kind::Member),
                ("Interpolated", Kind::Member),
                ("Quoted", Kind::Member),
                ("Brace", Kind::Member),
                // `private static int Value => 1;` is a property: no parameter
                // list, so it is a member and not a method.
                ("Value", Kind::Member),
            ],
            "{found:#?}"
        );
    }

    #[test]
    fn the_scanner_reads_a_name_a_tuple_return_and_a_generic() {
        let text = "\
internal static partial class Program
{
    private sealed class SampleSet : RecordingSet
    {
    }
    private static (UUID Item, EventTap Tap) IdentityStart(SchedulerHarness h, SceneObjectPart part);
    private static System.Collections.Generic.List<(int Channel, string Message)> RunColourSection(bool yengine);
    private static T Pick<T>(T value) where T : unmanaged;
    private static string Text => \"x\";
}
";
        let found = declarations("test.cs", text, Some("Program")).expect("the file must scan");
        assert_eq!(
            found
                .iter()
                .map(|decl| decl.name.as_str())
                .collect::<Vec<_>>(),
            vec![
                "SampleSet",
                "IdentityStart",
                "RunColourSection",
                "Pick",
                "Text"
            ],
            "{found:#?}"
        );
        let start = found
            .iter()
            .find(|decl| decl.name == "IdentityStart")
            .expect("there");
        assert_eq!(start.kind, Kind::Method);
        assert_eq!(
            start.signature, "SchedulerHarness, SceneObjectPart",
            "{start:?}"
        );
        let colour = found
            .iter()
            .find(|decl| decl.name == "RunColourSection")
            .expect("there");
        assert_eq!(colour.signature, "bool", "{colour:?}");
        let pick = found
            .iter()
            .find(|decl| decl.name == "Pick")
            .expect("there");
        assert_eq!(pick.signature, "T", "{pick:?}");
        let set = found
            .iter()
            .find(|decl| decl.name == "SampleSet")
            .expect("there");
        assert_eq!(set.kind, Kind::Type);
    }

    #[test]
    fn a_multi_line_declaration_is_one_member_not_two() {
        // The shape that broke the first reading of this scan: a declaration
        // whose type is on the next line, and an expression body whose
        // replacement fields hold quotes.
        let text = "\
internal static partial class Program
{
    private static readonly
        (string Name, UUID Granter)[] SampleCases =
        new[] { (\"a\", UUID.NewGuid()) };
    private static string IdentityFailure(SchedulerHarness h, UUID item)
        => h.Diagnose(item)
           + $\" localId={part.LocalId}\"
           + $\" byLocal={(h.Scene.GetSceneObjectPart(part.LocalId) is null ? \"null\" : \"held\")}\";
}
";
        let found = declarations("test.cs", text, Some("Program")).expect("the file must scan");
        assert_eq!(
            found
                .iter()
                .map(|decl| decl.name.as_str())
                .collect::<Vec<_>>(),
            vec!["SampleCases", "IdentityFailure"],
            "{found:#?}"
        );
        let failure = found
            .iter()
            .find(|decl| decl.name == "IdentityFailure")
            .expect("there");
        assert_eq!(failure.signature, "SchedulerHarness, UUID", "{failure:?}");
    }

    #[test]
    fn an_initializer_brace_is_part_of_its_declaration_not_a_body() {
        // The shape that made an earlier reading report `.Select(...)` as a
        // member named `Select`: a collection initializer's brace inside an
        // expression body, and a lambda's and a field's inside an initialiser.
        let text = "\
internal static partial class Program
{
    private static string LookAtQuatHex(Quaternion q)
        => string.Join(' ', new[] { q.X, q.Y, q.Z, q.W }.Select(LookAtFloatHex));
    private static readonly System.Action Tick = () => { Do(); };
    private static readonly System.Collections.Generic.List<int> Numbers = new() { 1, 2, 3 };
    private static float LookAtFloatHex(float f) => f;
}
";
        let found = declarations("test.cs", text, Some("Program")).expect("the file must scan");
        assert_eq!(
            found
                .iter()
                .map(|decl| (decl.name.as_str(), decl.kind))
                .collect::<Vec<_>>(),
            vec![
                ("LookAtQuatHex", Kind::Method),
                ("Tick", Kind::Member),
                ("Numbers", Kind::Member),
                ("LookAtFloatHex", Kind::Method),
            ],
            "{found:#?}"
        );
        let hex = found
            .iter()
            .find(|decl| decl.name == "LookAtQuatHex")
            .expect("there");
        assert_eq!(hex.signature, "Quaternion", "{hex:?}");
    }

    #[test]
    fn a_preprocessor_directive_is_not_a_member() {
        let text = "\
internal static partial class Program
{
    #region The world
    private static int Value = 1;
    #endregion
}
";
        let found = declarations("test.cs", text, Some("Program")).expect("the file must scan");
        assert_eq!(
            found
                .iter()
                .map(|decl| decl.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Value"],
            "{found:#?}"
        );
    }

    #[test]
    fn the_scanner_refuses_a_file_it_cannot_balance() {
        // A brace with no partner is a construct this reader does not know, so
        // the file is refused by name rather than scanned wrongly.
        let text = "\
internal static partial class Program
{
    private static int Value = 1;
";
        let error = declarations("test.cs", text, Some("Program"))
            .expect_err("an unbalanced file must be refused");
        assert!(error.contains("test.cs"), "{error}");
        assert!(error.contains("scanner counted"), "{error}");
    }

    #[test]
    fn a_multibyte_character_before_the_body_does_not_move_a_line() {
        // A body offset is an index into the blanked code's char view, and the
        // line a declaration reports is a count of the newlines before it. A
        // `&str` sliced with that char index lands one character short as soon
        // as the file carries a multi-byte character before the body — and the
        // character dropped is always the newline the `{` sits behind, so every
        // line number in that file would read one low. That number is what a
        // collision message tells a merge round to open, so it has to survive a
        // file this reader has to count in characters, not bytes. `Café` is a
        // legal C# identifier.
        let text = "\
internal static class Café
{
}

internal static partial class Program
{
    private static int Alpha => 1;
    private static int Beta => 2;
}
";
        let found = declarations("test.cs", text, Some("Program")).expect("scan");
        let names: Vec<&str> = found.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "Beta"], "{found:#?}");
        assert_eq!(found[0].line, 7, "Alpha sits on line 7, not one line low");
        assert_eq!(found[1].line, 8, "Beta sits on line 8, not one line low");
    }

    #[test]
    fn a_file_without_the_partial_type_contributes_nothing() {
        let found = declarations(
            "test.cs",
            "internal static class Other\n{\n}\n",
            Some("Program"),
        )
        .expect("a file with no partial type reads clean");
        assert!(found.is_empty(), "{found:#?}");
    }

    #[test]
    fn every_partial_type_of_a_file_is_censused_when_none_is_named() {
        // `npc-oracle`'s doubles share five stub types across two files, so a
        // project can name no single type.
        let text = "\
namespace OpenSim.Framework
{
    internal static partial class RegionInfo
    {
        private static int Shared = 1;
    }
    internal static partial class Scene
    {
        private static int Shared = 2;
    }
}
";
        let found = declarations("test.cs", text, None).expect("the file must scan");
        assert_eq!(found.len(), 2, "{found:#?}");
        assert!(found.iter().all(|decl| decl.name == "Shared"));
        let owners: BTreeSet<&str> = found.iter().map(|decl| decl.owner.as_str()).collect();
        assert_eq!(owners.len(), 2, "{owners:?}");
        // Each type's own `Shared` is one member, so no collision; the census
        // groups by owner, which is what keeps the two apart.
        assert!(collisions("npc-oracle", &found).is_empty());
    }

    #[test]
    fn no_census_key_carries_the_hosts_separator() {
        // Q810's Windows failure, and what keeps it fixed. A key is compared
        // against a path a caller builds and against the forward-slash literals
        // the tests above assert on, so it has to be spelled the same on every
        // host. `relative_path` joins components and a component carries no
        // separator, so no key this module produces can carry the host's own.
        //
        // The separator itself is observable only on Windows, where a walked path
        // carries `\` and a `&str` of forward slashes joined to the same root
        // keeps its own; on the hosts that write `/` the two routes already agreed,
        // which is why the failure showed on `windows-latest` alone and a green run
        // here cannot be read as a witness to it. What this test pins is the
        // property the failure turned on — no key carries a separator that is not
        // `/` — over the real tree and all five rows of `PROJECTS`, so it is red on
        // Windows before the fix, where the census's keys were the walked paths'
        // own spelling. It is not vacuous: with `'\\'` in `join_component` in
        // place of `'/'` it reddens here on the first key it meets, and reddens
        // the coverage test beside it at that test's own forward-slash literal,
        // which the Windows run never reached because its per-file loop failed
        // first. A repair that made only the two routes agree would have left
        // that literal red.
        for project in PROJECTS {
            let (census, _) = read(project);
            assert!(
                !census.files.is_empty(),
                "{} contributed no file to the census",
                project.name
            );
            for file in &census.files {
                assert!(
                    !file.contains('\\'),
                    "{}: the key {file:?} is not written with forward slashes",
                    project.name
                );
            }
            // A member's file is the key `relative_path` handed the scan, and it is
            // what a collision message names, so a clash a merge round has to fix
            // names its file the same way the coverage test does.
            for declaration in &census.declarations {
                assert!(
                    !declaration.file.contains('\\'),
                    "{}: the member's file {:?} is not written with forward slashes",
                    project.name,
                    declaration.file
                );
            }
        }
    }
}
