// Copyright (c) .NET Foundation and Contributors
//
// Licensed to the .NET Foundation under one or more agreements.
// The .NET Foundation licenses this file to you under the MIT license.
//
// Ported to Rust for Ferroan from dotnet/runtime v10.0.15:
//   src/libraries/System.Private.Uri/src/System/Uri.cs (CheckHostName)
//   src/libraries/System.Private.Uri/src/System/DomainNameHelper.cs (IsValid)
//   src/libraries/System.Private.Uri/src/System/IPv6AddressHelper.cs (IsValid)
//   src/libraries/Common/src/System/Net/IPv4AddressHelper.Common.cs (IsValid,
//     IsValidCanonical, ParseNonCanonical), which `crates/ferroan-llsd`'s
//     `dotnet_uri.rs` ports the same three for `new Uri`
//   src/libraries/System.Private.Uri/src/System/UriHelper.cs (Unreserved)
// The C# source is not copied. The probe that fixed the enum values and the
// accept set is fixtures/grid/host-names.txt, its 457 recorded
// `Uri.CheckHostName` answers, and docs/found/Q29d.md.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `Uri.CheckHostName`, the host gate `RegionURI.Parse` runs on the text it
//! cut out of the URI.
//!
//! The pin reads three of the five answers as a host and two as no host
//! (`RegionURI.cs` 254–259). `UriHostNameType` on .NET 10.0.15 is
//! `Unknown = 0`, `Basic = 1`, `Dns = 2`, `IPv4 = 3`, `IPv6 = 4`, and
//! `CheckHostName` never answers `Basic`, so the pin's `Basic` arm is dead at
//! this runtime and a name it answers `Dns` is a host. Reading the enum off an
//! older .NET inverts the whole gate, because `Basic` is the DNS answer there.
//! `fixtures/grid/host-names.txt` is the recording the enum and the accept and
//! refuse sets come from, and `the_accept_set_is_the_pins` compares the port
//! against every one of its rows (docs/found/Q29d.md).
//!
//! The walk is `CheckHostName`'s, in its order: a bracketed IPv6 address, then
//! IPv4, then the DNS name under the strict character set, then the same under
//! the IRI set, then an unbracketed IPv6 address. The input is UTF-16 code
//! units, as .NET counts them, so a surrogate pair is two.

/// `UriHostNameType`. `Unknown` and `Basic` are the two the pin refuses; the
/// runtime never answers `Basic` from `CheckHostName`, so `Dns` is the only
/// DNS answer this port can return.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostNameType {
    Dns,
    Ipv4,
    Ipv6,
}

const COLON: u16 = 0x3A;
const DOT: u16 = 0x2E;
const SLASH: u16 = 0x2F;
const BACKSLASH: u16 = 0x5C;
const PERCENT: u16 = 0x25;
const RBRACKET: u16 = 0x5D;
const LBRACKET: u16 = 0x5B;
const ZERO: u16 = 0x30;
const LOWER_X: u16 = 0x78;
const UPPER_X: u16 = 0x58;

/// `s_validChars` (`DomainNameHelper.cs` 36–37): `-`, a digit, an ASCII letter,
/// `_` and `.`. Everything else is outside the strict set. The pin's set
/// holds the full stop, so a dotted ASCII name answers from this strict run
/// itself and the IRI run behind it is the fallback for the names outside.
fn is_strict_char(c: u16) -> bool {
    matches!(c, 0x2D | DOT | 0x30..=0x39 | 0x41..=0x5A | 0x5F | 0x61..=0x7A)
}

/// `IriDotCharacters` (`DomainNameHelper.cs` 21): the ASCII full stop and the
/// three Unicode dots an IRI host may be split on.
const IRI_DOTS: [u16; 4] = [DOT, 0x3002, 0xFF0E, 0xFF61];

/// `UriHelper.Unreserved` (`UriHelper.cs` 541–542): the characters an IPv6
/// scope id may hold.
fn is_unreserved(c: u16) -> bool {
    matches!(c, 0x2D | DOT | 0x30..=0x39 | 0x41..=0x5A | 0x5F | 0x61..=0x7A | 0x7E)
}

