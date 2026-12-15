// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The notecard write (Q537, P4.G19.3): the text and the item `osMakeNotecard`
//! stores, as pure pieces the frame's handler composes.
//!
//! The pin's body is `OSSL_Api.cs` 2239-2256 at Pin10 `7dbaf74dd6` (the
//! YEngine face) and `LSLSystemAPI.cs` 12213-12227 with its
//! `OsslSaveNotecard` helper at 12235-12281 (the Phlox face the oracle runs);
//! both build the same asset and the same task-inventory item, and the
//! inventory's own rules are `SceneObjectPartInventory.cs` 1011-1024
//! (`FindAvailableInventoryName`) and 1072-1108 (`AddInventoryItem`). This
//! module holds the parts that carry no scene state:
//!
//! - [`notecard_asset_data`]: the asset's bytes — the Linden text v2 header
//!   with the text's byte length, the text cut to 65,536 bytes by the pin's
//!   `osUTF8` conversion ([`ferroan_scripting::string_to_bytes_no_term`]),
//!   and the closing brace.
//! - [`list_body`]: the list form's text — every item's LSL string and a
//!   newline, the pin's `StringBuilder` loop.
//! - [`list_item_string`]: one list item's LSL string, the pin's
//!   `GetLSLStringItem` (Phlox, `LSLList.cs` 437-464) — which the parity
//!   test (`Tests/InWorldz.Phlox.Tests/OsMakeNotecardTests.cs`) shows the
//!   YEngine face's `GetStringItem` (`LSL_Types.cs` 968-978) answers the same
//!   text for, its `LSLFloat`, `Vector3` and `Quaternion` spell six decimals
//!   too (`LSL_Types.cs` 178-182, 694-698, 3180-3183).
//! - [`find_available_name`]: the inventory's next-free-name rule, a name
//!   already in the prim taking `"name 1"` through `"name 255"` and nothing
//!   past that.
//!
//! The item's write into the part is
//! [`StoredScene::add_notecard_item`](crate::stored_scene::StoredScene),
//! the asset's store hands off to the region's worker as [`NotecardAsset`],
//! and the frame's handler in `frame.rs` composes the three under the pin's
//! gate test.
//!
//! [`StoredScene::add_notecard_item`]: crate::stored_scene::StoredScene

use ferroan_scripting::ListValue;
use uuid::Uuid;

/// `AssetType.Notecard` (libopenmetaverse `OpenMetaverse.Types/Enums.cs` 73
/// at a3596616): the type the pin's `SaveNotecard` stamps on the asset
/// (`OSSL_Api.cs` 2271) and on the item's `Type` column (2295), as an
/// `sbyte` on the asset and an `int` on the item.
pub const ASSET_TYPE_NOTECARD: i32 = 7;

/// `InventoryType.Notecard` (the same file, 210): the item's `InvType`
/// (`OSSL_Api.cs` 2296).
pub const INV_TYPE_NOTECARD: i32 = 7;

/// The description both pin bodies pass to `SaveNotecard`
/// (`OSSL_Api.cs` 2242 and 2254, `LSLSystemAPI.cs` 12216 and 12226): the
/// asset's and the item's description alike.
pub const NOTECARD_DESCRIPTION: &str = "Script generated notecard";

/// The byte cap the pin's `osUTF8` conversion cuts the text to
/// (`OSSL_Api.cs` 2276, `LSLSystemAPI.cs` 12244): 65,536 bytes, cut at a
/// character boundary, the string stopping at its first NUL. The cap is the
/// pin's own and not a Ferroan bound; the bounds this row adds are the
/// engine's argument budgets the bridge already charges and the asset queue's
/// depth ([`crate::frame`]'s notecard inbox, reported as the region's
/// `region.notecard-assets` limit).
pub const NOTECARD_TEXT_BYTES: usize = 65_536;

/// The header the pin appends before the text's length
/// (`OSSL_Api.cs` 2279, `LSLSystemAPI.cs` 12247): the literal the two
/// `AppendASCII` calls write, up to and including the words the decimal
/// length follows.
const HEADER: &[u8] =
    b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length ";

/// The suffix the next-free-name scan starts at (`SceneObjectPartInventory.cs`
/// 1017: `int suffix=1`).
const NAME_SUFFIX_FIRST: i32 = 1;

/// The suffix the next-free-name scan stops below (1018: `while (suffix <
/// 256)`), so `"name 255"` is the last name it tries.
const NAME_SUFFIX_LAST: i32 = 255;

