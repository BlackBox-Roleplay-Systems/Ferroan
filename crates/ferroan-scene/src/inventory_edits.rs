// Copyright (c) InWorldz Halcyon Developers
// Copyright (c) Contributors, http://opensimulator.org/
//
// Ported from LSL_Api.cs
// Massively adapted by InWorldz, LLC in March 2011
//
// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// The source file carries both grants this notice lists: the Halcyon and
// OpenSimulator contributor lines at LSLSystemAPI.cs 2-3 and the BSD-3-Clause
// grant of 9-36, the Halcyon text in licenses/Halcyon.txt and the
// OpenSimulator text in licenses/OpenSimulator-BSD-3-Clause.txt (NOTICE.md).
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (llSetInventoryPermMask 5525-5556 with FullPerms 5558,
//      LSLPermToPermissionMask 5560-5571 and FixedCopyTransfer 5573-5574;
//      llRequestInventoryData 5880-5953 — the landmark walk 5887-5898, the
//      miss 5900-5905, the queued asset read 5912-5950 with its landmark
//      text parse 5919-5945 and its position fold 5941-5944)
//   Source/Phlox.ScriptEngine/SlConst.cs (MASK_BASE..MASK_NEXT 150-154,
//      PERM_ALL 204, PERM_COPY 205, PERM_MODIFY 206, PERM_MOVE 207 and
//      PERM_TRANSFER 208)
//   Source/OpenSim.Region.CoreModules/Framework/InventoryAccess/InventoryAccessModule.cs
//     (GenerateLandmark 304-313 — the landmark asset text a viewer's
//      CreateInventoryItem (305) makes for a new landmark, the writer of the
//      format `parse_landmark_text` below reads; Q911, P5.117)
//   at OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// This file was changed: the pin's `Vector3` is the OpenMetaverse one
// (`OpenMetaverse.Types` 1.2.9, the assembly the pin's own
// `Directory.Build.props` references), whose `ToString()` spells a position
// `<x, y, z>` with .NET's shortest-roundtrippable single and its own
// fixed-or-scientific decision; `dotnet_single` below is that formatter, and
// the threshold it uses was measured over .NET 10 rather than read off a
// source, as docs/found/Q448.md records. The landmark parse keeps the pin's
// line walk, its four- and two-part splits and its whole-document throw, and
// refuses a token .NET's `float.Parse` would refuse where Rust's would not.
// Q911's `generate_landmark_text` keeps the pin's format string line for
// line; its three float slots run through `dotnet_single`, because the pin's
// `String.Format(CultureInfo.InvariantCulture.NumberFormat, ...)` calls .NET's
// invariant `float.ToString()`, which is that formatter, and its UUID and
// handle slots are plain decimal in both languages.
// Ferroan changes:
// Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The inventory edits' ported rules (Q448, the P4.G6.2 row).
//!
//! Four things the row's four bodies need and the frame's handlers reach: the
//! landmark asset type number, the two permission converters
//! `llSetInventoryPermMask` runs, the landmark text the pin parses out of the
//! asset, and the `Vector3` spelling its `dataserver` answer carries. Each is
//! here rather than in `frame.rs` so a unit test can hold it without a scene,
//! and each cites the pin's own lines. Q911 (P5.117) added a fifth:
//! `generate_landmark_text`, the writer of the landmark asset text a viewer's
//! `CreateInventoryItem` makes for a new landmark, beside the parser that
//! reads it back.

use ferroan_types::{PERM_COPY, PERM_MODIFY, PERM_MOVE, PERM_TRANSFER};
use uuid::Uuid;

/// `AssetType.Landmark` (3): the asset type `llRequestInventoryData`'s walk
/// matches on (`kvp.Value.Type == (int)AssetType.Landmark`,
/// `LSLSystemAPI.cs` 5892 at Pin10). The number is read off the
/// `OpenMetaverse.Types` assembly the pin's harness links, as
/// `notice/q447-inventory-getters.md` already records it, and is the same 3
/// `InventoryType.Landmark` carries — the two enums are independent columns on
/// a task-inventory row (`objects.rs`'s `asset_type` and `inv_type`) and this
/// walk reads the **asset-type** one, as the pin's `.Type` does.
pub const ASSET_TYPE_LANDMARK: i32 = 3;

/// `SlConst.PERM_ALL` (204): 2147483647, the **LSL** permission constant
/// `LSLPermToPermissionMask` ANDs its argument against. It is not
/// `ferroan_types::PERM_ALL` (0x8e000), the object mask of the same name the
/// pin's `PermissionMask.All` carries (`Util.cs` 86) — the two share a name
/// and nothing else, and confusing them is the one way to get this converter
/// wrong.
const LSL_PERM_ALL: i32 = 0x7fff_ffff;

/// The four LSL bits the converter tests, as the `i32` the pin's argument is.
/// Each is `SlConst.cs` 205-208's number and `ferroan_types`' object bit of the
/// same name — Transfer 1<<13, Modify 1<<14, Copy 1<<15, Move 1<<19 — and all
/// four fit an `i32`, so the cast is exact.
const LSL_PERM_COPY: i32 = PERM_COPY as i32;
const LSL_PERM_MODIFY: i32 = PERM_MODIFY as i32;
const LSL_PERM_MOVE: i32 = PERM_MOVE as i32;
const LSL_PERM_TRANSFER: i32 = PERM_TRANSFER as i32;

/// `FullPerms = (uint)OpenSim.Framework.PermissionMask.All`
/// (`LSLSystemAPI.cs` 5558): 0x8e000, `ferroan_types::PERM_ALL`.
const FULL_PERMS: u32 = 0x8e000;

/// `FixedCopyTransfer` (`LSLSystemAPI.cs` 5573-5574): an item must stay
/// copyable or transferable, so a value carrying neither bit takes TRANSFER.
/// BASE, OWNER and NEXT run their argument through it; GROUP and EVERYONE do
/// not (5536, 5539, 5542, 5545, 5548).
#[must_use]
pub fn fixed_copy_transfer(value: i32) -> i32 {
    if value & (LSL_PERM_COPY | LSL_PERM_TRANSFER) == 0 {
        value | LSL_PERM_TRANSFER
    } else {
        value
    }
}

/// `LSLPermToPermissionMask` (`LSLSystemAPI.cs` 5560-5571): the LSL value
/// ANDed against `SlConst.PERM_ALL`, the whole of it answering the old word
/// OR'd with `PermissionMask.All`, and anything less clearing those four bits
/// from the old word and setting the four the LSL value names. The pin casts
/// the result to `uint` on assignment, and `as`-style wrapping is what Rust's
/// `i32` arithmetic here already does.
#[must_use]
pub fn lsl_perm_to_permission_mask(lslperm: i32, oldvalue: u32) -> u32 {
    let lslperm = lslperm & LSL_PERM_ALL;
    if lslperm == LSL_PERM_ALL {
        return oldvalue | FULL_PERMS;
    }
    let mut out = oldvalue & !FULL_PERMS;
    if lslperm & LSL_PERM_COPY != 0 {
        out |= PERM_COPY;
    }
    if lslperm & LSL_PERM_MODIFY != 0 {
        out |= PERM_MODIFY;
    }
    if lslperm & LSL_PERM_MOVE != 0 {
        out |= PERM_MOVE;
    }
    if lslperm & LSL_PERM_TRANSFER != 0 {
        out |= PERM_TRANSFER;
    }
    out
}

/// The landmark asset's text as the pin reads it (`LSLSystemAPI.cs`
/// 5919-5945): the position its `local_pos` line names, the region handle its
/// `region_handle` line names, and whether a token the pin's `float.Parse`
/// would have refused met one — that throw leaves the whole `try` block and
/// answers the empty string (5948), so a malformed position is the empty
/// answer and not a skip.
#[derive(Clone, Debug, PartialEq)]
pub enum LandmarkText {
    /// The two lines the pin reads, in the order the walk leaves them: a
    /// later line of the same kind replaces an earlier one, as the pin's
    /// assignments do, and `None` is a line the walk never met.
    Parsed {
        local_pos: Option<[f32; 3]>,
        region_handle: Option<u64>,
    },
    /// A `local_pos` line whose three tokens .NET would not parse. The pin's
    /// `float.Parse` throws inside the `try`, its `catch` posts the empty
    /// answer (5948), and nothing after the throwing line is read.
    Malformed,
}

/// The pin's landmark text walk (5922-5940): the asset's bytes decoded as
/// UTF-8 — .NET's `Encoding.UTF8.GetString` replaces an invalid sequence with
/// U+FFFD rather than throwing, which `from_utf8_lossy` does the same — split
/// on every `'\n'`, each line trimmed of Unicode whitespace on both ends, and
/// a line whose trimmed form starts with `local_pos` or `region_handle` read
/// by splitting on the single space character.
///
/// `Split(' ')` keeps empty entries, so `local_pos  1 2 3` (two spaces) is
/// five parts and is not the four the pin's length test asks for, and a line
/// that is only the keyword has one part and is not either. `region_handle`
/// is read with `ulong.TryParse`, which answers false on anything it will not
/// take and leaves the handle at zero — the pin's `out` parameter and its
/// initialiser agree — while `local_pos` is read with `float.Parse`, which
/// throws.
#[must_use]
pub fn parse_landmark_text(data: &[u8]) -> LandmarkText {
    let text = String::from_utf8_lossy(data);
    let mut local_pos: Option<[f32; 3]> = None;
    let mut region_handle: Option<u64> = None;
    for line in text.split('\n') {
        let trimmed = line.trim();
        // `StartsWith`, so a longer keyword is not the one read.
        if trimmed.starts_with("local_pos") {
            // `trimmed.Split(' ')` keeps empty entries, so the keyword's own
            // space is part of the count: four parts is the keyword plus three
            // coordinates, and a doubled space or a bare keyword is not four.
            let parts = trimmed.split(' ').collect::<Vec<_>>();
            if parts.len() == 4 {
                let mut coords = [0f32; 3];
                for (slot, token) in coords.iter_mut().zip(&parts[1..]) {
                    match dotnet_single_parse(token) {
                        Some(value) => *slot = value,
                        None => return LandmarkText::Malformed,
                    }
                }
                local_pos = Some(coords);
            }
        } else if trimmed.starts_with("region_handle") {
            let parts = trimmed.split(' ').collect::<Vec<_>>();
            if parts.len() == 2 {
                region_handle = dotnet_ulong_parse(parts[1]);
            }
        }
    }
    LandmarkText::Parsed {
        local_pos,
        region_handle,
    }
}

/// .NET's `float.Parse(token, CultureInfo.InvariantCulture)`, the three
/// numbers a `local_pos` line carries — the culture the pin names at 5931-5933
/// and the `NumberStyles.Float | NumberStyles.AllowThousands` that overload
/// uses. The name is the union and not either half, and the distinction is
/// measured and not recalled: at .NET SDK 10.0.114 carrying runtime 10.0.15 one
/// run answers the overload `"1,500"` → 1500 **and** `"1e5"` → 100000, which
/// `NumberStyles.Number` alone cannot (it excludes `AllowExponent`, so it
/// refuses `1e5`) and `NumberStyles.Float` alone cannot either (it excludes
/// `AllowThousands`, so it refuses `1,500`). The union allows leading and
/// trailing white, an optional sign, the digits, one decimal point, an optional
/// exponent, `NaN` and `Infinity` case-insensitively, **and a group
/// separator**: `"1,500"` parses to 1500 and so does the malformed `"1,5"`, to
/// 15. It refuses `INF`, `0x10`, `1_000`, the empty token, `"."` and `"1.2.3"`.
/// This port takes every one of those refusals and **not** the separator: a
/// comma malforms the walk and the answer is the empty text the pin's own
/// `catch` posts (5948). `docs/found/Q448.md` carries the whole measured table
/// and the decision. The token arrives already split on single spaces from a
/// trimmed line, so the white it could carry is only what a doubled space
/// leaves, and that shape never reaches four parts.
#[must_use]
pub fn dotnet_single_parse(token: &str) -> Option<f32> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (sign, body) = match trimmed.as_bytes().first() {
        Some(b'+') => (1f32, &trimmed[1..]),
        Some(b'-') => (-1f32, &trimmed[1..]),
        _ => (1f32, trimmed),
    };
    if eq_ignore_case(body, "NaN") {
        return Some(f32::NAN);
    }
    if eq_ignore_case(body, "Infinity") {
        return Some(sign * f32::INFINITY);
    }
    // One pass: the mantissa's digits and point, then at most one exponent
    // with an optional sign and at least one digit. A thousands or group
    // separator, an underscore and a hex prefix all fall out as refusals.
    let mut rebuilt = String::with_capacity(body.len() + 4);
    let mut exp_digits = String::new();
    let mut exp_sign = 1i32;
    let mut exp_signed = false;
    let mut in_exp = false;
    let mut saw_digit = false;
    for ch in body.chars() {
        if in_exp {
            // .NET's exponent grammar is `[eE][+-]?[0-9]+`: **one** optional
            // sign, then digits, then nothing. The first version of this arm took
            // `'+' => {}` unconditionally and `'-'` whenever no exponent digit had
            // been seen, so `1e++5`, `1e+-5`, `1e-+5` and `1e--5` all parsed here
            // where `float.Parse(token, CultureInfo.InvariantCulture)` throws
            // FormatException on each — a looser guess than the reference on
            // malformed input, and the kind the row's own table exists to refuse.
            // The guard is both clauses: `exp_digits.is_empty()` refuses a sign
            // after the first digit (`1e5+`) and `!exp_signed` refuses a second
            // sign (`1e++5`, `1e-+5`).
            match ch {
                '+' | '-' if !exp_signed && exp_digits.is_empty() => {
                    exp_signed = true;
                    if ch == '-' {
                        exp_sign = -1;
                    }
                }
                '0'..='9' => {
                    saw_digit = true;
                    exp_digits.push(ch);
                }
                _ => return None,
            }
            continue;
        }
        match ch {
            'e' | 'E' if saw_digit => in_exp = true,
            '0'..='9' => {
                saw_digit = true;
                rebuilt.push(ch);
            }
            '.' if !rebuilt.contains('.') => rebuilt.push(ch),
            _ => return None,
        }
    }
    if in_exp && !saw_digit {
        return None;
    }
    if in_exp {
        let exp: i32 = exp_digits
            .parse::<i32>()
            .ok()
            .and_then(|value| value.checked_mul(exp_sign))?;
        rebuilt.push('e');
        // Rust's own parser takes the sign, so a negative exponent needs none
        // of its own and a positive one is spelled as it came.
        rebuilt.push_str(&exp.to_string());
    }
    let value: f32 = rebuilt.parse().ok()?;
    Some(sign * value)
}