/// `s_iriInvalidChars` (`DomainNameHelper.cs` 40–45), inverted for the IRI
/// branch: the control characters, the ASCII marks that are not a letter, a
/// digit, `-`, `_` or `.`, `0x7F` and the C1 controls.
fn iri_invalid(c: u16) -> bool {
    matches!(
        c,
        0x00..=0x1F
            | 0x20..=0x2C
            | SLASH
            | 0x3A..=0x40
            | 0x5B..=0x5E
            | 0x60
            | 0x7B..=0x7E
            | 0x7F
            | 0x80..=0x9F
    )
}

fn ascii_letter_or_digit(c: u16) -> bool {
    matches!(c, 0x30..=0x39 | 0x41..=0x5A | 0x61..=0x7A)
}

fn ascii_digit(c: u16) -> bool {
    matches!(c, 0x30..=0x39)
}

fn ascii_hex_digit(c: u16) -> bool {
    matches!(c, 0x30..=0x39 | 0x41..=0x46 | 0x61..=0x66)
}

/// `Uri.CheckHostName` (`Uri.cs` 1291–1330). `None` is `Unknown`, which the pin
/// refuses; every answer here is one the pin accepts.
pub fn check_host_name(name: &[u16]) -> Option<HostNameType> {
    if name.is_empty() {
        return None;
    }

    // Every test below is a conjunction with `end == name.Length`, the way .NET
    // writes it: a helper answering false falls through to the next one rather
    // than answering `Unknown`. A `?` here would return the whole function.
    if name.first() == Some(&LBRACKET) && name.last() == Some(&RBRACKET) {
        // "we require that _entire_ name is recognized as ipv6 address".
        if ipv6_is_valid(name) == Some(name.len()) {
            return Some(HostNameType::Ipv6);
        }
    }

    if ipv4_is_valid(name) == Some(name.len()) {
        return Some(HostNameType::Ipv4);
    }

    // The strict branch first and the IRI branch after. The strict character
    // set is narrower, but the two truncate at a different first character and
    // the IRI branch charges a non-ASCII label more, so neither proves the
    // other and both runs are kept.
    if domain_length(name, false) == Some(name.len()) {
        return Some(HostNameType::Dns);
    }
    if domain_length(name, true) == Some(name.len()) {
        return Some(HostNameType::Dns);
    }

    // "This checks the form without []": wrap, parse, and require the whole
    // wrapped name to be consumed (`end - 2 == name.Length`).
    let mut wrapped = Vec::with_capacity(name.len() + 2);
    wrapped.push(LBRACKET);
    wrapped.extend_from_slice(name);
    wrapped.push(RBRACKET);
    if ipv6_is_valid(&wrapped) == Some(wrapped.len()) {
        return Some(HostNameType::Ipv6);
    }

    None
}

/// `DomainNameHelper.IsValid` (`DomainNameHelper.cs` 100–188) with
/// `notImplicitFile: false`, which is what `CheckHostName` passes. The
/// `Some` value is its `out length`: the name after a `/` or `\` cut, which is
/// shorter than the input, so `CheckHostName`'s `end == name.Length` then
/// refuses it.
///
/// The label walk drops RFC 1123's "a label starts with a letter" rule and keeps
/// the 1..63 range on the label length. Under `iri` the first character may be
/// any code point at or above 0xA0, the dots are the four Unicode ones, and a
/// label that is not pure ASCII is charged four more for the `xn--` prefix plus
/// one more for every code point above 0xFF.
fn domain_length(name: &[u16], iri: bool) -> Option<usize> {
    let mut hostname = name;

    let first_bad = if iri {
        hostname.iter().position(|&c| iri_invalid(c))
    } else {
        hostname.iter().position(|&c| !is_strict_char(c))
    };
    if let Some(index) = first_bad {
        let c = hostname[index];
        // Only a slash truncates here: `notImplicitFile` is false, so `:`, `?`
        // and `#` refuse the whole name instead of ending it.
        if c == SLASH || c == BACKSLASH {
            hostname = &hostname[..index];
        } else {
            return None;
        }
    }

    let length = hostname.len();
    if length == 0 {
        return None;
    }

    loop {
        let &first = hostname.first()?;
        if (!iri || first < 0xA0) && !ascii_letter_or_digit(first) {
            return None;
        }

        let dot = if iri {
            hostname.iter().position(|c| IRI_DOTS.contains(c))
        } else {
            hostname.iter().position(|c| *c == DOT)
        };
        let mut label_length = dot.unwrap_or(hostname.len());

        if iri {
            let label = &hostname[..label_length];
            if !label.iter().all(|&c| c < 0x80) {
                // Account for the ACE prefix ("xn--").
                label_length += 4;
                label_length += label.iter().filter(|&&c| c > 0xFF).count();
            }
        }

        if label_length == 0 || label_length > 63 {
            return None;
        }

        let Some(dot) = dot else {
            // The last label validated.
            return Some(length);
        };

        hostname = &hostname[dot + 1..];
        if hostname.is_empty() {
            // The hostname ended with a dot.
            return Some(length);
        }
    }
}