/// The asset the frame queues for the region's store worker, one per admitted
/// `osMakeNotecard`. The pin stores it inside the deferred call
/// (`World.AssetService.Store`, `OSSL_Api.cs` 2286); Ferroan's frame thread
/// does no I/O (D6), so the store is the region worker's job and the item
/// lands here either way — the pin ignores the store's answer too, and a
/// store that fails leaves the item pointing at an asset the service never
/// took, as the pin's outage does (`take_drive.rs` records the same shape).
#[derive(Clone, Debug)]
pub struct NotecardAsset {
    /// The asset's id, `UUID.Random()` (`OSSL_Api.cs` 2271).
    pub id: Uuid,
    /// The requested name — the asset keeps the name the call asked for even
    /// when the item took a `"name 1"` one (`SceneObjectPartInventory.cs`
    /// 1074 renames the item only, after the asset is built).
    pub name: String,
    /// [`NOTECARD_DESCRIPTION`].
    pub description: String,
    /// The asset's creator: the script's part owner's id as text
    /// (`OSSL_Api.cs` 2271, the `AssetBase` constructor's `creatorID`).
    pub creator_id: String,
    /// [`ASSET_TYPE_NOTECARD`] as the asset service's `sbyte`.
    pub type_code: i8,
    /// The asset's bytes, [`notecard_asset_data`]'s result.
    pub data: Vec<u8>,
}

/// The spec the frame's handler hands the stored scene's write: the item the
/// call creates, minus the fields the part itself answers.
#[derive(Clone, Debug)]
pub struct NotecardSpec {
    /// The asset's id, which the item's `AssetID` references.
    pub asset_id: Uuid,
    /// The requested name; the write resolves it to the part's next free one.
    pub name: String,
    /// [`NOTECARD_DESCRIPTION`].
    pub description: String,
    /// `(uint)Util.UnixTimeSinceEpoch()` (`OSSL_Api.cs` 2292).
    pub creation_date: u32,
}

/// What the stored scene's write landed: the item's own id and final name,
/// and the part's owner and group the item and the asset carry.
#[derive(Clone, Debug)]
pub struct AddedNotecard {
    /// The item's id, `UUID.Random()` through `ResetIDs`
    /// (`TaskInventoryItem.cs` 163-169).
    pub item_id: Uuid,
    /// The name the item took: the requested one or its next free `"name 1"`
    /// through `"name 255"`.
    pub name: String,
    /// The part's owner (`m_host.OwnerID`): the item's owner and creator and
    /// the asset's creator key.
    pub owner_id: Uuid,
    /// The part's group (`m_host.GroupID`): the item's group.
    pub group_id: Uuid,
}

/// The asset's bytes for one notecard body: the pin's `osUTF8`/`osUTF8Slice`
/// build (`OSSL_Api.cs` 2276-2286) — the header, the text's cut byte length
/// in decimal, a newline, the text cut to [`NOTECARD_TEXT_BYTES`], and the
/// closing brace. `body` is the full text the pin hands `SaveNotecard`: the
/// string form's contents plus a newline, or the list form's joined items.
pub fn notecard_asset_data(body: &[u8]) -> Vec<u8> {
    let cut = ferroan_scripting::string_to_bytes_no_term(body, NOTECARD_TEXT_BYTES);
    let mut out = Vec::with_capacity(HEADER.len() + cut.len() + 32);
    out.extend_from_slice(HEADER);
    out.extend_from_slice(cut.len().to_string().as_bytes());
    out.push(b'\n');
    out.extend_from_slice(&cut);
    out.push(b'}');
    out
}

/// The list form's text: every item's LSL string and a newline
/// (`OSSL_Api.cs` 2251-2252, `LSLSystemAPI.cs` 12224-12225), the empty list
/// the empty text.
pub fn list_body(items: &[ListValue]) -> Vec<u8> {
    let mut out = Vec::new();
    for item in items {
        out.extend_from_slice(&list_item_string(item));
        out.push(b'\n');
    }
    out
}

