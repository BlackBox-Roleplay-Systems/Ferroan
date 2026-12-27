// Copyright (c) contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   OpenMetaverse.Types/Vector3d.cs (309-378, 386-450)
//   OpenSim-NGC/libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
// `Utils.EnUsCulture` is the culture that library forces before it parses
// anything, and it has no source in the pin, so its number grammar is read by
// running it: `tools/profiles-oracle`'s `global-pos` command records both the
// culture and every answer below into
// `fixtures/profiles/global-pos.json`. Ferroan changes: Copyright (c) 2026
// Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `Vector3d.TryParse`, the grammar `UserProfileModule` reads a pick's
//! `GlobalPos` column with (Q860, row P5.107).
//!
//! `PickInfoRequest` parses the stored position twice
//! (`UserProfileModule.cs` 1040 on the cache hit and 1068 on the service
//! answer at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) and answers the
//! (184) only when the parse succeeds; the position it parsed is the packet's
//! `PosGlobal`. The column is text, so the grammar is observable behaviour.
//!
//! The pin's parse is a scan and not a split, and the scan has five length
//! guards that a split into three parts would not reproduce: the text must be
//! seven UTF-16 units long, the `<` must leave five units behind it, the first
//! `,` must leave four behind it, the second must leave two, and a `>` must be
//! found at all. Each guard is the pin's own arithmetic
//! (`Vector3d.cs` 386-450) and each one rejects a shape the split would accept,
//! so all five are here rather than an approximation of them. The scans start
//! one past the bracket or comma they follow, which is why `<1,2,3>extra` and
//! `<<<1,2,3>>>` answer differently from what their brackets suggest.
//!
//! The number is `double.TryParse(part, NumberStyles.Float, Utils.EnUsCulture)`
//! and that culture is the measurement, not the invariant one: en-US takes the
//! word `NaN` in any case and sign and takes an exponent overflow as an
//! infinity, and refuses every spelling of `Infinity` — `inf`, `INF`,
//! `+Infinity`, all of them — which the invariant culture takes. Rust's
//! `f64` parser takes all of the infinity spellings and none of the guards
//! above, so [`en_us_double`] refuses the infinity words itself and
//! [`parse_global_pos`] carries the scan. The fixture's `culture` array records
//! the separators and the two `NumberStyles` bits the refusals rest on.
//!
//! Two things are recorded rather than reproduced. The scan indexes UTF-16 code
//! units, as the pin's `ReadOnlySpan<char>` does, and this does too; the
//! fixture's two astral rows carry both counts, and they show the choice is not
//! observable here — every guard compares two indices the same scan produced,
//! and every separator the scan looks for is ASCII, so no slice ever lands
//! inside a surrogate pair and prepending a character moves a guard's two
//! indices together. And one input the pin can be given this cannot: a
//! `ReadOnlySpan<char>` may hold an unpaired surrogate, which the pin's number
//! parse refuses, while a Rust `&str` cannot hold one, so the refusal is
//! unreachable here.

/// The shortest a `Vector3d` string can be before the scan looks at it:
/// `<0,0,0>` is seven units, and the pin refuses anything shorter
/// (`Vector3d.cs` 388-392) before it looks for the `<`.
const MIN_LENGTH: usize = 7;

/// `Vector3d.TryParse` (`Vector3d.cs` 386-450): the three doubles a
/// `<x,y,z>` column carries, or `None` for every string the pin refuses.
///
/// The scan is the pin's, in the pin's order: the first `<`, then the first `,`
/// after it plus one, then the first `,` after that plus one, then the first `>`
/// after that plus one, and a number parse between each pair. A component runs
/// from the character after the opening bracket or comma up to — not including —
/// the separator that ends it, so `<1,2,3>` gives `"1"`, `"2"` and `"3"`, and
/// `x<1,2,3>y<4,5,6>z` gives the same three, because only the first `<` and the
/// first `>` are looked for.
pub fn parse_global_pos(text: &str) -> Option<[f64; 3]> {
    // The pin indexes `ReadOnlySpan<char>`, which is UTF-16 code units, and its
    // five guards are arithmetic on that length, so the scan runs over the units
    // and each component is turned back into text for the parse.
    let units: Vec<u16> = text.encode_utf16().collect();
    let length = units.len();
    if length < MIN_LENGTH {
        return None;
    }
    let open = u16::from(b'<');
    let comma = u16::from(b',');
    let close = u16::from(b'>');

    // The first `<`, with `start` left one past it — or at the end of the text,
    // which the guard below turns into a refusal, the way the pin's `p[start++]`
    // leaves `start` at the length when no bracket is found.
    let mut start = 0;
    while start < length {
        if units[start] == open {
            start += 1;
            break;
        }
        start += 1;
    }
    if start > length - 6 {
        return None;
    }

    let mut stop = start + 1;
    while stop < length {
        if units[stop] == comma {
            break;
        }
        stop += 1;
    }
    if stop > length - 5 {
        return None;
    }
    let x = en_us_double(&units[start..stop])?;

    start = stop + 1;
    stop = start + 1;
    while stop < length {
        if units[stop] == comma {
            break;
        }
        stop += 1;
    }
    if stop > length - 3 {
        return None;
    }
    let y = en_us_double(&units[start..stop])?;

    start = stop + 1;
    stop = start + 1;
    while stop < length {
        if units[stop] == close {
            break;
        }
        stop += 1;
    }
    if stop >= length {
        return None;
    }
    let z = en_us_double(&units[start..stop])?;
    Some([x, y, z])
}