/// `IPv4AddressHelper.IsValid` as `CheckHostName` calls it:
/// `IsValid(name, out end, false, false, false)`, the non-canonical parse, and
/// the whole name has to be consumed. `Some(end)` is the consumed length, which
/// the caller compares against the name's.
///
/// One to four parts in decimal, octal (a leading `0`) or hex (`0x`), the last
/// part filling the bytes the earlier ones left: `0x7f000001`, `0177.0.0.1`,
/// `1.2.300` and `123` are addresses, and `256.0.0.1`, `1.2.3.4.5`,
/// `0x100.0.0.1` and `1.1.1.1.1` are not. The probe in docs/found/Q29d.md
/// records each.
fn ipv4_is_valid(name: &[u16]) -> Option<usize> {
    let mut end = name.len();
    ipv4_parse_non_canonical(name, 0, &mut end).then_some(end)
}

/// `IPv4AddressHelper.IsValidCanonical`: four dotted decimal parts, no leading
/// zero on a part. The IPv6 tail is the one place `CheckHostName` asks for the
/// canonical form (`IPv6AddressHelper.cs` 226), and it passes `allowIPv6: true`,
/// which is the branch that stops at `]`, `/` or `%` instead of refusing them.
fn ipv4_is_valid_canonical(name: &[u16], start: usize, end: &mut usize) -> bool {
    let mut dots = 0;
    let mut number: u32 = 0;
    let mut have_number = false;
    let mut first_char_is_zero = false;
    let mut index = start;
    while index < *end {
        let c = name[index];
        if matches!(c, RBRACKET | SLASH | PERCENT) {
            break;
        }
        if ascii_digit(c) {
            let digit = u32::from(c - ZERO);
            if !have_number && digit == 0 {
                if index + 1 < *end && name[index + 1] == ZERO {
                    return false;
                }
                first_char_is_zero = true;
            }
            have_number = true;
            number = number.saturating_mul(10).saturating_add(digit);
            if number > 0xFF {
                return false;
            }
        } else if c == DOT {
            if !have_number || (number > 0 && first_char_is_zero) {
                return false;
            }
            dots += 1;
            have_number = false;
            number = 0;
            first_char_is_zero = false;
        } else {
            return false;
        }
        index += 1;
    }
    let valid = dots == 3 && have_number;
    if valid {
        *end = index;
    }
    valid
}