/// .NET's `ulong.TryParse(token, out handle)` with the default
/// `NumberStyles.Integer`: leading and trailing white, an optional `+`, and
/// ASCII digits that fit an unsigned 64-bit. Anything else — a `-`, an empty
/// token, a non-digit, an overflow — answers false and the pin's `out`
/// parameter leaves the handle at zero (5938).
#[must_use]
pub fn dotnet_ulong_parse(token: &str) -> Option<u64> {
    let trimmed = token.trim();
    let body = trimmed.strip_prefix('+').unwrap_or(trimmed);
    if body.is_empty() || !body.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    body.parse().ok()
}

fn eq_ignore_case(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .all(|(x, y)| x.eq_ignore_ascii_case(&y))
}

/// `Utils.LongToUInts(handle, out x, out y)` (measured against the pin's own
/// `OpenMetaverse.Types` 1.2.9): the high 32 bits then the low, which is the
/// inverse of `Util.UIntsToLong` and the pair `RegionInfo.RegionHandle` packs
/// (`RegionInfo.cs` 427-430).
#[must_use]
pub fn long_to_uints(handle: u64) -> (u32, u32) {
    ((handle >> 32) as u32, handle as u32)
}

/// The pin's position fold and its spelling: `pos += Vector3(x, y, 0) - here`
/// (5943) and `pos.ToString()` (5946), the OpenMetaverse `Vector3` whose
/// `ToString()` is `<x, y, z>`. `here` is the region's own corner,
/// `Vector3(World.RegionInfo.WorldLocX, World.RegionInfo.WorldLocY, 0)`
/// (5911), in world metres.
///
/// The three components are `f32` and the arithmetic is the pin's order: the
/// difference first, added to the parsed position. A handle of zero leaves the
/// position alone (5941), as the pin's test does.
#[must_use]
pub fn landmark_answer_text(parsed: &LandmarkText, here: [f32; 3]) -> Option<String> {
    let LandmarkText::Parsed {
        local_pos,
        region_handle,
    } = parsed
    else {
        return None;
    };
    let mut pos = local_pos.unwrap_or([0.0; 3]);
    if let Some(handle) = region_handle.filter(|handle| *handle != 0) {
        let (x, y) = long_to_uints(handle);
        let corner = [x as f32, y as f32, 0f32];
        pos = [
            pos[0] + (corner[0] - here[0]),
            pos[1] + (corner[1] - here[1]),
            pos[2] + (corner[2] - here[2]),
        ];
    }
    Some(format!(
        "<{}, {}, {}>",
        dotnet_single(pos[0]),
        dotnet_single(pos[1]),
        dotnet_single(pos[2])
    ))
}