/// One list item's LSL string, the pin's `GetLSLStringItem`
/// (`InWorldz.Phlox/Types/LSLList.cs` 437-464): a string or a key as it is —
/// the engine's bytes, the units a .NET string holds between the two calls
/// and an unpaired surrogate's three-byte UTF-8-style encoding included, so
/// the `osUTF8` cut walks the same units the pin's walk does — a float and a
/// vector and a rotation at six fixed decimals
/// (`Util.Encoding.FloatToStringWith6FractionalDigits` and its two tuple
/// siblings, `Encoding.cs` 151-165), an integer and a nested list by their
/// own `ToString` (`LSLList.cs` 212-225 for the nested list's, whose string
/// members keep their units through [`nested_list_string`]). The YEngine
/// face's `GetStringItem` (`LSL_Types.cs` 968-978) answers the same text for
/// these shapes — its `LSLFloat`, `Vector3` and `Quaternion` spell six
/// decimals too (`LSL_Types.cs` 178-182, 694-698, 3180-3183), and the pin's
/// parity test (`Tests/InWorldz.Phlox.Tests/OsMakeNotecardTests.cs`,
/// `PhloxWritesTheSameNotecardAsTheOsslImplementation`) compares the two
/// engines' stored bytes over exactly those cases.
pub fn list_item_string(value: &ListValue) -> Vec<u8> {
    match value {
        ListValue::Text(text) | ListValue::Key(text) => text.clone(),
        ListValue::Int(value) => value.to_string().into_bytes(),
        ListValue::Float(value) => fixed_six(*value).into_bytes(),
        ListValue::Vector(components) => tuple_string(components),
        ListValue::Rotation(components) => tuple_string(components),
        // A nested list is the pin's `LSLList.ToString` fall-through:
        // brackets and its members' own `ToString`, comma-joined — and the
        // join is the pin's `StringBuilder` over the members' own units, so
        // a string or key member contributes the engine's bytes as they are
        // and the `osUTF8` walk sees the same units the pin's walk sees. The
        // engine's LSL lists hold no null element (`scene.rs`'s
        // `ListValue::Null` is the round trip's honesty), so the null arm
        // has no pin behaviour to match; it answers the empty text, and no
        // recorded call reaches it.
        ListValue::List(items) => nested_list_string(items),
        ListValue::Null => Vec::new(),
    }
}

/// The pin's `FindAvailableInventoryName`
/// (`SceneObjectPartInventory.cs` 1011-1024): the name when the prim does
/// not hold it, otherwise the next free `"name 1"` through `"name 255"`, and
/// `None` for either "" the pin answers and its `AddInventoryItem` then
/// refuses without adding (`1074-1076`: `if (name.Length == 0) return;`) —
/// an empty request the prim does not hold, which the pin answers as it is,
/// and the exhausted scan. An empty request the prim does hold takes
/// `" 1"` through `" 255"` like any other name, as the pin's suffix scan
/// does. The name test is the inventory's own exact match
/// (`InventoryContainsName`, 990-1003). The prim's names arrive as an
/// iterator so the scan collects them once and the caller decides what
/// counts as held.
pub fn find_available_name<'a>(names: impl Iterator<Item = &'a str>, name: &str) -> Option<String> {
    let held: Vec<&str> = names.collect();
    if !held.contains(&name) {
        // The pin answers the empty request as it is and its single
        // `name.Length == 0` check refuses it; `None` carries that refusal
        // so no item lands while the stored asset stays orphaned, as the
        // pin's does.
        if name.is_empty() {
            return None;
        }
        return Some(name.to_string());
    }
    for suffix in NAME_SUFFIX_FIRST..=NAME_SUFFIX_LAST {
        let candidate = format!("{name} {suffix}");
        if !held.contains(&candidate.as_str()) {
            return Some(candidate);
        }
    }
    None
}

/// One f32 as the pin's `Fixed(value, "F6")` prints it
/// (`Encoding.cs` 128-133): the value widened to a double — exact, and what
/// keeps a float's own seven-digit spelling out of the decimal — formatted
/// by .NET's fixed-six-decimals rule, and then Halcyon's rule that a value
/// rounding to all zeros has no sign (`-0.000000` prints `0.000000`;
/// `-Infinity` keeps its sign, the digit set the rule scans carrying `I` and
/// `N`).
///
/// The fixed rendering is [`ferroan_format`]'s, the port of .NET 10's number
/// formatting `tools/format-oracle` verifies; the non-finite spellings are
/// the invariant culture's own, measured on .NET 10.0.114
/// (`double.PositiveInfinity.ToString("F6", invariant)` is `Infinity`), which
/// the port's `∞` convention does not carry on this path. The two engines'
/// agreement on the rounding was measured at the ties the rule can reach:
/// `0.0078125` (2^-7, an exact tie at the sixth decimal) prints `0.007812`
/// on both.
fn fixed_six(value: f32) -> String {
    let wide = f64::from(value);
    let text = if wide.is_nan() {
        "NaN".to_string()
    } else if wide.is_infinite() {
        if wide.is_sign_negative() {
            "-Infinity".to_string()
        } else {
            "Infinity".to_string()
        }
    } else {
        render_fixed_six(wide)
    };
    if text.len() > 1
        && text.starts_with('-')
        && !text.contains(['1', '2', '3', '4', '5', '6', '7', '8', '9', 'I', 'N'])
    {
        text[1..].to_string()
    } else {
        text
    }
}