/// `IPv4AddressHelper.ParseNonCanonical`, as `crates/ferroan-llsd`'s
/// `dotnet_uri.rs` ports it: `end` moves to a delimiter even when the value
/// then turns out out of range, as .NET's does.
fn ipv4_parse_non_canonical(name: &[u16], start: usize, end: &mut usize) -> bool {
    const MAX_IPV4_VALUE: u64 = 0xFFFF_FFFF;
    let mut ch: u16 = 0;
    let mut current_value: u64 = 0;
    let mut at_least_one_char = false;
    let mut dot_count = 0;
    let mut current = start;
    while current < *end {
        ch = name[current];
        current_value = 0;
        let mut base = 10u64;
        if ch == ZERO {
            current += 1;
            at_least_one_char = true;
            if current < *end {
                ch = name[current];
                if ch == LOWER_X || ch == UPPER_X {
                    base = 16;
                    current += 1;
                    at_least_one_char = false;
                } else {
                    base = 8;
                }
            }
        }
        while current < *end {
            ch = name[current];
            let Some(digit) = hex_value(ch) else { break };
            if u64::from(digit) >= base {
                break;
            }
            current_value = current_value
                .saturating_mul(base)
                .saturating_add(u64::from(digit));
            if current_value > MAX_IPV4_VALUE {
                return false;
            }
            at_least_one_char = true;
            current += 1;
        }
        if current < *end && ch == DOT {
            if dot_count >= 3 || !at_least_one_char || current_value > 0xFF {
                return false;
            }
            dot_count += 1;
            at_least_one_char = false;
            current += 1;
            continue;
        }
        break;
    }
    if !at_least_one_char {
        return false;
    }
    if current < *end {
        // A delimiter ends the scan; with `notImplicitFile` false only a slash
        // does, and `:` `?` and `#` refuse the whole name.
        if ch == SLASH || ch == BACKSLASH {
            *end = current;
        } else {
            return false;
        }
    }
    match dot_count {
        0 => true,
        1 => current_value <= 0xFF_FFFF,
        2 => current_value <= 0xFFFF,
        3 => current_value <= 0xFF,
        _ => false,
    }
}

/// `IPv6AddressHelper.IsValid` (`IPv6AddressHelper.cs` 124–245), which assumes
/// the caller checked that the first character is `[`. `Some(length)` is the
/// `]` index plus one, as .NET's `out length` is.
///
/// Eight groups of 16-bit hex separated by `:`, a single `::` run, an optional
/// scope id after `%` restricted to `UriHelper.Unreserved`, and the last 32 bits
/// may be a canonical IPv4 address.
fn ipv6_is_valid(name: &[u16]) -> Option<usize> {
    // "Starting with a colon character is only valid if another colon follows."
    if name.len() < 3 || (name[1] == COLON && name[2] != COLON) {
        return None;
    }

    let mut sequence_count = 0usize;
    let mut sequence_length = 0usize;
    let mut have_compressor = false;
    let mut have_ipv4_address = false;
    let mut expecting_number = true;
    let mut last_sequence = 1usize;

    let mut i = 1usize;
    while i < name.len() {
        let c = name[i];
        if ascii_hex_digit(c) {
            sequence_length += 1;
            expecting_number = false;
            i += 1;
            continue;
        }
        if sequence_length > 4 {
            return None;
        }
        if sequence_length != 0 {
            sequence_count += 1;
            last_sequence = i - sequence_length;
        }

        match c {
            PERCENT => {
                // The scope id. The C# `goto case ']'` lands on the bracket
                // case when it finds the closing bracket, so that is the only
                // way out of this loop but a refusal.
                loop {
                    i += 1;
                    if i == name.len() {
                        return None;
                    }
                    if name[i] == RBRACKET {
                        return ipv6_ends(i, sequence_count, have_compressor, expecting_number);
                    }
                    if name[i] != PERCENT && !is_unreserved(name[i]) {
                        return None;
                    }
                }
            }
            RBRACKET => {
                return ipv6_ends(i, sequence_count, have_compressor, expecting_number);
            }
            COLON => {
                if i > 0 && name[i - 1] == COLON {
                    if have_compressor {
                        // Only one `::` run per address.
                        return None;
                    }
                    have_compressor = true;
                    expecting_number = false;
                } else {
                    expecting_number = true;
                }
            }
            DOT => {
                if have_ipv4_address {
                    return None;
                }
                // The tail is a canonical IPv4 address. .NET sets
                // `i = name.Length` and slices from `lastSequence`, which is
                // the rest of the name.
                let mut tail = name.len();
                if ipv4_is_valid_canonical(name, last_sequence, &mut tail) {
                    sequence_count += 1;
                    have_ipv4_address = true;
                    // `--i` then the loop's `++i`, and `sequenceLength = 0`.
                    i = tail;
                    sequence_length = 0;
                    continue;
                }
                return None;
            }
            _ => return None,
        }
        sequence_length = 0;
        i += 1;
    }
    None
}