/// `InventoryAccessModule.GenerateLandmark` (304–313 at Pin10): the landmark
/// asset text a viewer's `CreateInventoryItem` (305) makes when it asks for a
/// new landmark of the place where the avatar stands (205–222's branch calls
/// it at 207). The format string is the pin's line for line —
/// `Landmark version 2\nregion_id {0}\nlocal_pos {1} {2} {3}\nregion_handle
/// {4}\n` — and its five arguments are the presence's scene's
/// `RegionInfo.RegionID`, the presence's `AbsolutePosition` and the
/// presence's `RegionHandle`.
///
/// The three float slots run through [`dotnet_single`], because the pin's
/// `String.Format(CultureInfo.InvariantCulture.NumberFormat, ...)` calls .NET's
/// invariant `float.ToString()`, which is that formatter (`docs/found/
/// Q448.md` measured it). A region position never reaches the formatter's
/// scientific branch, but the formatter is the pin's and not an approximation
/// of it. The UUID and the handle are plain decimal in both languages: C#'s
/// `UUID.ToString()` is the `d` format Rust's `Display` spells the same, and
/// a `ulong` under that format carries no group separators.
///
/// The method's two `out` parameters are both `string.Empty` (306–307), so
/// the branch's `name = prefix + name; description += suffix;` (209–210) are
/// both no-ops and the text carries no prefix or suffix.
#[must_use]
pub fn generate_landmark_text(region_id: Uuid, position: [f32; 3], region_handle: u64) -> String {
    format!(
        "Landmark version 2\nregion_id {region_id}\nlocal_pos {} {} {}\nregion_handle {region_handle}\n",
        dotnet_single(position[0]),
        dotnet_single(position[1]),
        dotnet_single(position[2])
    )
}