/// One finite double through the ported .NET fixed-six-decimals rule, the
/// constant `{0:F6}` pattern parsed once behind the same `OnceLock` shape
/// `wind_volumes.rs` gives the console's `0.##`, the fallback keeping a
/// future regression in the log instead of panicking or printing the wrong
/// text.
fn render_fixed_six(value: f64) -> String {
    use std::sync::OnceLock;
    static PARSED: OnceLock<Option<ferroan_format::Parsed>> = OnceLock::new();
    let Some(parsed) = PARSED.get_or_init(|| ferroan_format::parse(Some("{0:F6}")).ok()) else {
        tracing::error!("ferroan-scene: the constant \"{{0:F6}}\" format failed to parse");
        return format!("{value:.6}");
    };
    match ferroan_format::render(parsed, &[ferroan_format::Value::Float(value)]) {
        Ok(text) => text,
        Err(error) => {
            tracing::error!("ferroan-scene: a float argument failed to render: {error}");
            format!("{value:.6}")
        }
    }
}

/// One vector or rotation as the pin's tuple sibling prints it
/// (`Encoding.cs` 151-160): `<` the components at six decimals joined with
/// `", "` and `>`.
fn tuple_string(components: &[f32]) -> Vec<u8> {
    let parts: Vec<String> = components
        .iter()
        .map(|component| fixed_six(*component))
        .collect();
    format!("<{}>", parts.join(", ")).into_bytes()
}

/// A nested list as the pin's `LSLList.ToString` prints it
/// (`InWorldz.Phlox/Types/LSLList.cs` 212-225): `[`, the members' own
/// `ToString` joined with `,` and `]`. The members spell the way C#'s
/// default `ToString` does — a string as it is, an integer in decimal, a
/// float at its shortest round-trip spelling — not the six-decimal forms the
/// top-level conversion uses, because the fall-through reaches `ToString`
/// and not the `Encoding` helpers.
///
/// The join is the pin's `StringBuilder` over the members' own units, and a
/// string or key member contributes the engine's bytes as they are — the
/// same route [`list_item_string`] takes for a top-level string. The pin's
/// .NET string holds every unit its member was built with, an unpaired
/// surrogate's three-byte UTF-8-style encoding included (`strings.rs`'s
/// `units` and `bytes` carry it between the two calls), and `ToString`
/// appends those units as they are (460-462's fall-through). The
/// `osUTF8` walk that cuts the joined body then sees the units and applies
/// its own rule to them — a lone high surrogate consumes the unit after it,
/// the join comma in the two-member shape, and writes nothing for either
/// (the pin's two walks, `UtilsConversions.cs` 2477-2490 and 2070-2082,
/// measured on the pin's compiled assemblies in docs/found/Q537.md). A lossy decode here would rewrite the
/// triple into replacement characters before the walk and keep the comma
/// the pin loses; the review round's fix put the bytes through instead.
///
/// .NET spells a float whose shortest spelling's exponent leaves [-4, +8]
/// with an exponent — `1E+20` for the float nearest 1e20 — where Rust's
/// `Display` writes the digits out, and inside that range the two agree on
/// every value except an exact tie between two equal-length shortest
/// spellings, where .NET keeps the even last digit and Rust steps away from
/// zero (`176071.125` reads `176071.12` there and `176071.13` here). No
/// recorded call reaches either difference, and docs/found/Q537.md records
/// both, measured. The non-finite spellings are .NET's en-US words (`∞`,
/// `-∞`, `NaN`) on every member — the scalar float and each tuple component
/// alike — which Rust's `Display` does not carry; the six-decimal path's
/// `Infinity` words belong to [`fixed_six`]'s invariant path alone
/// ([`float_shortest`]).
fn nested_list_string(items: &[ListValue]) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(b'[');
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            out.push(b',');
        }
        out.extend_from_slice(&shortest_string(item));
    }
    out.push(b']');
    out
}

/// One nested member's C# `ToString` as the bytes the engine holds it in:
/// the shapes the engine's lists hold, a string or key member as its own
/// bytes so the walk sees the units they carry, the numbers at their
/// spellings.
fn shortest_string(value: &ListValue) -> Vec<u8> {
    match value {
        ListValue::Text(text) | ListValue::Key(text) => text.clone(),
        ListValue::Int(value) => value.to_string().into_bytes(),
        ListValue::Float(value) => float_shortest(*value).into_bytes(),
        ListValue::Vector(components) => tuple_shortest(components).into_bytes(),
        ListValue::Rotation(components) => tuple_shortest(components).into_bytes(),
        ListValue::List(items) => nested_list_string(items),
        ListValue::Null => Vec::new(),
    }
}