/// `double.TryParse(part, NumberStyles.Float, Utils.EnUsCulture)`.
///
/// The fixture's `doubles` array is the measurement, fifty-one rows of it:
/// leading and trailing white, an optional sign, digits with at most one decimal
/// point, an optional exponent, the words `nan` `NaN` `NAN` `+NaN` `-NaN`, and
/// an exponent overflow, which carries as an infinity. Refused: every spelling
/// of the infinity word in any case and with either sign, a hex literal, a type
/// suffix (`1d`, `1f`, `1m`), a group separator (`1,000`), an underscore
/// separator (`1_0`), a lone sign or point, and the two Unicode digits the
/// invariant culture would also refuse here (`١`, `１`).
fn en_us_double(units: &[u16]) -> Option<f64> {
    let text = String::from_utf16(units).ok()?;
    let trimmed = trim_white(&text);
    if is_infinity_word(trimmed) {
        return None;
    }
    if is_nan_word(trimmed) {
        return Some(f64::from_bits(DOTNET_NAN_BITS));
    }
    trimmed.parse::<f64>().ok()
}

/// .NET's `Double.NaN`, which is the **negative** quiet NaN and not the positive
/// one Rust's parser answers. The fixture records all five spellings of the word
/// — `NaN`, `nan`, `NAN`, `+NaN`, `-NaN` — as `fff8000000000000`, and a pick's
/// `PosGlobal` goes into the (184) packet with that sign bit set, so the word is
/// matched here and the bits are the library's rather than the language's.
const DOTNET_NAN_BITS: u64 = 0xfff8_0000_0000_0000;

/// The `nan` word with either sign, in any case and between any white
/// [`trim_white`] has already removed. Rust's parser takes all five and answers
/// its own NaN, whose sign bit is clear, which is the divergence this closes.
fn is_nan_word(text: &str) -> bool {
    text.strip_prefix(['+', '-'])
        .unwrap_or(text)
        .eq_ignore_ascii_case("nan")
}

/// The white `NumberStyles.Float` trims, leading and trailing. The pin trims
/// with `Char.IsWhiteSpace`, which is the Unicode whitespace set minus
/// U+000A0; this set is ASCII white only, because a position column carries
/// digits, signs, one decimal point, an exponent and the separators, and a
/// non-ASCII space in one of those positions is text no double parser on either
/// side reads.
fn trim_white(text: &str) -> &str {
    text.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{b}' | '\u{c}'))
}