/// .NET's `float.ToString()` under the invariant culture, the spelling
/// `Vector3.ToString()` puts in the `dataserver` answer.
///
/// Two rules, both measured at .NET SDK 10.0.114 carrying runtime 10.0.15
/// (docs/found/Q448.md): the
/// digits are the shortest decimal that reads back as the same single — which
/// is what Rust's own float formatting already produces — and the shape is
/// scientific exactly when the decimal exponent is below -4 or above 8, the
/// exponent spelled `E+09` or `E-05` with a sign and at least two digits, and
/// the mantissa carrying a decimal point only when it has more than one
/// digit. Non-finite values spell as .NET spells them: `NaN`, `Infinity` and
/// `-Infinity`.
#[must_use]
pub fn dotnet_single(value: f32) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "-Infinity".to_string()
        } else {
            "Infinity".to_string()
        };
    }
    // Rust's lower-expo prints the shortest roundtrippable mantissa and its
    // decimal exponent, `1.2345679e8`, which is the pair .NET decides with.
    let expo = format!("{:e}", value);
    let (sign, rest) = match expo.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", expo.as_str()),
    };
    let (mantissa, exp) = rest.split_once('e').unwrap_or((rest, "0"));
    let exp10: i32 = exp.parse().unwrap_or(0);
    // The mantissa's digits, with its point dropped: `1.2345679` -> `12345679`.
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    if !(-4..=8).contains(&exp10) {
        // Scientific: one digit, a point only when more follow, then E±nn.
        let head = &digits[..1];
        let tail = &digits[1..];
        let mantissa = if tail.is_empty() {
            head.to_string()
        } else {
            format!("{head}.{tail}")
        };
        let (sign_word, magnitude) = if exp10 < 0 {
            ('-', -exp10)
        } else {
            ('+', exp10)
        };
        format!("{sign}{mantissa}E{sign_word}{magnitude:02}")
    } else if exp10 < 0 {
        // 0.00012345: the point sits -exp10 places in front of the digits.
        format!("{sign}0.{}", "0".repeat((-exp10 - 1) as usize) + digits)
    } else {
        // `digits` is the mantissa's digits with its point dropped, so the
        // value is `digits` read as `d.ddd` times ten to `exp10` and the
        // integer part is the first `exp10 + 1` of them.
        let whole = exp10 as usize + 1;
        if digits.len() <= whole {
            // An integer: the digits and the zeros that put the point after
            // the last one.
            format!("{sign}{digits}{}", "0".repeat(whole - digits.len()))
        } else {
            format!(
                "{sign}{}.{}",
                &digits[..whole],
                digits[whole..].trim_end_matches('0')
            )
        }
    }
}