/// One nested float as C#'s `float.ToString()` writes it under the culture
/// the pin's nested paths run in: the shortest round-trip spelling for a
/// finite value, and .NET's en-US non-finite words — `NaN`, `-∞`, `∞` —
/// where Rust's `Display` writes `NaN`, `-inf`, `inf`. Both nested float
/// paths run under en-US at the pin: the scalar member's own `ToString`
/// (`LSLList.cs` 212-225's `Append` fall-through) reads the current
/// culture, which the server sets to en-US (`Culture.cs` 84 and 99-107,
/// `ProcessSetupOptions.cs` 18-19 with `ProcessSetupService.cs` 31-35) and
/// the oracle forces (`tools/script-oracle/Program.cs` 63-64); the tuple
/// members' `OpenMetaverse.Types` overrides pass en-US themselves, each
/// component through `float.ToString(Utils.EnUsCulture)` (`Vector3.cs`
/// 1466-1477 and `Quaternion.cs` 1350-1363 at libomv `a3596616c`, the
/// culture at `Utils.cs` 52-53). Measured on .NET 10.0.114 on this host:
/// the en-US `NumberFormatInfo` carries `∞` and `-∞` (U+221E) where the
/// invariant carries `Infinity` and `-Infinity`, and every NaN reads `NaN`
/// whatever its sign. Ferroan's own `ferroan-format` already carries the
/// en-US words (`number.rs`'s convention: "Infinity is `∞`"). The
/// top-level six-decimal path is the pin's own invariant path —
/// `Encoding.Fixed` passes `CultureInfo.InvariantCulture` and its comment
/// names the words — so [`fixed_six`] keeps `Infinity` there and the two
/// paths do not share spellings by accident.
fn float_shortest(value: f32) -> String {
    if value.is_nan() {
        "NaN".to_string()
    } else if value.is_infinite() {
        if value < 0.0 {
            "-∞".to_string()
        } else {
            "∞".to_string()
        }
    } else {
        value.to_string()
    }
}