/// The `']'` case: the address ends here, and it is valid only when a number
/// was expected to be missing and the group count is right — strictly fewer
/// than eight with a `::` run, exactly eight without one.
fn ipv6_ends(
    i: usize,
    sequence_count: usize,
    have_compressor: bool,
    expecting_number: bool,
) -> Option<usize> {
    const EXPECTED_SEQUENCE_COUNT: usize = 8;
    if !expecting_number
        && (if have_compressor {
            sequence_count < EXPECTED_SEQUENCE_COUNT
        } else {
            sequence_count == EXPECTED_SEQUENCE_COUNT
        })
    {
        return Some(i + 1);
    }
    None
}

/// `HexConverter.FromChar`: 0 to 15, or `None` for a character that is not a
/// hex digit. The IPv4 scan breaks on that, as `digit >= base` does for 0xFF.
fn hex_value(c: u16) -> Option<u8> {
    match c {
        0x30..=0x39 => Some(u8::try_from(c - ZERO).ok()?),
        0x41..=0x46 => Some(u8::try_from(c - 0x41).ok()? + 10),
        0x61..=0x66 => Some(u8::try_from(c - 0x61).ok()? + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::HostNameType;
    use super::check_host_name;
    use super::domain_length;

    /// `Uri.CheckHostName` takes a UTF-16 string, so the code units are what the
    /// port sees: an astral code point is two of them.
    fn host(text: &str) -> Option<HostNameType> {
        check_host_name(&text.encode_utf16().collect::<Vec<u16>>())
    }

    /// One `HOST` row of the probe log: the probe's label, the name as the
    /// UTF-16 code units .NET counts, and the answer the runtime gave.
    struct ProbeRow {
        label: String,
        name: Vec<u16>,
        answer: String,
    }

    /// Every `HOST` row of `fixtures/grid/host-names.txt`, the recording
    /// `Uri.CheckHostName` made on .NET 10.0.15. The port's accept and refuse
    /// sets are read from that file rather than transcribed from it, so a
    /// reviewer reads the expected values and the test compares every one.
    ///
    /// A row is `HOST <label> [<hex>] <answer> <utf-16 length>` and the empty
    /// name carries no hex field, so the answer and the length are read from the
    /// right and never depend on the label's shape. Each name's UTF-16 length is
    /// checked against the row's own count, which is what catches a name this
    /// port decoding differently from the probe; the `RUNTIME` and `ENUM` lines
    /// are checked because the expected values belong to that runtime and to
    /// that enum, and the port has no `Basic` variant.
    fn probe_rows() -> Vec<ProbeRow> {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/grid/host-names.txt");
        let text = std::fs::read_to_string(&path).expect("the probe log");
        let mut declared = None;
        let mut rows = Vec::new();
        for (number, line) in text.lines().enumerate() {
            let line = line.trim_end();
            if line.is_empty() {
                continue;
            }
            let fields: Vec<&str> = line.split(' ').filter(|field| !field.is_empty()).collect();
            let at = number + 1;
            match fields[0] {
                "RUNTIME" => assert_eq!(fields[1], "10.0.15", "line {at}: the probe's runtime"),
                "ENUM" => assert_eq!(
                    fields[1], "Unknown=0,Basic=1,Dns=2,IPv4=3,IPv6=4",
                    "line {at}: the runtime's enum"
                ),
                "ROWS" => declared = fields[1].parse::<usize>().ok(),
                "HOST" => rows.push(probe_row(line, &fields)),
                other => panic!("line {at}: the probe log carries {other}"),
            }
        }
        let declared = declared.expect("the log's ROWS line");
        assert_eq!(rows.len(), declared, "the log's HOST rows");
        rows
    }

    /// One row, with its hex name decoded and its length checked.
    fn probe_row(line: &str, fields: &[&str]) -> ProbeRow {
        assert!(
            matches!(fields.len(), 4 | 5),
            "{line}: a row is a label, a hex name, an answer and a length"
        );
        let answer = fields[fields.len() - 2];
        let length: usize = fields[fields.len() - 1].parse().expect("the row's length");
        let hex = if fields.len() == 5 { fields[2] } else { "" };
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).expect("a hex pair"))
            .collect();
        let name = String::from_utf8(bytes).expect("the row's UTF-8");
        let units: Vec<u16> = name.encode_utf16().collect();
        assert_eq!(
            units.len(),
            length,
            "{line}: the recorded length is not the name's in UTF-16 units"
        );
        ProbeRow {
            label: fields[1].to_owned(),
            name: units,
            answer: answer.to_owned(),
        }
    }

    /// Every row of the probe log against the port, which is the whole of the
    /// host gate's evidence. `Unknown` is the answer `RegionURI.cs` 254–259
    /// refuses; `Dns`, `IPv4` and `IPv6` are the three it accepts, and the
    /// answer says which branch answered.
    #[test]
    fn the_accept_set_is_the_pins() {
        let rows = probe_rows();
        let mut refused = 0usize;
        let mut dns = 0usize;
        let mut ipv4 = 0usize;
        let mut ipv6 = 0usize;
        for row in &rows {
            let got = check_host_name(&row.name);
            match row.answer.as_str() {
                "Unknown" => {
                    refused += 1;
                    assert_eq!(got, None, "{}: the pin refuses this host", row.label);
                }
                "Dns" => {
                    dns += 1;
                    assert_eq!(
                        got,
                        Some(HostNameType::Dns),
                        "{}: the port answers",
                        row.label
                    );
                }
                "IPv4" => {
                    ipv4 += 1;
                    assert_eq!(
                        got,
                        Some(HostNameType::Ipv4),
                        "{}: the port answers",
                        row.label
                    );
                }
                "IPv6" => {
                    ipv6 += 1;
                    assert_eq!(
                        got,
                        Some(HostNameType::Ipv6),
                        "{}: the port answers",
                        row.label
                    );
                }
                other => panic!("{}: the probe answered {other}", row.label),
            }
        }
        // A recording that answered one type everywhere would pass the loop above
        // and prove nothing about the other two branches, so each of the four
        // counts has to be non-zero and together they have to be all of them.
        assert!(
            dns > 0 && ipv4 > 0 && ipv6 > 0 && refused > 0,
            "{dns} dns, {ipv4} ipv4, {ipv6} ipv6 and {refused} refused of {}",
            rows.len()
        );
        assert_eq!(dns + ipv4 + ipv6 + refused, rows.len());
    }

    /// The single-character sweeps, which is where the 63-unit label cutoff comes
    /// from rather than a guess at it. Each family stops at the first `n` the
    /// probe answered `Unknown`, and the charge is four for the `xn--` prefix
    /// plus one per code unit above 0xFF, counted in UTF-16 units: 63 for ASCII
    /// and U+00E9, 29 for U+0430 and U+4E2D, and 14 for U+1D11E, which is two
    /// units of more than 0xFF per character.
    #[test]
    fn the_label_cutoff_is_the_ace_charge() {
        let families = [('a', 63), ('\u{e9}', 59), ('\u{430}', 29), ('\u{4e2d}', 29)];
        for (ch, last_accepted) in families {
            let last = ch.to_string().repeat(last_accepted);
            assert_eq!(
                host(&last),
                Some(HostNameType::Dns),
                "U+{:04X} x{} is a host",
                ch as u32,
                last_accepted
            );
            let first_refused = ch.to_string().repeat(last_accepted + 1);
            assert_eq!(
                host(&first_refused),
                None,
                "U+{:04X} x{} is not a host",
                ch as u32,
                last_accepted + 1
            );
        }
        let musical = "\u{1d11e}";
        assert_eq!(host(&musical.repeat(14)), Some(HostNameType::Dns));
        assert_eq!(host(&musical.repeat(15)), None);
    }

    /// The strict run answers a dotted ASCII name itself: the pin's
    /// `s_validChars` holds the full stop, so the two runs agree on the name
    /// and the strict answer arrives first. A name with a character outside
    /// the strict set still answers `None` here and leaves the IRI run its
    /// work. The 457-row recording cannot see which branch a name answers
    /// from, because both runs answer `Dns` for the same names, so the
    /// branches are asserted directly.
    #[test]
    fn the_strict_run_answers_a_dotted_name_itself() {
        let dotted: Vec<u16> = "probe.example.com".encode_utf16().collect();
        assert_eq!(domain_length(&dotted, false), Some(dotted.len()));
        assert_eq!(domain_length(&dotted, true), Some(dotted.len()));
        let spaced: Vec<u16> = "probe example.com".encode_utf16().collect();
        assert_eq!(domain_length(&spaced, false), None);
    }
}