/// Landmark asset fetches the frame has admitted and the region's landmark
/// worker has not taken yet. The channel is bounded by this number and the
/// frame's `try_send` refusal reports `region.landmark-fetch-jobs`; the pin's
/// own queue is the process thread pool, which has no bound
/// (`LSLSystemAPI.cs` 5912).
pub const LANDMARK_JOBS: usize = 16;

/// The most bytes one fetched landmark asset may run to before the frame walks
/// it. The asset body is bounded before the region's worker reads it —
/// `asset.remote-body`, 16 MiB, `crates/ferroan-region/src/remote_asset.rs`'s
/// `read_limited` — and this is a bound on a different quantity: the work the
/// **frame thread** takes on. The pin runs its walk inside the queued body
/// (`LSLSystemAPI.cs` 5913-5950) on the process thread pool and caps nothing;
/// Ferroan's frame thread does no I/O and answers every script (D39), so
/// [`parse_landmark_text`] and the `String::from_utf8_lossy` copy before it run
/// there. A body past the ceiling is not walked: `TerrainFrame::landmark_fetched`
/// refuses it under `region.landmark-text-bytes` and posts the empty text, which
/// is the answer the pin's null-asset branch posts (5917) and the one its `catch`
/// posts for a token .NET's parser would have refused (5948), so the script's
/// observables do not move under the refusal. The ceiling is 400 times the
/// longest text a viewer writes — the pin's walk reads four lines.
pub const LANDMARK_TEXT_BYTES: usize = 64 * 1024;

/// One admitted asset fetch the frame owes an answer for (Q448's door, Q482e's
/// second caller). The job rides back with the answer, so the frame never
/// re-resolves what the call resolved — the rule `NotecardJob`'s doc states and
/// the notecard drive follows.
///
/// The door reads an asset by identifier and carries no landmark assumption:
/// the worker fetches whatever [`Self::asset`] names and the frame decides what
/// the answer is for, which is [`Self::ask`]. The two legs that reach it want
/// different things back, and one queue serves both under
/// `region.landmark-fetch-jobs`. The names stay the ones Q448 gave them —
/// `crates/ferroan-region/entries/landmark-fetch-worker-p4-g6-2-q448.md` is
/// that row's record and not this one's to edit — so the door reads narrower
/// than it is, and `crates/ferroan-scene/entries/landmark-asset-q482e.md`
/// carries the second caller.
#[derive(Clone, Debug, PartialEq)]
pub struct LandmarkJob {
    /// The item's asset id: `landmark.AssetID` for the dataserver walk (5908),
    /// the same column for a teleport leg's landmark item (`LSLSystemAPI.cs`
    /// 4621 at Pin10).
    pub asset: Uuid,
    /// The asking script's item, the fan-out's asker and the shout's recipient.
    pub asker: Uuid,
    /// The part the asking script belongs to, which the fan-out walks.
    pub asker_part: u32,
    /// The name the call asked for, for the log line a refusal carries and for
    /// the miss's shout.
    pub name: String,
    /// What the answer is for.
    pub ask: LandmarkAsk,
}

/// Which leg an admitted fetch answers, and so what its answer must carry.
#[derive(Clone, Debug, PartialEq)]
pub enum LandmarkAsk {
    /// `llRequestInventoryData` (Q448): the query key the call answered,
    /// compact, which the dataserver fan-out posts the text against.
    Dataserver { query: [u8; 16] },
    /// `llTeleportAgent`'s landmark leg (Q482e): the agent to move, and the
    /// look-at direction the script passed. The pin reads the agent off the
    /// presence `SlTeleportTarget` resolved and the look-at off its own
    /// argument (`LSLSystemAPI.cs` 4599 and 4634); the frame holds both, and
    /// the presence is re-checked after the read the way `Scene.cs` 5461-5463
    /// re-checks it.
    Teleport { agent: Uuid, look_at: [f32; 3] },
}