/// The six spellings en-US refuses where the invariant culture takes them.
/// Rust's `f64` parser takes all of them, so the refusal is here and nowhere
/// else; `nan` in every case and sign is taken by both and is not listed.
fn is_infinity_word(text: &str) -> bool {
    let lowered = text.to_ascii_lowercase();
    matches!(
        lowered.as_str(),
        "inf" | "infinity" | "+inf" | "+infinity" | "-inf" | "-infinity"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pinned assembly's answers, recorded by
    /// [`tools/profiles-oracle`](../../../tools/profiles-oracle/README.md)'s
    /// `global-pos` command at the libopenmetaverse pin. A component is
    /// recorded by its IEEE-754 bits, so `NaN`, both infinities and `-0.0`
    /// compare exactly rather than approximately.
    const FIXTURE: &str = include_str!("../../../fixtures/profiles/global-pos.json");

    fn fixture() -> serde_json::Value {
        serde_json::from_str(FIXTURE).expect("the global-pos fixture parses")
    }

    /// The recorded bits as a `f64`, which is how a component is compared: the
    /// hex is `BitConverter.DoubleToInt64Bits` of the pin's `double`, and
    /// [`f64::to_bits`] is the same word back.
    fn bits(value: f64) -> String {
        format!("{:016x}", value.to_bits())
    }

    fn recorded_bits(text: &str) -> u64 {
        u64::from_str_radix(text, 16).unwrap_or_else(|error| panic!("bits {text}: {error}"))
    }

    /// Every row the oracle recorded, matched: the port answers what the pinned
    /// `Vector3d.TryParse` answered, to the same bits or to the same refusal.
    #[test]
    fn every_recorded_row_matches_the_pin() {
        let data = fixture();
        let rows = data["rows"].as_array().expect("rows is an array");
        assert!(rows.len() >= 70, "the fixture carries {} rows", rows.len());
        let mut accepted = 0;
        for row in rows {
            let text = row["text"].as_str().expect("row text");
            let want = row["ok"].as_bool().expect("row ok");
            let got = parse_global_pos(text);
            if !want {
                assert!(
                    got.is_none(),
                    "{text:?}: the pin refused it and the port took it"
                );
                continue;
            }
            accepted += 1;
            let [x, y, z] =
                got.unwrap_or_else(|| panic!("{text:?}: the pin took it and the port refused it"));
            for (key, value) in [("x", x), ("y", y), ("z", z)] {
                let recorded = row[key]
                    .as_str()
                    .unwrap_or_else(|| panic!("{text:?}: no {key}"));
                let want_bits = recorded_bits(recorded);
                assert_eq!(
                    value.to_bits(),
                    want_bits,
                    "{text:?}: {key} is {} and the pin recorded {recorded}",
                    bits(value)
                );
            }
        }
        // Both halves of the fixture have to be exercised: a run that accepted
        // nothing would match every refusal and prove nothing.
        assert!(
            accepted >= 20,
            "only {accepted} of {} rows were accepted",
            rows.len()
        );
    }

    /// Every component grammar the oracle recorded, matched through the same
    /// function the scan calls, so the words and the exponent overflow are
    /// proved at the layer they are decided in.
    #[test]
    fn every_recorded_component_grammar_matches_the_pin() {
        let data = fixture();
        let rows = data["doubles"].as_array().expect("doubles is an array");
        assert!(rows.len() >= 45, "the fixture carries {} rows", rows.len());
        let mut accepted = 0;
        for row in rows {
            let text = row["text"].as_str().expect("doubles text");
            let want = row["ok"].as_bool().expect("doubles ok");
            let units: Vec<u16> = text.encode_utf16().collect();
            let got = en_us_double(&units);
            match (want, got) {
                (false, None) => {}
                (true, Some(value)) => {
                    accepted += 1;
                    let recorded = row["bits"]
                        .as_str()
                        .unwrap_or_else(|| panic!("{text:?}: no bits"));
                    assert_eq!(value.to_bits(), recorded_bits(recorded), "{text:?}");
                }
                (true, None) => panic!("{text:?}: the pin parsed it and the port refused it"),
                (false, Some(value)) => panic!(
                    "{text:?}: the port parsed it as {} and the pin refused it",
                    bits(value)
                ),
            }
        }
        assert!(
            accepted >= 15,
            "only {accepted} of {} grammars were accepted",
            rows.len()
        );
    }

    /// The culture the refusals rest on. `Infinity` in every case and sign is
    /// taken by the invariant culture and refused by this one, so a port that
    /// parsed with the wrong culture would accept all nine of those rows and
    /// this assertion is what names the difference.
    #[test]
    fn the_recorded_culture_is_the_one_the_port_assumes() {
        let data = fixture();
        let culture = &data["culture"];
        assert_eq!(culture["name"].as_str(), Some("en-US"));
        assert_eq!(culture["decimal_separator"].as_str(), Some("."));
        assert_eq!(culture["group_separator"].as_str(), Some(","));
        assert_eq!(culture["positive_sign"].as_str(), Some("+"));
        assert_eq!(culture["negative_sign"].as_str(), Some("-"));
        assert_eq!(culture["float_style"].as_str(), Some("Float"));
        // The two bits `NumberStyles.Float` does not carry, which is what makes
        // `0x10` and `1,000` refusals rather than numbers.
        assert_eq!(culture["allow_hex"].as_bool(), Some(false));
        assert_eq!(culture["allow_thousands"].as_bool(), Some(false));
        for word in [
            "Infinity",
            "infinity",
            "INFINITY",
            "inf",
            "+Infinity",
            "-inf",
        ] {
            let row = data["doubles"]
                .as_array()
                .expect("doubles")
                .iter()
                .find(|row| row["text"].as_str() == Some(word))
                .unwrap_or_else(|| panic!("{word} is not in the fixture"));
            assert_eq!(
                row["ok"].as_bool(),
                Some(false),
                "{word} was recorded as taken"
            );
        }
    }

    /// The two rows whose unit count and rune count differ, and what they show:
    /// the pin takes the astral pair before the `<` and refuses the one inside a
    /// component, and the port answers both the same way. The counts are
    /// recorded so the choice between them is visible rather than assumed.
    #[test]
    fn the_astral_rows_show_the_unit_count_is_not_observable() {
        let data = fixture();
        let differing: Vec<&serde_json::Value> = data["rows"]
            .as_array()
            .expect("rows")
            .iter()
            .filter(|row| row["units"].as_u64() != row["runes"].as_u64())
            .collect();
        assert_eq!(
            differing.len(),
            2,
            "the fixture should carry two astral rows"
        );
        for row in differing {
            let text = row["text"].as_str().expect("astral text");
            assert!(
                row["units"].as_u64().expect("units") > row["runes"].as_u64().expect("runes"),
                "{text:?}: units should exceed runes"
            );
            let got = parse_global_pos(text);
            if row["ok"].as_bool().expect("ok") {
                assert_eq!(got, Some([1.0, 2.0, 3.0]), "{text:?}");
            } else {
                assert!(got.is_none(), "{text:?}");
            }
            // A character-counting port would find the same three indices here,
            // which is why the fixture records both counts and the answer is the
            // same either way.
            let runes: Vec<char> = text.chars().collect();
            assert_eq!(runes.len(), row["runes"].as_u64().expect("runes") as usize);
        }
    }

    /// A NaN and an exponent overflow carry through the scan, which the rows
    /// above compare by bits and this names: the packet's `PosGlobal` is written
    /// from these three doubles, so a NaN here is a NaN in the (184) — and the
    /// sign bit on it is .NET's, not Rust's, which is the one place the two
    /// languages' NaN differ and the fixture is what says so.
    #[test]
    fn a_nan_and_an_overflow_carry_into_the_packet_position() {
        for text in ["<NaN,1,2>", "<nan,1,2>", "<+NaN,1,2>", "<-NaN,1,2>"] {
            let [x, y, z] = parse_global_pos(text).expect("the pin takes this one");
            assert_eq!(x.to_bits(), DOTNET_NAN_BITS, "{text}");
            assert_eq!((y, z), (1.0, 2.0), "{text}");
        }
        // Rust's own NaN, which `f64::NAN` is, has the sign bit clear and is not
        // what the pin ever produces from this grammar.
        assert_ne!(f64::NAN.to_bits(), DOTNET_NAN_BITS);
        let [x, ..] = parse_global_pos("<-1e400,0,0>").expect("the pin takes this one");
        assert_eq!(x, f64::NEG_INFINITY);
        let [x, ..] = parse_global_pos("<1e400,0,0>").expect("the pin takes this one");
        assert_eq!(x, f64::INFINITY);
    }

    /// `&str` cannot carry an unpaired surrogate, so the pin's one input the
    /// Rust type excludes never arrives: every unit `encode_utf16` gives this
    /// scan is either ASCII, a BMP scalar, or half of a pair.
    #[test]
    fn no_unpaired_surrogate_reaches_the_scan() {
        for text in ["", "<1,2,3>", "\u{1F600}", "😀", "héllo", "<\u{1F600},1,2>"] {
            let units = text.encode_utf16().collect::<Vec<u16>>();
            let mut index = 0;
            while index < units.len() {
                let unit = units[index];
                if (0xD800..0xDC00).contains(&unit) {
                    assert!(
                        index + 1 < units.len(),
                        "{text}: a leading surrogate has no pair"
                    );
                    assert!(
                        (0xDC00..0xE000).contains(&units[index + 1]),
                        "{text}: the pair's low half is not one"
                    );
                    index += 2;
                } else {
                    index += 1;
                }
            }
        }
    }
}