/// One nested vector or rotation member's C# `ToString`: the components at
/// their shortest round-trip spelling in `<a, b, c>` brackets, the shapes
/// `OpenMetaverse.Types`' `Vector3` and `Quaternion` overrides write — each
/// component through [`float_shortest`], the overrides spelling a non-finite
/// component the way `float.ToString` does.
fn tuple_shortest(components: &[f32]) -> String {
    let parts: Vec<String> = components
        .iter()
        .map(|component| float_shortest(*component))
        .collect();
    format!("<{}>", parts.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_string_form_text_is_the_contents_and_a_newline_under_the_header() {
        // The pin test's own expected build: header, byte length, text,
        // brace (OsMakeNotecardTests.cs `Expected`).
        let data = notecard_asset_data(b"hello\nworld\n");
        assert_eq!(
            data,
            b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length 12\nhello\nworld\n}"
        );
    }

    #[test]
    fn the_header_counts_bytes_not_characters() {
        // "café 日本\n" is 13 bytes over 8 characters: the header carries 13.
        let data = notecard_asset_data("café 日本\n".as_bytes());
        let text = String::from_utf8_lossy(&data);
        assert!(text.contains("Text length 13\ncafé 日本\n}"), "{text}");
    }

    #[test]
    fn the_empty_body_is_the_header_over_zero() {
        let data = notecard_asset_data(b"");
        assert_eq!(
            data,
            b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length 0\n}"
        );
    }

    #[test]
    fn the_cut_stops_at_a_character_boundary_not_mid_character() {
        // 21,846 three-byte characters are 65,538 bytes; the cap keeps
        // 21,845 of them (65,535 bytes) and the 21,846th whole one out —
        // the pin's count walk breaks before adding a unit that does not
        // fit (UtilsConversions.cs 2448-2500).
        let body = "日".repeat(21_846);
        let cut = ferroan_scripting::string_to_bytes_no_term(body.as_bytes(), NOTECARD_TEXT_BYTES);
        assert_eq!(cut.len(), 65_535);
        assert_eq!(cut.len() % 3, 0);
        // The last character is whole: the run ends on the character's
        // third byte, not a lead byte or a continuation.
        assert!(cut.ends_with("日".as_bytes()));
        let data = notecard_asset_data(body.as_bytes());
        assert!(String::from_utf8_lossy(&data).contains("Text length 65535\n"));
    }

    #[test]
    fn the_cut_stops_at_the_first_nul() {
        // The pin's walks break at the NUL unit in both the count and the
        // encode (UtilsConversions.cs 2046 and 2461).
        let cut = ferroan_scripting::string_to_bytes_no_term(b"ab\0cd", 65_536);
        assert_eq!(cut, b"ab");
    }

    #[test]
    fn a_lone_surrogate_writes_no_bytes_and_a_high_one_consumes_its_next() {
        // The engine carries an unpaired unit as its three-byte UTF-8-style
        // encoding (strings.rs `units`); the pin's walk skips a lone low
        // unit and consumes a lone high unit with the unit after it, writing
        // neither (UtilsConversions.cs 2476-2489).
        let lone_low = [0xED, 0xB0, 0x80]; // U+DC00, a lone low surrogate
        let cut = ferroan_scripting::string_to_bytes_no_term(&lone_low, 65_536);
        assert!(cut.is_empty(), "{cut:?}");
        // A lone high followed by a non-surrogate: the pin consumes the
        // unit after it and writes nothing for either, so a string ending
        // there counts nothing at all and the conversion answers empty
        // (UtilsConversions.cs 2482-2484 and 2023-2024).
        let lone_high = [0xED, 0xA0, 0x80]; // U+D800
        let mut body = lone_high.to_vec();
        body.push(b'x');
        let cut = ferroan_scripting::string_to_bytes_no_term(&body, 65_536);
        assert!(cut.is_empty(), "{cut:?}");
        // A lone high at the string's end stops the walk.
        let cut = ferroan_scripting::string_to_bytes_no_term(&lone_high, 65_536);
        assert!(cut.is_empty(), "{cut:?}");
        // With four or more bytes still counted after it, the walk resumes
        // past the consumed units: the pin's encode walk passes its
        // four-byte budget check at the high unit and writes the run on
        // (UtilsConversions.cs 2070-2082), and so does this port. The one
        // shape the two walks of the pin disagree on — a lone high with
        // one to three bytes counted after it, where the encode walk breaks
        // and the counted tail lands as NUL padding — docs/found/Q537.md
        // records; no LSL source text reaches it.
        let mut body = b"abcd".to_vec();
        body.extend_from_slice(&lone_high);
        body.extend_from_slice(&lone_high);
        body.extend_from_slice(b"xyzw");
        let cut = ferroan_scripting::string_to_bytes_no_term(&body, 65_536);
        assert_eq!(cut, b"abcdxyzw");
    }

    #[test]
    fn a_surrogate_pair_writes_its_four_bytes() {
        // U+1F600 as the engine's bytes: the pair's standard four-byte
        // UTF-8, counted as four.
        let pair = "😀".as_bytes().to_vec();
        assert_eq!(pair.len(), 4);
        let cut = ferroan_scripting::string_to_bytes_no_term(&pair, 65_536);
        assert_eq!(cut, pair);
        // The pair straddling the cap stays whole: four bytes that do not
        // fit leave the text.
        let mut body = vec![b'a'; 65_534];
        body.extend_from_slice(&pair);
        let cut = ferroan_scripting::string_to_bytes_no_term(&body, 65_536);
        assert_eq!(cut.len(), 65_534);
    }

    #[test]
    fn the_list_form_writes_each_item_on_its_own_line() {
        // The pin test's list case: ["first", "second line", ""].
        let items = vec![
            ListValue::Text(b"first".to_vec()),
            ListValue::Text(b"second line".to_vec()),
            ListValue::Text(Vec::new()),
        ];
        assert_eq!(list_body(&items), b"first\nsecond line\n\n");
        assert!(list_body(&[]).is_empty());
    }

    #[test]
    fn the_mixed_list_spells_the_pin_s_own_formats() {
        // The parity case's elements: the strings as they are, the integers
        // in decimal, the float and the tuples at six decimals, the key as
        // its text (OsMakeNotecardTests.cs `ParityCalls`).
        let items = vec![
            ListValue::Text(b"a".to_vec()),
            ListValue::Int(1),
            ListValue::Int(-2),
            ListValue::Float(2.5),
            ListValue::Vector([1.0, 2.0, 3.0]),
            ListValue::Rotation([0.0, 0.0, 0.0, 1.0]),
            ListValue::Key(b"00000000-0000-4000-8000-000000000001".to_vec()),
        ];
        assert_eq!(
            list_body(&items),
            b"a\n1\n-2\n2.500000\n<1.000000, 2.000000, 3.000000>\n<0.000000, 0.000000, 0.000000, 1.000000>\n00000000-0000-4000-8000-000000000001\n"
        );
    }

    #[test]
    fn a_negative_zero_float_prints_without_its_sign() {
        // Halcyon's rule (Encoding.cs 125-135): -0 prints as 0, while
        // -Infinity keeps its sign.
        assert_eq!(fixed_six(-0.0), "0.000000");
        assert_eq!(fixed_six(f32::NEG_INFINITY), "-Infinity");
        assert_eq!(fixed_six(f32::INFINITY), "Infinity");
        assert_eq!(fixed_six(f32::NAN), "NaN");
        assert_eq!(fixed_six(2.5), "2.500000");
    }

    #[test]
    fn the_available_name_is_the_bare_name_then_the_next_free_suffix() {
        let held = ["made", "made 1"];
        assert_eq!(
            find_available_name(held.iter().copied(), "made").as_deref(),
            Some("made 2")
        );
        assert_eq!(
            find_available_name(["other", "x"].into_iter(), "made").as_deref(),
            Some("made")
        );
        // The scan stops below 256: with "made" through "made 255" held,
        // nothing is available and the pin's AddInventoryItem adds nothing.
        let full: Vec<String> = std::iter::once("made".to_string())
            .chain((1..=255).map(|suffix| format!("made {suffix}")))
            .collect();
        assert_eq!(
            find_available_name(full.iter().map(String::as_str), "made"),
            None
        );
        // "made 255" free with 1..254 held takes it: the last suffix the
        // pin tries.
        let nearly: Vec<String> = std::iter::once("made".to_string())
            .chain((1..=254).map(|suffix| format!("made {suffix}")))
            .collect();
        assert_eq!(
            find_available_name(nearly.iter().map(String::as_str), "made").as_deref(),
            Some("made 255")
        );
        // An empty request the prim does not hold: the pin answers "" and
        // AddInventoryItem's single `name.Length == 0` check (1074-1076)
        // refuses it — no name, so no item, the exhausted scan's own
        // refusal.
        assert_eq!(find_available_name(["other"].into_iter(), ""), None);
        // An empty request the prim does hold takes the suffix scan like
        // any name: " 1" is String.Format("{0} {1}", "", 1).
        assert_eq!(
            find_available_name(["", "x"].into_iter(), "").as_deref(),
            Some(" 1")
        );
    }

    #[test]
    fn a_nested_list_prints_the_pin_s_bracket_form() {
        // LSLList.ToString: brackets, members comma-joined, the members'
        // own ToString (LSLList.cs 212-225).
        let items = [ListValue::List(vec![
            ListValue::Text(b"a".to_vec()),
            ListValue::Int(2),
            ListValue::Float(2.5),
        ])];
        assert_eq!(list_item_string(&items[0]), b"[a,2,2.5]");
    }

    #[test]
    fn a_nested_non_finite_float_prints_the_net_spelling() {
        // The pin's nested scalar member reads the current culture — en-US
        // at the server and the oracle alike — and .NET 10's en-US writes
        // ∞/-∞ where Rust's Display writes inf; every NaN reads NaN
        // whatever its sign (measured on .NET 10.0.114, docs/found/Q537.md).
        let items = [ListValue::List(vec![
            ListValue::Float(f32::INFINITY),
            ListValue::Float(f32::NEG_INFINITY),
            ListValue::Float(f32::NAN),
        ])];
        assert_eq!(list_item_string(&items[0]), "[∞,-∞,NaN]".as_bytes());
    }

    #[test]
    fn a_nested_non_finite_tuple_component_prints_the_net_spelling() {
        // The pin's Vector3 and Quaternion ToString overrides spell every
        // component through float.ToString(Utils.EnUsCulture) (Vector3.cs
        // 1466-1477 and Quaternion.cs 1350-1363 at libomv a3596616c), so a
        // nested vector or rotation member carries the en-US ∞/-∞/NaN where
        // Rust's Display writes inf; the components route through the same
        // helper the scalar member uses.
        let items = [ListValue::List(vec![
            ListValue::Vector([f32::INFINITY, f32::NEG_INFINITY, f32::NAN]),
            ListValue::Rotation([f32::NAN, f32::INFINITY, 0.0, 2.5]),
        ])];
        assert_eq!(
            list_item_string(&items[0]),
            "[<∞, -∞, NaN>,<NaN, ∞, 0, 2.5>]".as_bytes()
        );
    }

    #[test]
    fn a_nested_high_surrogate_consumes_the_join_comma_the_pin_loses() {
        // The review FIX's shape, measured on the pin's own compiled
        // assemblies (docs/found/Q537.md's probe round): a nested member's
        // text and key ride as the engine's bytes, so the osUTF8 walk sees
        // the lone high surrogate's triple and consumes the unit after it —
        // the join comma — writing nothing for either
        // (UtilsConversions.cs 2483-2485 and 2079-2082). A lossy decode here rewrote the
        // triple into replacement characters before the walk and kept the
        // comma the pin loses. With four or more counted bytes behind the
        // surrogate the two walks agree and the pin's card is what Ferroan
        // writes: `[bc]` + the newline for the two-member shape (the pin's
        // cut 5b 62 63 5d 0a) and `[bcde]` + the newline for the four-member
        // one (5b 62 63 64 65 5d 0a).
        let lone_high = [0xED, 0xA0, 0x80u8]; // U+D800, the engine's bytes
        let items = [ListValue::List(vec![
            ListValue::Text(lone_high.to_vec()),
            ListValue::Text(b"bc".to_vec()),
        ])];
        // The join keeps the triple as the engine wrote it: the walk, not
        // the spelling, is where the units meet their rule.
        assert_eq!(list_item_string(&items[0]), b"[\xED\xA0\x80,bc]");
        // The top-level arm already took this route: a top-level member's
        // bytes ride as they are, the way the string form's own contents
        // ride through the frame's handler.
        assert_eq!(
            list_item_string(&ListValue::Text(lone_high.to_vec())),
            lone_high
        );
        let data = notecard_asset_data(&list_body(&items));
        assert_eq!(
            data,
            b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length 5\n[bc]\n}"
        );
        let items = [ListValue::List(vec![
            ListValue::Text(lone_high.to_vec()),
            ListValue::Text(b"bcde".to_vec()),
        ])];
        let data = notecard_asset_data(&list_body(&items));
        assert_eq!(
            data,
            b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length 7\n[bcde]\n}"
        );
        // The key arm takes the same route: a nested key's bytes ride as
        // they are, and the pin's card for the key-shaped shape is the same.
        let items = [ListValue::List(vec![
            ListValue::Key(lone_high.to_vec()),
            ListValue::Key(b"bc".to_vec()),
        ])];
        let data = notecard_asset_data(&list_body(&items));
        assert_eq!(
            data,
            b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length 5\n[bc]\n}"
        );
    }

    #[test]
    fn a_nested_high_surrogate_with_a_short_tail_lands_the_counted_bytes_as_tb382_records() {
        // The review's exact shape — nested [loneHigh, "b"] — is the TB382
        // class: three counted bytes follow the surrogate (b, the bracket,
        // the newline), so the pin's encode walk breaks at its
        // `dst > dstend4` test and the pin's card carries the NUL run
        // 5b 00 00 00 (measured on the pin's compiled assemblies,
        // docs/found/Q537.md). Ferroan's recorded decision (TB382) writes
        // the counted bytes over the pin's NULs at the pin's own array
        // length: `[b]` + the newline, 4 bytes — the comma consumed and the
        // brackets kept, the walk's rule the fix puts the units through.
        let items = [ListValue::List(vec![
            ListValue::Text(vec![0xED, 0xA0, 0x80]),
            ListValue::Text(b"b".to_vec()),
        ])];
        let data = notecard_asset_data(&list_body(&items));
        assert_eq!(
            data,
            b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length 4\n[b]\n}"
        );
    }

    #[test]
    fn a_nested_lone_low_surrogate_is_skipped_and_the_comma_stays() {
        // The pin skips a lone low surrogate and keeps the join comma
        // (UtilsConversions.cs 2479-2480's `continue`, measured: the cut
        // 5b 2c 62 5d 0a), so nested [loneLow, "b"] reads `[,b]` + the
        // newline at the pin and here alike.
        let items = [ListValue::List(vec![
            ListValue::Text(vec![0xED, 0xB0, 0x80]),
            ListValue::Text(b"b".to_vec()),
        ])];
        let data = notecard_asset_data(&list_body(&items));
        assert_eq!(
            data,
            b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length 5\n[,b]\n}"
        );
    }

    #[test]
    fn a_nested_surrogate_pair_is_kept_whole() {
        // The astral pair's standard four bytes ride through the raw-byte
        // route unchanged, as the pin's pair writes its four bytes (measured:
        // the cut 5b f09f9880 2c 62 5d 0a). The lossy decode never broke the
        // pair and neither does this; the test is the regression guard that
        // keeps it that way.
        let items = [ListValue::List(vec![
            ListValue::Text("😀".as_bytes().to_vec()),
            ListValue::Text(b"b".to_vec()),
        ])];
        let data = notecard_asset_data(&list_body(&items));
        assert_eq!(
            data,
            b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length 9\n[\xF0\x9F\x98\x80,b]\n}"
        );
    }
}