/// What the region's landmark worker fetched. `Missing` is
/// `World.AssetService.Get` answering null, an outage included (5916-5917),
/// and the pin's answer for it differs by leg: the empty text for
/// `llRequestInventoryData` (5917), and the miss's shout for the teleport leg,
/// whose own guard is `asset?.Data != null && asset.Data.Length > 0`
/// (`LSLSystemAPI.cs` 4622).
#[derive(Clone, Debug, PartialEq)]
pub enum LandmarkFetch {
    /// The asset's own type code and its bytes.
    ///
    /// The type code rides with them because the teleport leg type-checks the
    /// asset as well as the inventory item it found — `asset.Type ==
    /// (sbyte)AssetType.Landmark` (4622) — and an item of the right name and
    /// the wrong asset type is the pin's miss, not its hit. The dataserver
    /// walk type-checks the item and not the asset: its own scan matches the
    /// item's type and name together (5892) and then parses whatever bytes come
    /// back.
    Data { type_code: i8, data: Vec<u8> },
    /// No asset.
    Missing,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `FixedCopyTransfer` (5573-5574): a value carrying neither copy nor
    /// transfer takes transfer, and one carrying either is left alone —
    /// including a negative one, whose sign bit the pin's `int` keeps.
    #[test]
    fn fixed_copy_transfer_keeps_a_value_that_is_already_copyable_or_transferable() {
        assert_eq!(fixed_copy_transfer(0), PERM_TRANSFER as i32);
        assert_eq!(fixed_copy_transfer(PERM_COPY as i32), PERM_COPY as i32);
        assert_eq!(
            fixed_copy_transfer(PERM_TRANSFER as i32),
            PERM_TRANSFER as i32
        );
        assert_eq!(
            fixed_copy_transfer(PERM_COPY as i32 | PERM_TRANSFER as i32),
            PERM_COPY as i32 | PERM_TRANSFER as i32
        );
        assert_eq!(
            fixed_copy_transfer(PERM_MODIFY as i32),
            PERM_MODIFY as i32 | PERM_TRANSFER as i32
        );
        assert_eq!(fixed_copy_transfer(-1), -1);
        assert_eq!(fixed_copy_transfer(LSL_PERM_ALL), LSL_PERM_ALL);
    }

    /// `LSLPermToPermissionMask` (5560-5571): the whole LSL value answers
    /// every bit of `PermissionMask.All`, and a partial value clears those
    /// four bits from the old word and sets the ones it names. The `PERM_ALL`
    /// it ANDs against is the LSL constant 0x7fffffff, not the object mask
    /// 0x8e000, and the two answer differently for a value with the sign bit
    /// set — which is the case this holds.
    #[test]
    fn the_converter_uses_the_lsl_all_and_not_the_object_mask() {
        // The whole value: the old word OR'd with All, whatever it was.
        assert_eq!(
            lsl_perm_to_permission_mask(LSL_PERM_ALL, 0x0001_0000),
            FULL_PERMS | 0x0001_0000
        );
        // A negative value's sign bit is masked off first, so -1 reads as the
        // whole value and answers All.
        assert_eq!(lsl_perm_to_permission_mask(-1, 0), FULL_PERMS);
        // One bit: only that bit survives, and the old word's four bits clear.
        assert_eq!(
            lsl_perm_to_permission_mask(PERM_COPY as i32, FULL_PERMS | 0x0002_0000),
            PERM_COPY | 0x0002_0000
        );
        assert_eq!(
            lsl_perm_to_permission_mask(PERM_MODIFY as i32, FULL_PERMS),
            PERM_MODIFY
        );
        assert_eq!(
            lsl_perm_to_permission_mask(PERM_MOVE as i32, FULL_PERMS),
            PERM_MOVE
        );
        assert_eq!(
            lsl_perm_to_permission_mask(PERM_TRANSFER as i32, FULL_PERMS),
            PERM_TRANSFER
        );
        // Zero clears the four and keeps everything else.
        assert_eq!(
            lsl_perm_to_permission_mask(0, FULL_PERMS | 0x0004_0000),
            0x0004_0000
        );
        // The object mask 0x8e000 is NOT the whole LSL value, so it takes the
        // partial path and clears All from the old word first.
        assert_eq!(
            lsl_perm_to_permission_mask(0x8e000, FULL_PERMS),
            PERM_COPY | PERM_MODIFY | PERM_MOVE | PERM_TRANSFER
        );
    }

    /// `Utils.LongToUInts`, measured: the high half then the low.
    #[test]
    fn long_to_uints_takes_the_high_half_first() {
        assert_eq!(long_to_uints(0x0000_0001_0000_0200), (1, 512));
        assert_eq!(
            long_to_uints(0xDEAD_BEEF_CAFE_F00D),
            (0xDEAD_BEEF, 0xCAFE_F00D)
        );
        assert_eq!(long_to_uints(0), (0, 0));
    }

