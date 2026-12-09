// Copyright (c) 2008-2017 libopenmetaverse contributors, distributed under the
// terms of the BSD 3-Clause licence.
//
// Ported to Rust for Ferroan, following
//   OpenMetaverse.Types/UUID.cs (the constructor and `TryParse`)
//   libopenmetaverse (OpenSim-NGC) @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
// The pin ships that build as the NuGet package UtopiaSkye.OpenMetaverse 1.2.9,
// so its sources are not in the reference checkout and its acceptance is not
// documented at the pin: `fixtures/offlineim/parsers.json` records the verdict
// of each pinned call for each of the twenty-two texts below instead, and the
// port answers to that recording.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: GPL-3.0-or-later

//! The two OpenMetaverse UUID parsers the offline IM path runs on text from
//! outside, and the one rule that separates them.
//!
//! `OfflineIMServiceRobustConnector` reads a request's `PrincipalID` and
//! `UserID` with `new UUID(string)`, which throws a `FormatException` the
//! handler's catch turns into the failure result. `DBGuid.FromDB` reads the
//! store's two identifier columns with `UUID.TryParse`, which answers false and
//! leaves the nil id. Both skip leading spaces, then read either the 36
//! characters of the hyphenated form, with `-` at 8, 13, 18 and 23, or 32 hex
//! digits, and both take either case.
//!
//! `TryParse` alone also requires every character *after* those to be a space,
//! so a 37-character text ending in `-` or in a digit is an id to the constructor
//! and is not one in a row, and a 34-character text of hex digits is an id to
//! the constructor and is not one in a row. Those three texts are the only ones
//! the two parsers disagree on, and the fixture records both verdicts.

use uuid::Uuid;

/// `new UUID(string)`, the constructor the GET and DELETE handlers run.
pub(crate) fn parse(raw: &str) -> Option<Uuid> {
    uuid(raw, false)
}

/// `UUID.TryParse`, the call `DBGuid.FromDB` runs on a stored identifier.
pub(crate) fn try_parse(raw: &str) -> Option<Uuid> {
    uuid(raw, true)
}

fn uuid(raw: &str, strict_tail: bool) -> Option<Uuid> {
    // `while (*val == ' ') { ++val; --len; }`, with the length checked after
    // each space, so leading spaces only shorten the text.
    let chars: Vec<char> = raw.trim_start_matches(' ').chars().collect();
    if chars.len() < 32 {
        return None;
    }
    let hyphenated = chars[8] == '-';
    let body_len = if hyphenated { 36 } else { 32 };
    if chars.len() < body_len {
        return None;
    }
    if hyphenated && (chars[13] != '-' || chars[18] != '-' || chars[23] != '-') {
        return None;
    }
    // `while (--len > 35)` for the hyphenated form and `while (--len > 31)` for
    // the simple one: everything past the digits has to be a space. The
    // constructor has no such loop, which is why it reads a 34- or 37-character
    // text and stops at the digits.
    if strict_tail && chars[body_len..].iter().any(|character| character != &' ') {
        return None;
    }
    let mut body = String::with_capacity(body_len);
    for (index, character) in chars.iter().take(body_len).enumerate() {
        if hyphenated && matches!(index, 8 | 13 | 18 | 23) {
            body.push('-');
            continue;
        }
        if !character.is_ascii_hexdigit() {
            return None;
        }
        body.push(character.to_ascii_lowercase());
    }
    Uuid::parse_str(&body).ok()
}
