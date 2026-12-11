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
// accept set is docs/found/Q29d.md.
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
//! older .NET inverts the whole gate, because `Basic` is the DNS answer there;
//! the probe in docs/found/Q29d.md records it.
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
/// `_` and `.`. Everything else is outside the strict set.
fn is_strict_char(c: u16) -> bool {
    matches!(c, 0x2D | 0x30..=0x39 | 0x41..=0x5A | 0x5F | 0x61..=0x7A)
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

    /// `Uri.CheckHostName` takes a UTF-16 string, so the code units are what the
    /// port sees: an astral code point is two of them.
    fn host(text: &str) -> Option<HostNameType> {
        check_host_name(&text.encode_utf16().collect::<Vec<u16>>())
    }

    /// Every `HOST` line of the probe log this file was generated from,
    /// sorted by answer and label. The verdict is `Uri.CheckHostName` on
    /// .NET 10.0.15; `Unknown` is the answer `RegionURI.cs` 254–259 refuses.
    fn accepted_hosts() -> Vec<(&'static str, String, HostNameType)> {
        vec![
        ("first-1a", "1a".to_owned(), HostNameType::Dns),
        ("first-A", "A".to_owned(), HostNameType::Dns),
        ("first-a", "a".to_owned(), HostNameType::Dns),
        ("first-a-dash", "a-".to_owned(), HostNameType::Dns),
        ("first-a-dash-dot", "a-.b".to_owned(), HostNameType::Dns),
        ("first-a-dash2-b", "a--b".to_owned(), HostNameType::Dns),
        ("first-a-dot-b-dash-c", "a.b-c_d".to_owned(), HostNameType::Dns),
        ("first-a-us", "a_".to_owned(), HostNameType::Dns),
        ("first-a-us-dot", "a_.b".to_owned(), HostNameType::Dns),
        ("first-a-us2-b", "a__b".to_owned(), HostNameType::Dns),
        ("first-a1", "a1".to_owned(), HostNameType::Dns),
        ("ipv4-five-ones", "1.1.1.1.1".to_owned(), HostNameType::Dns),
        ("ipv4-five-parts", "1.2.3.4.5".to_owned(), HostNameType::Dns),
        ("ipv4-hex-only", "0x".to_owned(), HostNameType::Dns),
        ("ipv4-hex-over", "0x100.0.0.1".to_owned(), HostNameType::Dns),
        ("ipv4-last-over", "1.2.3.256".to_owned(), HostNameType::Dns),
        ("ipv4-over-255", "256.0.0.1".to_owned(), HostNameType::Dns),
        ("ipv4-trailing-dot", "1.2.3.".to_owned(), HostNameType::Dns),
        ("iri-a-combining", "a\u{301}b".to_owned(), HostNameType::Dns),
        ("iri-a-e9", "a.\u{e9}".to_owned(), HostNameType::Dns),
        ("iri-c9-domain", "\u{c9}.example".to_owned(), HostNameType::Dns),
        ("iri-combining-first", "\u{301}b".to_owned(), HostNameType::Dns),
        ("iri-e1", "\u{e1}".to_owned(), HostNameType::Dns),
        ("iri-e9-domain", "\u{e9}.example".to_owned(), HostNameType::Dns),
        ("iri-e9-dot-c9", "\u{e9}.\u{c9}".to_owned(), HostNameType::Dns),
        ("iri-fc-nicode", "\u{fc}nicode".to_owned(), HostNameType::Dns),
        ("iri-fullwidth-dots", "\u{ff11}.\u{ff12}.\u{ff13}".to_owned(), HostNameType::Dns),
        ("iri-fullwidth-letters", "\u{ff41}\u{ff42}".to_owned(), HostNameType::Dns),
        ("iri-fullwidth-stop", "a\u{ff0e}b".to_owned(), HostNameType::Dns),
        ("iri-halfwidth-dot", "a\u{ff61}b".to_owned(), HostNameType::Dns),
        ("iri-ideographic-dot", "a\u{3002}b".to_owned(), HostNameType::Dns),
        ("label-63", "\u{61}".repeat(63), HostNameType::Dns),
        ("label-63-dot-63", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".to_owned(), HostNameType::Dns),
        ("label-a-b-c-d-e", "a.b.c.d.e".to_owned(), HostNameType::Dns),
        ("label-a-dot", "a.".to_owned(), HostNameType::Dns),
        ("label-a-dot-b", "a.b".to_owned(), HostNameType::Dns),
        ("label-ab-dot", "ab.".to_owned(), HostNameType::Dns),
        ("label-cjk-29", "\u{4e2d}".repeat(29), HostNameType::Dns),
        ("label-cyr-29", "\u{430}".repeat(29), HostNameType::Dns),
        ("label-e9-59", "\u{e9}".repeat(59), HostNameType::Dns),
        ("label-musical-14", "\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}".to_owned(), HostNameType::Dns),
        ("label-two-61", "ab.aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_owned(), HostNameType::Dns),
        ("label-two-62", "ab.aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_owned(), HostNameType::Dns),
        ("name-abc", "A.B.C".to_owned(), HostNameType::Dns),
        ("name-ace", "xn--80ak6aa92e".to_owned(), HostNameType::Dns),
        ("name-ace-domain", "xn--bcher-kva.example".to_owned(), HostNameType::Dns),
        ("name-ex-dash", "ex--ample.com".to_owned(), HostNameType::Dns),
        ("name-host-name", "host-name.example.com".to_owned(), HostNameType::Dns),
        ("name-localhost", "localhost".to_owned(), HostNameType::Dns),
        ("name-localhost-upper", "LOCALHOST".to_owned(), HostNameType::Dns),
        ("name-osgrid", "osgrid.org".to_owned(), HostNameType::Dns),
        ("name-osgrid-dot", "osgrid.org.".to_owned(), HostNameType::Dns),
        ("name-osgrid-mixed", "OsGrid.ORG".to_owned(), HostNameType::Dns),
        ("sweep-ascii-1", "a".to_owned(), HostNameType::Dns),
        ("sweep-ascii-10", "aaaaaaaaaa".to_owned(), HostNameType::Dns),
        ("sweep-ascii-11", "aaaaaaaaaaa".to_owned(), HostNameType::Dns),
        ("sweep-ascii-12", "aaaaaaaaaaaa".to_owned(), HostNameType::Dns),
        ("sweep-ascii-13", "aaaaaaaaaaaaa".to_owned(), HostNameType::Dns),
        ("sweep-ascii-14", "aaaaaaaaaaaaaa".to_owned(), HostNameType::Dns),
        ("sweep-ascii-15", "aaaaaaaaaaaaaaa".to_owned(), HostNameType::Dns),
        ("sweep-ascii-16", "\u{61}".repeat(16), HostNameType::Dns),
        ("sweep-ascii-17", "\u{61}".repeat(17), HostNameType::Dns),
        ("sweep-ascii-18", "\u{61}".repeat(18), HostNameType::Dns),
        ("sweep-ascii-19", "\u{61}".repeat(19), HostNameType::Dns),
        ("sweep-ascii-2", "aa".to_owned(), HostNameType::Dns),
        ("sweep-ascii-20", "\u{61}".repeat(20), HostNameType::Dns),
        ("sweep-ascii-21", "\u{61}".repeat(21), HostNameType::Dns),
        ("sweep-ascii-22", "\u{61}".repeat(22), HostNameType::Dns),
        ("sweep-ascii-23", "\u{61}".repeat(23), HostNameType::Dns),
        ("sweep-ascii-24", "\u{61}".repeat(24), HostNameType::Dns),
        ("sweep-ascii-25", "\u{61}".repeat(25), HostNameType::Dns),
        ("sweep-ascii-26", "\u{61}".repeat(26), HostNameType::Dns),
        ("sweep-ascii-27", "\u{61}".repeat(27), HostNameType::Dns),
        ("sweep-ascii-28", "\u{61}".repeat(28), HostNameType::Dns),
        ("sweep-ascii-29", "\u{61}".repeat(29), HostNameType::Dns),
        ("sweep-ascii-3", "aaa".to_owned(), HostNameType::Dns),
        ("sweep-ascii-30", "\u{61}".repeat(30), HostNameType::Dns),
        ("sweep-ascii-31", "\u{61}".repeat(31), HostNameType::Dns),
        ("sweep-ascii-32", "\u{61}".repeat(32), HostNameType::Dns),
        ("sweep-ascii-33", "\u{61}".repeat(33), HostNameType::Dns),
        ("sweep-ascii-34", "\u{61}".repeat(34), HostNameType::Dns),
        ("sweep-ascii-35", "\u{61}".repeat(35), HostNameType::Dns),
        ("sweep-ascii-36", "\u{61}".repeat(36), HostNameType::Dns),
        ("sweep-ascii-37", "\u{61}".repeat(37), HostNameType::Dns),
        ("sweep-ascii-38", "\u{61}".repeat(38), HostNameType::Dns),
        ("sweep-ascii-39", "\u{61}".repeat(39), HostNameType::Dns),
        ("sweep-ascii-4", "aaaa".to_owned(), HostNameType::Dns),
        ("sweep-ascii-40", "\u{61}".repeat(40), HostNameType::Dns),
        ("sweep-ascii-41", "\u{61}".repeat(41), HostNameType::Dns),
        ("sweep-ascii-42", "\u{61}".repeat(42), HostNameType::Dns),
        ("sweep-ascii-43", "\u{61}".repeat(43), HostNameType::Dns),
        ("sweep-ascii-44", "\u{61}".repeat(44), HostNameType::Dns),
        ("sweep-ascii-45", "\u{61}".repeat(45), HostNameType::Dns),
        ("sweep-ascii-46", "\u{61}".repeat(46), HostNameType::Dns),
        ("sweep-ascii-47", "\u{61}".repeat(47), HostNameType::Dns),
        ("sweep-ascii-48", "\u{61}".repeat(48), HostNameType::Dns),
        ("sweep-ascii-49", "\u{61}".repeat(49), HostNameType::Dns),
        ("sweep-ascii-5", "aaaaa".to_owned(), HostNameType::Dns),
        ("sweep-ascii-50", "\u{61}".repeat(50), HostNameType::Dns),
        ("sweep-ascii-51", "\u{61}".repeat(51), HostNameType::Dns),
        ("sweep-ascii-52", "\u{61}".repeat(52), HostNameType::Dns),
        ("sweep-ascii-53", "\u{61}".repeat(53), HostNameType::Dns),
        ("sweep-ascii-54", "\u{61}".repeat(54), HostNameType::Dns),
        ("sweep-ascii-55", "\u{61}".repeat(55), HostNameType::Dns),
        ("sweep-ascii-56", "\u{61}".repeat(56), HostNameType::Dns),
        ("sweep-ascii-57", "\u{61}".repeat(57), HostNameType::Dns),
        ("sweep-ascii-58", "\u{61}".repeat(58), HostNameType::Dns),
        ("sweep-ascii-59", "\u{61}".repeat(59), HostNameType::Dns),
        ("sweep-ascii-6", "aaaaaa".to_owned(), HostNameType::Dns),
        ("sweep-ascii-60", "\u{61}".repeat(60), HostNameType::Dns),
        ("sweep-ascii-61", "\u{61}".repeat(61), HostNameType::Dns),
        ("sweep-ascii-62", "\u{61}".repeat(62), HostNameType::Dns),
        ("sweep-ascii-63", "\u{61}".repeat(63), HostNameType::Dns),
        ("sweep-ascii-7", "aaaaaaa".to_owned(), HostNameType::Dns),
        ("sweep-ascii-8", "aaaaaaaa".to_owned(), HostNameType::Dns),
        ("sweep-ascii-9", "aaaaaaaaa".to_owned(), HostNameType::Dns),
        ("sweep-cjk-4e2d-1", "\u{4e2d}".to_owned(), HostNameType::Dns),
        ("sweep-cjk-4e2d-10", "\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}".to_owned(), HostNameType::Dns),
        ("sweep-cjk-4e2d-11", "\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}".to_owned(), HostNameType::Dns),
        ("sweep-cjk-4e2d-12", "\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}".to_owned(), HostNameType::Dns),
        ("sweep-cjk-4e2d-13", "\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}".to_owned(), HostNameType::Dns),
        ("sweep-cjk-4e2d-14", "\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}".to_owned(), HostNameType::Dns),
        ("sweep-cjk-4e2d-15", "\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}".to_owned(), HostNameType::Dns),
        ("sweep-cjk-4e2d-16", "\u{4e2d}".repeat(16), HostNameType::Dns),
        ("sweep-cjk-4e2d-17", "\u{4e2d}".repeat(17), HostNameType::Dns),
        ("sweep-cjk-4e2d-18", "\u{4e2d}".repeat(18), HostNameType::Dns),
        ("sweep-cjk-4e2d-19", "\u{4e2d}".repeat(19), HostNameType::Dns),
        ("sweep-cjk-4e2d-2", "\u{4e2d}\u{4e2d}".to_owned(), HostNameType::Dns),
        ("sweep-cjk-4e2d-20", "\u{4e2d}".repeat(20), HostNameType::Dns),
        ("sweep-cjk-4e2d-21", "\u{4e2d}".repeat(21), HostNameType::Dns),
        ("sweep-cjk-4e2d-22", "\u{4e2d}".repeat(22), HostNameType::Dns),
        ("sweep-cjk-4e2d-23", "\u{4e2d}".repeat(23), HostNameType::Dns),
        ("sweep-cjk-4e2d-24", "\u{4e2d}".repeat(24), HostNameType::Dns),
        ("sweep-cjk-4e2d-25", "\u{4e2d}".repeat(25), HostNameType::Dns),
        ("sweep-cjk-4e2d-26", "\u{4e2d}".repeat(26), HostNameType::Dns),
        ("sweep-cjk-4e2d-27", "\u{4e2d}".repeat(27), HostNameType::Dns),
        ("sweep-cjk-4e2d-28", "\u{4e2d}".repeat(28), HostNameType::Dns),
        ("sweep-cjk-4e2d-29", "\u{4e2d}".repeat(29), HostNameType::Dns),
        ("sweep-cjk-4e2d-3", "\u{4e2d}\u{4e2d}\u{4e2d}".to_owned(), HostNameType::Dns),
        ("sweep-cjk-4e2d-4", "\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}".to_owned(), HostNameType::Dns),
        ("sweep-cjk-4e2d-5", "\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}".to_owned(), HostNameType::Dns),
        ("sweep-cjk-4e2d-6", "\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}".to_owned(), HostNameType::Dns),
        ("sweep-cjk-4e2d-7", "\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}".to_owned(), HostNameType::Dns),
        ("sweep-cjk-4e2d-8", "\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}".to_owned(), HostNameType::Dns),
        ("sweep-cjk-4e2d-9", "\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}".to_owned(), HostNameType::Dns),
        ("sweep-cyr-430-1", "\u{430}".to_owned(), HostNameType::Dns),
        ("sweep-cyr-430-10", "\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}".to_owned(), HostNameType::Dns),
        ("sweep-cyr-430-11", "\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}".to_owned(), HostNameType::Dns),
        ("sweep-cyr-430-12", "\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}".to_owned(), HostNameType::Dns),
        ("sweep-cyr-430-13", "\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}".to_owned(), HostNameType::Dns),
        ("sweep-cyr-430-14", "\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}".to_owned(), HostNameType::Dns),
        ("sweep-cyr-430-15", "\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}".to_owned(), HostNameType::Dns),
        ("sweep-cyr-430-16", "\u{430}".repeat(16), HostNameType::Dns),
        ("sweep-cyr-430-17", "\u{430}".repeat(17), HostNameType::Dns),
        ("sweep-cyr-430-18", "\u{430}".repeat(18), HostNameType::Dns),
        ("sweep-cyr-430-19", "\u{430}".repeat(19), HostNameType::Dns),
        ("sweep-cyr-430-2", "\u{430}\u{430}".to_owned(), HostNameType::Dns),
        ("sweep-cyr-430-20", "\u{430}".repeat(20), HostNameType::Dns),
        ("sweep-cyr-430-21", "\u{430}".repeat(21), HostNameType::Dns),
        ("sweep-cyr-430-22", "\u{430}".repeat(22), HostNameType::Dns),
        ("sweep-cyr-430-23", "\u{430}".repeat(23), HostNameType::Dns),
        ("sweep-cyr-430-24", "\u{430}".repeat(24), HostNameType::Dns),
        ("sweep-cyr-430-25", "\u{430}".repeat(25), HostNameType::Dns),
        ("sweep-cyr-430-26", "\u{430}".repeat(26), HostNameType::Dns),
        ("sweep-cyr-430-27", "\u{430}".repeat(27), HostNameType::Dns),
        ("sweep-cyr-430-28", "\u{430}".repeat(28), HostNameType::Dns),
        ("sweep-cyr-430-29", "\u{430}".repeat(29), HostNameType::Dns),
        ("sweep-cyr-430-3", "\u{430}\u{430}\u{430}".to_owned(), HostNameType::Dns),
        ("sweep-cyr-430-4", "\u{430}\u{430}\u{430}\u{430}".to_owned(), HostNameType::Dns),
        ("sweep-cyr-430-5", "\u{430}\u{430}\u{430}\u{430}\u{430}".to_owned(), HostNameType::Dns),
        ("sweep-cyr-430-6", "\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}".to_owned(), HostNameType::Dns),
        ("sweep-cyr-430-7", "\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}".to_owned(), HostNameType::Dns),
        ("sweep-cyr-430-8", "\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}".to_owned(), HostNameType::Dns),
        ("sweep-cyr-430-9", "\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}\u{430}".to_owned(), HostNameType::Dns),
        ("sweep-latin-e9-1", "\u{e9}".to_owned(), HostNameType::Dns),
        ("sweep-latin-e9-10", "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}".to_owned(), HostNameType::Dns),
        ("sweep-latin-e9-11", "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}".to_owned(), HostNameType::Dns),
        ("sweep-latin-e9-12", "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}".to_owned(), HostNameType::Dns),
        ("sweep-latin-e9-13", "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}".to_owned(), HostNameType::Dns),
        ("sweep-latin-e9-14", "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}".to_owned(), HostNameType::Dns),
        ("sweep-latin-e9-15", "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}".to_owned(), HostNameType::Dns),
        ("sweep-latin-e9-16", "\u{e9}".repeat(16), HostNameType::Dns),
        ("sweep-latin-e9-17", "\u{e9}".repeat(17), HostNameType::Dns),
        ("sweep-latin-e9-18", "\u{e9}".repeat(18), HostNameType::Dns),
        ("sweep-latin-e9-19", "\u{e9}".repeat(19), HostNameType::Dns),
        ("sweep-latin-e9-2", "\u{e9}\u{e9}".to_owned(), HostNameType::Dns),
        ("sweep-latin-e9-20", "\u{e9}".repeat(20), HostNameType::Dns),
        ("sweep-latin-e9-21", "\u{e9}".repeat(21), HostNameType::Dns),
        ("sweep-latin-e9-22", "\u{e9}".repeat(22), HostNameType::Dns),
        ("sweep-latin-e9-23", "\u{e9}".repeat(23), HostNameType::Dns),
        ("sweep-latin-e9-24", "\u{e9}".repeat(24), HostNameType::Dns),
        ("sweep-latin-e9-25", "\u{e9}".repeat(25), HostNameType::Dns),
        ("sweep-latin-e9-26", "\u{e9}".repeat(26), HostNameType::Dns),
        ("sweep-latin-e9-27", "\u{e9}".repeat(27), HostNameType::Dns),
        ("sweep-latin-e9-28", "\u{e9}".repeat(28), HostNameType::Dns),
        ("sweep-latin-e9-29", "\u{e9}".repeat(29), HostNameType::Dns),
        ("sweep-latin-e9-3", "\u{e9}\u{e9}\u{e9}".to_owned(), HostNameType::Dns),
        ("sweep-latin-e9-30", "\u{e9}".repeat(30), HostNameType::Dns),
        ("sweep-latin-e9-31", "\u{e9}".repeat(31), HostNameType::Dns),
        ("sweep-latin-e9-32", "\u{e9}".repeat(32), HostNameType::Dns),
        ("sweep-latin-e9-33", "\u{e9}".repeat(33), HostNameType::Dns),
        ("sweep-latin-e9-34", "\u{e9}".repeat(34), HostNameType::Dns),
        ("sweep-latin-e9-35", "\u{e9}".repeat(35), HostNameType::Dns),
        ("sweep-latin-e9-36", "\u{e9}".repeat(36), HostNameType::Dns),
        ("sweep-latin-e9-37", "\u{e9}".repeat(37), HostNameType::Dns),
        ("sweep-latin-e9-38", "\u{e9}".repeat(38), HostNameType::Dns),
        ("sweep-latin-e9-39", "\u{e9}".repeat(39), HostNameType::Dns),
        ("sweep-latin-e9-4", "\u{e9}\u{e9}\u{e9}\u{e9}".to_owned(), HostNameType::Dns),
        ("sweep-latin-e9-40", "\u{e9}".repeat(40), HostNameType::Dns),
        ("sweep-latin-e9-41", "\u{e9}".repeat(41), HostNameType::Dns),
        ("sweep-latin-e9-42", "\u{e9}".repeat(42), HostNameType::Dns),
        ("sweep-latin-e9-43", "\u{e9}".repeat(43), HostNameType::Dns),
        ("sweep-latin-e9-44", "\u{e9}".repeat(44), HostNameType::Dns),
        ("sweep-latin-e9-45", "\u{e9}".repeat(45), HostNameType::Dns),
        ("sweep-latin-e9-46", "\u{e9}".repeat(46), HostNameType::Dns),
        ("sweep-latin-e9-47", "\u{e9}".repeat(47), HostNameType::Dns),
        ("sweep-latin-e9-48", "\u{e9}".repeat(48), HostNameType::Dns),
        ("sweep-latin-e9-49", "\u{e9}".repeat(49), HostNameType::Dns),
        ("sweep-latin-e9-5", "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}".to_owned(), HostNameType::Dns),
        ("sweep-latin-e9-50", "\u{e9}".repeat(50), HostNameType::Dns),
        ("sweep-latin-e9-51", "\u{e9}".repeat(51), HostNameType::Dns),
        ("sweep-latin-e9-52", "\u{e9}".repeat(52), HostNameType::Dns),
        ("sweep-latin-e9-53", "\u{e9}".repeat(53), HostNameType::Dns),
        ("sweep-latin-e9-54", "\u{e9}".repeat(54), HostNameType::Dns),
        ("sweep-latin-e9-55", "\u{e9}".repeat(55), HostNameType::Dns),
        ("sweep-latin-e9-56", "\u{e9}".repeat(56), HostNameType::Dns),
        ("sweep-latin-e9-57", "\u{e9}".repeat(57), HostNameType::Dns),
        ("sweep-latin-e9-58", "\u{e9}".repeat(58), HostNameType::Dns),
        ("sweep-latin-e9-59", "\u{e9}".repeat(59), HostNameType::Dns),
        ("sweep-latin-e9-6", "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}".to_owned(), HostNameType::Dns),
        ("sweep-latin-e9-7", "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}".to_owned(), HostNameType::Dns),
        ("sweep-latin-e9-8", "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}".to_owned(), HostNameType::Dns),
        ("sweep-latin-e9-9", "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}".to_owned(), HostNameType::Dns),
        ("sweep-musical-1d11e-1", "\u{1d11e}".to_owned(), HostNameType::Dns),
        ("sweep-musical-1d11e-10", "\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}".to_owned(), HostNameType::Dns),
        ("sweep-musical-1d11e-11", "\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}".to_owned(), HostNameType::Dns),
        ("sweep-musical-1d11e-12", "\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}".to_owned(), HostNameType::Dns),
        ("sweep-musical-1d11e-13", "\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}".to_owned(), HostNameType::Dns),
        ("sweep-musical-1d11e-14", "\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}".to_owned(), HostNameType::Dns),
        ("sweep-musical-1d11e-2", "\u{1d11e}\u{1d11e}".to_owned(), HostNameType::Dns),
        ("sweep-musical-1d11e-3", "\u{1d11e}\u{1d11e}\u{1d11e}".to_owned(), HostNameType::Dns),
        ("sweep-musical-1d11e-4", "\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}".to_owned(), HostNameType::Dns),
        ("sweep-musical-1d11e-5", "\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}".to_owned(), HostNameType::Dns),
        ("sweep-musical-1d11e-6", "\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}".to_owned(), HostNameType::Dns),
        ("sweep-musical-1d11e-7", "\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}".to_owned(), HostNameType::Dns),
        ("sweep-musical-1d11e-8", "\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}".to_owned(), HostNameType::Dns),
        ("sweep-musical-1d11e-9", "\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}".to_owned(), HostNameType::Dns),
        ("ipv4-double-zero", "00.0.0.0".to_owned(), HostNameType::Ipv4),
        ("ipv4-hex-each", "0x1.0x2.0x3.0x4".to_owned(), HostNameType::Ipv4),
        ("ipv4-hex-full", "0x7f000001".to_owned(), HostNameType::Ipv4),
        ("ipv4-hex-full-upper", "0X7F000001".to_owned(), HostNameType::Ipv4),
        ("ipv4-hex-max", "0xFFFFFFFF".to_owned(), HostNameType::Ipv4),
        ("ipv4-hex-one", "0x1".to_owned(), HostNameType::Ipv4),
        ("ipv4-hex-three", "0x1.2.3".to_owned(), HostNameType::Ipv4),
        ("ipv4-hex-two", "0x1.2".to_owned(), HostNameType::Ipv4),
        ("ipv4-last-wide", "1.2.300".to_owned(), HostNameType::Ipv4),
        ("ipv4-lead-zero", "01.2.3.4".to_owned(), HostNameType::Ipv4),
        ("ipv4-lead-zero-2", "0.01.0.0".to_owned(), HostNameType::Ipv4),
        ("ipv4-loopback", "127.0.0.1".to_owned(), HostNameType::Ipv4),
        ("ipv4-max", "255.255.255.255".to_owned(), HostNameType::Ipv4),
        ("ipv4-mid-lead-zero", "1.02.3".to_owned(), HostNameType::Ipv4),
        ("ipv4-octal", "0177.0.0.1".to_owned(), HostNameType::Ipv4),
        ("ipv4-octal-10", "010.0.0.1".to_owned(), HostNameType::Ipv4),
        ("ipv4-one", "1".to_owned(), HostNameType::Ipv4),
        ("ipv4-three", "1.2.3".to_owned(), HostNameType::Ipv4),
        ("ipv4-two", "1.2".to_owned(), HostNameType::Ipv4),
        ("ipv4-zero", "0.0.0.0".to_owned(), HostNameType::Ipv4),
        ("ipv4-zero-one", "0".to_owned(), HostNameType::Ipv4),
        ("ipv6-bracketed", "[::1]".to_owned(), HostNameType::Ipv6),
        ("ipv6-bracketed-zero", "[::]".to_owned(), HostNameType::Ipv6),
        ("ipv6-compressed", "::1".to_owned(), HostNameType::Ipv6),
        ("ipv6-eight", "1:2:3:4:5:6:7:8".to_owned(), HostNameType::Ipv6),
        ("ipv6-eight-bracketed", "[1:2:3:4:5:6:7:8]".to_owned(), HostNameType::Ipv6),
        ("ipv6-ipv4-tail", "::ffff:1.2.3.4".to_owned(), HostNameType::Ipv6),
        ("ipv6-ipv4-tail-bracketed", "[::ffff:1.2.3.4]".to_owned(), HostNameType::Ipv6),
        ("ipv6-scope", "fe80::1%eth0".to_owned(), HostNameType::Ipv6),
        ("ipv6-scope-bracketed", "[fe80::1%eth0]".to_owned(), HostNameType::Ipv6),
        ("ipv6-scope-empty", "::1%".to_owned(), HostNameType::Ipv6),
        ("ipv6-zero", "::".to_owned(), HostNameType::Ipv6),
    ]
    }

    fn refused_hosts() -> Vec<(&'static str, String)> {
        vec![
        ("char-a-sp", "a b".to_owned()),
        ("char-amp", "a&b".to_owned()),
        ("char-at", "a@b".to_owned()),
        ("char-backtick", "a`b".to_owned()),
        ("char-bang", "a!b".to_owned()),
        ("char-bslash", "a\\b".to_owned()),
        ("char-caret", "a^b".to_owned()),
        ("char-colon", "a:b".to_owned()),
        ("char-comma", "a,b".to_owned()),
        ("char-dollar", "a$b".to_owned()),
        ("char-dquote", "a\"b".to_owned()),
        ("char-eq", "a=b".to_owned()),
        ("char-gt", "a>b".to_owned()),
        ("char-hash", "a#b".to_owned()),
        ("char-lbracket", "a[b".to_owned()),
        ("char-lparen", "a(b".to_owned()),
        ("char-lt", "a<b".to_owned()),
        ("char-pct", "a%b".to_owned()),
        ("char-pipe", "a|b".to_owned()),
        ("char-plus", "a+b".to_owned()),
        ("char-quest", "a?b".to_owned()),
        ("char-quote", "a'b".to_owned()),
        ("char-rbrace", "a}b".to_owned()),
        ("char-semi", "a;b".to_owned()),
        ("char-sp-a", "a b".to_owned()),
        ("char-star", "a*b".to_owned()),
        ("char-tilde", "a~b".to_owned()),
        ("empty", "".to_owned()),
        ("first-a-dot-dash", "a.-b".to_owned()),
        ("first-a-dot-us", "a._b".to_owned()),
        ("first-dash", "-".to_owned()),
        ("first-dash-a", "-a".to_owned()),
        ("first-dash-a-dot", "-a.b".to_owned()),
        ("first-dash2", "--".to_owned()),
        ("first-dash2-a", "--a".to_owned()),
        ("first-us-a", "_a".to_owned()),
        ("first-us2-a", "__a".to_owned()),
        ("ipv6-bracketed-extra", "[1:2:3:4:5:6:7:8]extra".to_owned()),
        ("ipv6-close", "::1]".to_owned()),
        ("ipv6-eight-trailing", "1:2:3:4:5:6:7:8 ".to_owned()),
        ("ipv6-empty-brackets", "[]".to_owned()),
        ("ipv6-letter", "[a]".to_owned()),
        ("ipv6-nine", "1:2:3:4:5:6:7:8:9".to_owned()),
        ("ipv6-open", "[::1".to_owned()),
        ("ipv6-seven", "1:2:3:4:5:6:7".to_owned()),
        ("label-1-dot2-2-3", "1..2.3".to_owned()),
        ("label-63-dot-64", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".to_owned()),
        ("label-64", "\u{61}".repeat(64)),
        ("label-a-dot2-b", "a..b".to_owned()),
        ("label-cjk-30", "\u{4e2d}".repeat(30)),
        ("label-cyr-30", "\u{430}".repeat(30)),
        ("label-dot", ".".to_owned()),
        ("label-dot-1-2-3", ".1.2.3".to_owned()),
        ("label-dot-ab", ".ab".to_owned()),
        ("label-dot2", "..".to_owned()),
        ("label-e9-60", "\u{e9}".repeat(60)),
        ("label-mixed-a-31-e9-32", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}".to_owned()),
        ("label-mixed-e9-32-a-31", "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_owned()),
        ("label-musical-15", "\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}".to_owned()),
        ("lead-space", " a".to_owned()),
        ("pad-del", "a\u{7f}b".to_owned()),
        ("pad-nl", "a\nb".to_owned()),
        ("pad-nul", "a\0b".to_owned()),
        ("pad-soh", "a\u{1}b".to_owned()),
        ("pad-space", "a b".to_owned()),
        ("pad-tab", "a\tb".to_owned()),
        ("space-word", "a b".to_owned()),
        ("sweep-ascii-64", "\u{61}".repeat(64)),
        ("sweep-ascii-65", "\u{61}".repeat(65)),
        ("sweep-ascii-66", "\u{61}".repeat(66)),
        ("sweep-ascii-67", "\u{61}".repeat(67)),
        ("sweep-ascii-68", "\u{61}".repeat(68)),
        ("sweep-ascii-69", "\u{61}".repeat(69)),
        ("sweep-ascii-70", "\u{61}".repeat(70)),
        ("sweep-cjk-4e2d-30", "\u{4e2d}".repeat(30)),
        ("sweep-cjk-4e2d-31", "\u{4e2d}".repeat(31)),
        ("sweep-cjk-4e2d-32", "\u{4e2d}".repeat(32)),
        ("sweep-cjk-4e2d-33", "\u{4e2d}".repeat(33)),
        ("sweep-cjk-4e2d-34", "\u{4e2d}".repeat(34)),
        ("sweep-cjk-4e2d-35", "\u{4e2d}".repeat(35)),
        ("sweep-cjk-4e2d-36", "\u{4e2d}".repeat(36)),
        ("sweep-cjk-4e2d-37", "\u{4e2d}".repeat(37)),
        ("sweep-cjk-4e2d-38", "\u{4e2d}".repeat(38)),
        ("sweep-cjk-4e2d-39", "\u{4e2d}".repeat(39)),
        ("sweep-cjk-4e2d-40", "\u{4e2d}".repeat(40)),
        ("sweep-cjk-4e2d-41", "\u{4e2d}".repeat(41)),
        ("sweep-cjk-4e2d-42", "\u{4e2d}".repeat(42)),
        ("sweep-cjk-4e2d-43", "\u{4e2d}".repeat(43)),
        ("sweep-cjk-4e2d-44", "\u{4e2d}".repeat(44)),
        ("sweep-cjk-4e2d-45", "\u{4e2d}".repeat(45)),
        ("sweep-cjk-4e2d-46", "\u{4e2d}".repeat(46)),
        ("sweep-cjk-4e2d-47", "\u{4e2d}".repeat(47)),
        ("sweep-cjk-4e2d-48", "\u{4e2d}".repeat(48)),
        ("sweep-cjk-4e2d-49", "\u{4e2d}".repeat(49)),
        ("sweep-cjk-4e2d-50", "\u{4e2d}".repeat(50)),
        ("sweep-cjk-4e2d-51", "\u{4e2d}".repeat(51)),
        ("sweep-cjk-4e2d-52", "\u{4e2d}".repeat(52)),
        ("sweep-cjk-4e2d-53", "\u{4e2d}".repeat(53)),
        ("sweep-cjk-4e2d-54", "\u{4e2d}".repeat(54)),
        ("sweep-cjk-4e2d-55", "\u{4e2d}".repeat(55)),
        ("sweep-cjk-4e2d-56", "\u{4e2d}".repeat(56)),
        ("sweep-cjk-4e2d-57", "\u{4e2d}".repeat(57)),
        ("sweep-cjk-4e2d-58", "\u{4e2d}".repeat(58)),
        ("sweep-cjk-4e2d-59", "\u{4e2d}".repeat(59)),
        ("sweep-cjk-4e2d-60", "\u{4e2d}".repeat(60)),
        ("sweep-cjk-4e2d-61", "\u{4e2d}".repeat(61)),
        ("sweep-cjk-4e2d-62", "\u{4e2d}".repeat(62)),
        ("sweep-cjk-4e2d-63", "\u{4e2d}".repeat(63)),
        ("sweep-cjk-4e2d-64", "\u{4e2d}".repeat(64)),
        ("sweep-cjk-4e2d-65", "\u{4e2d}".repeat(65)),
        ("sweep-cjk-4e2d-66", "\u{4e2d}".repeat(66)),
        ("sweep-cjk-4e2d-67", "\u{4e2d}".repeat(67)),
        ("sweep-cjk-4e2d-68", "\u{4e2d}".repeat(68)),
        ("sweep-cjk-4e2d-69", "\u{4e2d}".repeat(69)),
        ("sweep-cjk-4e2d-70", "\u{4e2d}".repeat(70)),
        ("sweep-cyr-430-30", "\u{430}".repeat(30)),
        ("sweep-cyr-430-31", "\u{430}".repeat(31)),
        ("sweep-cyr-430-32", "\u{430}".repeat(32)),
        ("sweep-cyr-430-33", "\u{430}".repeat(33)),
        ("sweep-cyr-430-34", "\u{430}".repeat(34)),
        ("sweep-cyr-430-35", "\u{430}".repeat(35)),
        ("sweep-cyr-430-36", "\u{430}".repeat(36)),
        ("sweep-cyr-430-37", "\u{430}".repeat(37)),
        ("sweep-cyr-430-38", "\u{430}".repeat(38)),
        ("sweep-cyr-430-39", "\u{430}".repeat(39)),
        ("sweep-cyr-430-40", "\u{430}".repeat(40)),
        ("sweep-cyr-430-41", "\u{430}".repeat(41)),
        ("sweep-cyr-430-42", "\u{430}".repeat(42)),
        ("sweep-cyr-430-43", "\u{430}".repeat(43)),
        ("sweep-cyr-430-44", "\u{430}".repeat(44)),
        ("sweep-cyr-430-45", "\u{430}".repeat(45)),
        ("sweep-cyr-430-46", "\u{430}".repeat(46)),
        ("sweep-cyr-430-47", "\u{430}".repeat(47)),
        ("sweep-cyr-430-48", "\u{430}".repeat(48)),
        ("sweep-cyr-430-49", "\u{430}".repeat(49)),
        ("sweep-cyr-430-50", "\u{430}".repeat(50)),
        ("sweep-cyr-430-51", "\u{430}".repeat(51)),
        ("sweep-cyr-430-52", "\u{430}".repeat(52)),
        ("sweep-cyr-430-53", "\u{430}".repeat(53)),
        ("sweep-cyr-430-54", "\u{430}".repeat(54)),
        ("sweep-cyr-430-55", "\u{430}".repeat(55)),
        ("sweep-cyr-430-56", "\u{430}".repeat(56)),
        ("sweep-cyr-430-57", "\u{430}".repeat(57)),
        ("sweep-cyr-430-58", "\u{430}".repeat(58)),
        ("sweep-cyr-430-59", "\u{430}".repeat(59)),
        ("sweep-cyr-430-60", "\u{430}".repeat(60)),
        ("sweep-cyr-430-61", "\u{430}".repeat(61)),
        ("sweep-cyr-430-62", "\u{430}".repeat(62)),
        ("sweep-cyr-430-63", "\u{430}".repeat(63)),
        ("sweep-cyr-430-64", "\u{430}".repeat(64)),
        ("sweep-cyr-430-65", "\u{430}".repeat(65)),
        ("sweep-cyr-430-66", "\u{430}".repeat(66)),
        ("sweep-cyr-430-67", "\u{430}".repeat(67)),
        ("sweep-cyr-430-68", "\u{430}".repeat(68)),
        ("sweep-cyr-430-69", "\u{430}".repeat(69)),
        ("sweep-cyr-430-70", "\u{430}".repeat(70)),
        ("sweep-latin-e9-60", "\u{e9}".repeat(60)),
        ("sweep-latin-e9-61", "\u{e9}".repeat(61)),
        ("sweep-latin-e9-62", "\u{e9}".repeat(62)),
        ("sweep-latin-e9-63", "\u{e9}".repeat(63)),
        ("sweep-latin-e9-64", "\u{e9}".repeat(64)),
        ("sweep-latin-e9-65", "\u{e9}".repeat(65)),
        ("sweep-latin-e9-66", "\u{e9}".repeat(66)),
        ("sweep-latin-e9-67", "\u{e9}".repeat(67)),
        ("sweep-latin-e9-68", "\u{e9}".repeat(68)),
        ("sweep-latin-e9-69", "\u{e9}".repeat(69)),
        ("sweep-latin-e9-70", "\u{e9}".repeat(70)),
        ("sweep-musical-1d11e-15", "\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}\u{1d11e}".to_owned()),
        ("sweep-musical-1d11e-16", "\u{1d11e}".repeat(16)),
        ("sweep-musical-1d11e-17", "\u{1d11e}".repeat(17)),
        ("sweep-musical-1d11e-18", "\u{1d11e}".repeat(18)),
        ("sweep-musical-1d11e-19", "\u{1d11e}".repeat(19)),
        ("sweep-musical-1d11e-20", "\u{1d11e}".repeat(20)),
        ("trail-space", "a ".to_owned()),
    ]
    }

    /// Every entry of both tables is one `HOST` row of the probe log
    /// `.scratch/tmp/probe/hostname2.txt`, generated by
    /// `.scratch/tmp/gen_host_table.py` from `Uri.CheckHostName` on .NET 10.0.15.
    /// The label is the probe's, so a failure names the row.
    ///
    /// `Unknown` is the answer `RegionURI.cs` 254–259 refuses; `Dns`, `IPv4` and
    /// `IPv6` are the three it accepts, and the type says which branch answered.
    /// The enum on this runtime is `Unknown=0, Basic=1, Dns=2, IPv4=3, IPv6=4`
    /// and `CheckHostName` never answers `Basic`, so the pin's `Basic` arm is
    /// dead here (probe log, `ENUM` line).
    #[test]
    fn the_accept_set_is_the_pins() {
        let accepted = accepted_hosts();
        let refused = refused_hosts();
        assert!(
            accepted.len() >= 100 && refused.len() >= 100,
            "the tables are empty: {} accepted, {} refused",
            accepted.len(),
            refused.len()
        );

        let mut dns = 0usize;
        let mut ipv4 = 0usize;
        let mut ipv6 = 0usize;
        for (label, text, want) in &accepted {
            assert_eq!(host(text), Some(*want), "{label}: {text:?}");
            match want {
                HostNameType::Dns => dns += 1,
                HostNameType::Ipv4 => ipv4 += 1,
                HostNameType::Ipv6 => ipv6 += 1,
            }
        }
        // A table that answered one type everywhere would pass the loop above
        // and prove nothing about the other two branches.
        assert!(
            dns > 0 && ipv4 > 0 && ipv6 > 0,
            "{dns} dns, {ipv4} ipv4, {ipv6} ipv6"
        );

        for (label, text) in &refused {
            assert_eq!(
                host(text),
                None,
                "{label}: {text:?} is not a host at the pin"
            );
        }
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
}