    /// The pin's walk: a `local_pos` line's four parts and a
    /// `region_handle` line's two, a later line replacing an earlier one, a
    /// line that is only a keyword ignored, and a doubled space leaving five
    /// parts and so ignored.
    #[test]
    fn the_landmark_walk_reads_the_two_lines_the_pin_reads() {
        let parsed = parse_landmark_text(
            b"Landmark version 2\nregion_id 1234\nlocal_pos 128.5 256.25 40\nregion_handle 17592186044416\n",
        );
        assert_eq!(
            parsed,
            LandmarkText::Parsed {
                local_pos: Some([128.5, 256.25, 40.0]),
                region_handle: Some(17_592_186_044_416),
            }
        );
        // A later line wins, as the pin's assignments do.
        let later = parse_landmark_text(b"local_pos 1 2 3\nlocal_pos 4 5 6\n");
        assert_eq!(
            later,
            LandmarkText::Parsed {
                local_pos: Some([4.0, 5.0, 6.0]),
                region_handle: None,
            }
        );
        // A doubled space is five parts and is not the four the test asks for.
        let doubled = parse_landmark_text(b"local_pos  1 2 3\n");
        assert_eq!(
            doubled,
            LandmarkText::Parsed {
                local_pos: None,
                region_handle: None,
            }
        );
        // A keyword-only line has one part.
        let bare = parse_landmark_text(b"local_pos\nregion_handle\n");
        assert_eq!(
            bare,
            LandmarkText::Parsed {
                local_pos: None,
                region_handle: None,
            }
        );
        // `StartsWith`, not equality: the pin's test at 5924 is a prefix test,
        // so a longer keyword whose line still splits into four parts IS the
        // line it reads. This is the pin's behaviour and not a laxer port's.
        let longer = parse_landmark_text(b"local_position 1 2 3\n");
        assert_eq!(
            longer,
            LandmarkText::Parsed {
                local_pos: Some([1.0, 2.0, 3.0]),
                region_handle: None,
            }
        );
        // A longer keyword that does not split into four parts is not read.
        let longer_five = parse_landmark_text(b"local_position 1 2 3 4\n");
        assert_eq!(
            longer_five,
            LandmarkText::Parsed {
                local_pos: None,
                region_handle: None,
            }
        );
    }

    /// A token .NET's `float.Parse` refuses throws inside the pin's `try`, and
    /// its `catch` posts the empty answer — so the walk reports a malformed
    /// position rather than skipping the line.
    #[test]
    fn a_token_the_pin_would_not_parse_malforms_the_whole_answer() {
        assert_eq!(
            parse_landmark_text(b"local_pos x 2 3\n"),
            LandmarkText::Malformed
        );
        assert_eq!(
            parse_landmark_text(b"local_pos 1 2 3e\n"),
            LandmarkText::Malformed
        );
        assert_eq!(
            parse_landmark_text(b"local_pos 1_2 2 3\n"),
            LandmarkText::Malformed
        );
        // The three the pin does take, and the two spellings of not-a-number.
        assert!(matches!(
            parse_landmark_text(b"local_pos .5 5. 1e3\n"),
            LandmarkText::Parsed {
                local_pos: Some(_),
                ..
            }
        ));
        assert!(matches!(
            parse_landmark_text(b"local_pos NaN 2 3\n"),
            LandmarkText::Parsed {
                local_pos: Some(coords),
                ..
            } if coords[0].is_nan()
        ));
    }

    /// The exponent's grammar is `[eE][+-]?[0-9]+` and no more: one optional
    /// sign, then digits, then nothing. The port's first exponent arm took `'+'`
    /// unconditionally and `'-'` whenever no exponent digit had been seen, so
    /// every one of the ten refusals below parsed here where `float.Parse(token,
    /// CultureInfo.InvariantCulture)` throws — a looser guess than the reference on
    /// malformed input, and the kind this row's own table exists to refuse. The
    /// five acceptances are the grammar's whole accepted set and keep the port
    /// from over-refusing. The ten are the oracle table's ten rows, `1e-` among
    /// them: the last two ride one guard, empty exponent digits after a sign, so
    /// a port that defaulted the empty word to zero would take both.
    #[test]
    fn the_exponent_takes_one_optional_sign_and_no_second() {
        for token in ["1e5", "1E5", "1e+5", "1e-5", "1e+05"] {
            assert!(
                dotnet_single_parse(token).is_some(),
                "{token} is inside .NET's exponent grammar and must parse"
            );
        }
        for token in [
            "1e++5", "1e+-5", "1e-+5", "1e--5", "1e5+", "1e5-", "1e+5+5", "1e-5-5", "1e+", "1e-",
        ] {
            assert_eq!(
                dotnet_single_parse(token),
                None,
                "{token} carries a second sign or a sign after a digit, and .NET throws on it"
            );
        }
    }

    /// The two tokens .NET's invariant parser takes and this port refuses, which
    /// `docs/decisions/D-Q448-dotnet-parse-leniency.md` records: a group
    /// separator — the runtime reads it because the probe's own header line prints
    /// `invariant separators decimal [.] group [,]` — and an exponent past an
    /// `i32`. Both refusals answer the empty text the pin's null-asset branch and
    /// its `catch` post, so the observable is the pin's own and the cost is the
    /// position. Without these the decision rests on the probe's table alone, and
    /// a change that made the port accept a comma or a huge exponent would leave
    /// the suite green while reversing it.
    #[test]
    fn the_two_tokens_net_takes_and_this_port_refuses() {
        for token in ["1,500", "1,5", "12,345,678.5", "1e999999999999"] {
            assert_eq!(
                dotnet_single_parse(token),
                None,
                "{token} is one of the two the decision entry records as refused"
            );
        }
        // The whole walk malforms on a comma, and the answer is no text at all,
        // which the frame posts as the empty string.
        let comma = b"local_pos 1,500 2 3\n";
        assert_eq!(parse_landmark_text(comma), LandmarkText::Malformed);
        assert!(landmark_answer_text(&parse_landmark_text(comma), [0.0, 0.0, 0.0]).is_none());
        let huge = b"local_pos 1e999999999999 2 3\n";
        assert_eq!(parse_landmark_text(huge), LandmarkText::Malformed);
        assert!(landmark_answer_text(&parse_landmark_text(huge), [0.0, 0.0, 0.0]).is_none());
    }

    /// `ulong.TryParse`'s edges: white and a `+` are allowed, a `-` is not,
    /// and an overflow answers false rather than wrapping.
    #[test]
    fn the_handle_read_takes_white_and_a_plus_and_refuses_the_rest() {
        assert_eq!(dotnet_ulong_parse(" 12 "), Some(12));
        assert_eq!(dotnet_ulong_parse("+12"), Some(12));
        assert_eq!(dotnet_ulong_parse("0"), Some(0));
        assert_eq!(dotnet_ulong_parse("-1"), None);
        assert_eq!(dotnet_ulong_parse(""), None);
        assert_eq!(dotnet_ulong_parse("12x"), None);
        assert_eq!(dotnet_ulong_parse("18446744073709551616"), None);
        assert_eq!(dotnet_ulong_parse("18446744073709551615"), Some(u64::MAX));
    }

    /// The answer's spelling, measured at .NET SDK 10.0.114 carrying runtime
    /// 10.0.15: the shortest
    /// digits, scientific below -4 and above 8, the exponent signed and two
    /// digits wide, and a point only when the mantissa has more than one
    /// digit. Every line below is a `value -> printed` pair the probe printed.
    #[test]
    fn the_position_spells_the_way_net_spells_a_single() {
        // The token the probe fed .NET, parsed here rather than written as a
        // literal: `clippy::excessive_precision` reads the nine significant
        // digits as more than an `f32` carries in either spelling, and the
        // measurement is the point of the case — .NET printed `12345.679` for
        // it, which is what caught this port's inverted integer and fraction
        // split. Parsing the same string is the closer expression of the
        // measurement anyway, since the probe handed `float.Parse` a string and
        // not a binary32.
        let rounded = "12345.6789"
            .parse::<f32>()
            .expect("the measured token parses");
        let cases: &[(f32, &str)] = &[
            (0.0001, "0.0001"),
            (0.00001, "1E-05"),
            (0.00009999, "9.999E-05"),
            (1.2345e-4, "0.00012345"),
            (100000000.0, "100000000"),
            (12345678.9, "12345679"),
            (123456789.0, "123456790"),
            (999999999.0, "1E+09"),
            (1234567890.0, "1.234568E+09"),
            (1e15, "1E+15"),
            (3.4028235e38, "3.4028235E+38"),
            (1.4e-45, "1E-45"),
            (-0.0001234, "-0.0001234"),
            (0.1, "0.1"),
            (rounded, "12345.679"),
            (256.0, "256"),
            (1.5, "1.5"),
            (-2.25, "-2.25"),
        ];
        for (value, want) in cases {
            assert_eq!(&dotnet_single(*value), want, "the single {value}");
        }
        assert_eq!(dotnet_single(f32::NAN), "NaN");
        assert_eq!(dotnet_single(f32::INFINITY), "Infinity");
        assert_eq!(dotnet_single(f32::NEG_INFINITY), "-Infinity");
    }

    /// The pin's fold and its brackets: a nonzero handle adds the landmark
    /// region's corner less this region's, and a zero handle leaves the parsed
    /// position alone.
    #[test]
    fn the_fold_adds_the_corner_less_the_regions_own() {
        let parsed = LandmarkText::Parsed {
            local_pos: Some([1.0, 2.0, 3.0]),
            region_handle: Some(0x0000_0400_0000_0200),
        };
        // long_to_uints gives (1024, 512); less this region's (1024, 512) is
        // nothing, and the answer is the parsed position.
        assert_eq!(
            landmark_answer_text(&parsed, [1024.0, 512.0, 0.0]).as_deref(),
            Some("<1, 2, 3>")
        );
        // A region a corner away moves the answer by that corner.
        assert_eq!(
            landmark_answer_text(&parsed, [0.0, 0.0, 0.0]).as_deref(),
            Some("<1025, 514, 3>")
        );
        // A zero handle leaves the position alone, as the pin's test does.
        let zero = LandmarkText::Parsed {
            local_pos: Some([7.0, 8.0, 9.0]),
            region_handle: Some(0),
        };
        assert_eq!(
            landmark_answer_text(&zero, [1024.0, 512.0, 0.0]).as_deref(),
            Some("<7, 8, 9>")
        );
        // No `local_pos` line at all leaves the origin, folded or not.
        let bare = LandmarkText::Parsed {
            local_pos: None,
            region_handle: Some(0x0000_0400_0000_0200),
        };
        assert_eq!(
            landmark_answer_text(&bare, [0.0, 0.0, 0.0]).as_deref(),
            Some("<1024, 512, 0>")
        );
        // A malformed position has no answer, which is the empty text the
        // pin's catch posts.
        assert_eq!(
            landmark_answer_text(&LandmarkText::Malformed, [0.0; 3]),
            None
        );
    }
}
