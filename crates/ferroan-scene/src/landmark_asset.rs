// Copyright (c) Contributors, http://opensimulator.org/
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
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// The source file carries the OpenSimulator grant this notice lists; the text
// is in licenses/OpenSimulator-BSD-3-Clause.txt (NOTICE.md). The C# source is
// not copied.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Framework/AssetLandmark.cs
//     (the class 33-125: the fields 35-39, the constructor 41-47,
//      InternData 64-113, Separators 115 and TryParseScalar 121-125)
//   at OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// This file was changed: three of the pin's legs are answered by ports that
// already exist in this crate rather than written again here — the
// `UUID.TryParse` acceptance is `ferroan_services::parse_uuid`, the `local_pos`
// scalar is `inventory_edits::dotnet_single_parse`, and the `region_handle` is
// `inventory_edits::dotnet_ulong_parse` — so this file holds only the walk and
// the two refusals. The scalar port takes the invariant half of
// `TryParseScalar` and not its current-culture fallback, and that is a
// divergence and not a simplification: the fallback reads the *current*
// culture, a started process is en-US on every thread it reads a landmark on
// (`Source/OpenSim.Framework/Culture.cs` 84 holds the instance and 99-102 and
// 104-107 the two setters; both guards default to true in
// `Source/OpenSim.Server.Base/Hosting/ProcessSetupOptions.cs` 18-19 and
// `Source/OpenSim.Server.Base/Hosting/ProcessSetupService.cs` 31-35 applies
// both at startup), and under that culture the two halves disagree on four of
// the twenty-two texts the fixture records — `"10,5"`, `"1,000"`, `"Infinity"`
// and `"-Infinity"` — but `TryParseScalar` is `first || second`, and the `||`
// short-circuits past the two whose invariant half already answers, so what the
// port and the pin's method differ on is two: `"10,5"`, which the pin reads as
// 105, and `"1,000"`, which it reads as 1000. Ferroan refuses both, turning
// such a landmark into this leg's miss, and they are the same two under de-DE,
// where the halves disagree on seven. `fixtures/landmark/round.json`'s
// `scalars` section carries both halves' bits per text and the replay test
// asserts the divergence rather than hiding it. The wind row's
// thousands-separated `"1,0"` is the same shape.
// The body is read through `Util.UTF8.GetString` (66), which is
// `Encoding.UTF8` (`Source/OpenSim.Framework/Util.cs` 253) and so replaces an
// invalid sequence with U+FFFD rather than throwing; Ferroan's is
// `String::from_utf8_lossy`, which replaces per maximal invalid subsequence.
// The two rules are not the same one, and no recorded input tells them apart:
// `fixtures/landmark/round.json`'s `utf8` section holds the one probe,
// `[0x41, 0xC3, 0x28, 0xFF, 0x42]`, which both answer alike as
// `A<U+FFFD>(<U+FFFD>B`, and of the four adversarial decode rows carrying
// invalid bytes two hold `c3 28` inside a document — one in a line the walk
// ignores, which reads, and one as the `region_id` value, which throws — while
// the other two are the whole body, a lone `c3` and a lone `ff 41 42`, and both
// throw. The decode's test asserts that recorded spelling, so the agreement is
// witnessed and the rule difference is recorded in `docs/found/Q482e.md`
// rather than measured.
// Ferroan changes:
// Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `AssetLandmark` — the pin's decode of a landmark asset's text (Q482e).
//!
//! `llTeleportAgent`'s landmark leg reads the named item's asset and builds an
//! `AssetLandmark` from it (`Source/Phlox.ScriptEngine/LSLSystemAPI.cs`
//! 4619-4626 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), and the
//! decode is `AssetLandmark.InternData()`: the asset's bytes read as text, one
//! `key value` pair per line, matched by key and not by position or column, so
//! a short line, a missing optional line, extra spaces or CRLF endings do not
//! stop the landmark being read. `region_id` and `local_pos` are required;
//! `region_handle` (written by the simulator) and `gatekeeper` (written for
//! Hypergrid) are optional, and `Landmark version` is read but never enforced.
//!
//! This is **not** the walk `llRequestInventoryData` runs. That one is an
//! ad-hoc `StartsWith`/`Split(' ')` scan over four fixed keywords with exact
//! part counts and a `float.Parse` that throws, it never fails as a whole, and
//! it answers the asking script with the region's own corner folded in
//! (`inventory_edits::parse_landmark_text`, Q448). The two agree on the four
//! lines a viewer writes and disagree on everything else: a reordered document,
//! a tab separator, a repeated key, a fifth scalar, a comma decimal and a body
//! that is not UTF-8 all read differently in each. `AssetLandmark` is the one
//! the teleport leg ports, because the teleport leg is the one that calls it.
//!
//! The two refusals are the pin's `FormatException`, which its own caller
//! catches and turns into a null landmark and one shout
//! (`LSLSystemAPI.cs` 4625 and 4628-4632). Ferroan has no exception to throw
//! and no caller that catches one, so the refusals are variants and the leg
//! maps both to that one shout.

use uuid::Uuid;

use crate::inventory_edits::{dotnet_single_parse, dotnet_ulong_parse};

/// `AssetType.Landmark` as an `AssetBase.Type` byte.
///
/// The teleport leg type-checks the asset as well as the inventory item
/// (`asset.Type == (sbyte)AssetType.Landmark`, `LSLSystemAPI.cs` 4622 at
/// Pin10), and the door's answer carries the asset's own type code rather than
/// only its bytes. [`super::inventory_edits::ASSET_TYPE_LANDMARK`] is the same
/// 3 in the `i32` column a task-inventory row carries; this is the `i8` the
/// asset service's reply spells it in.
pub const ASSET_LANDMARK_TYPE_CODE: i8 = 3;

/// What `AssetLandmark` holds once `InternData()` has run.
///
/// The five fields the pin declares at 35-39, in its order. `Position`,
/// `RegionHandle` and `RegionID` are the three the teleport leg reads;
/// `Version` is read and never enforced, and `Gatekeeper` is written for
/// Hypergrid, whose `RequestTeleportLandmark` override
/// (`HGEntityTransferModule.cs` 549 onward) Ferroan does not port — both are
/// carried because the decode produces them and the pin's own tests read them.
///
/// The pin's class derives from `AssetBase` and so also carries the asset's
/// bytes in `Data`, which `EntityTransferModule.RequestTeleportLandmark`
/// re-checks for null and empty at 1645-1646. Ferroan's door
/// answers an absent, empty or undecodable body as [`Missing`] before the
/// decode is ever reached (`crates/ferroan-region/src/remote_asset.rs`'s
/// `AssetClient::get`), so that guard has no input here and the bytes are not
/// copied into this struct.
#[derive(Clone, Debug, PartialEq)]
pub struct AssetLandmark {
    /// `Landmark version <n>`, `int.TryParse` with `NumberStyles.Integer` and
    /// the invariant culture (84). A line whose number does not parse leaves
    /// this at zero, as the pin's `out` parameter does, and a later `Landmark`
    /// line replaces it either way.
    pub version: i32,
    /// `region_id <uuid>`, `UUID.TryParse` and not nil (88). The walk refuses
    /// a document whose last such line is absent, unparsable or nil.
    pub region_id: Uuid,
    /// `local_pos <x> <y> <z>`, three scalars (91-97). The pin reads the first
    /// three of however many the line splits into and ignores the rest.
    pub position: [f32; 3],
    /// `region_handle <handle>`, `ulong.TryParse` with `NumberStyles.Integer`
    /// and the invariant culture (100). A line whose handle does not parse
    /// leaves this at zero. Optional: a landmark written without it reads.
    pub region_handle: u64,
    /// `gatekeeper <url>` (103-105). Empty unless a line names one, and the
    /// last such line wins.
    pub gatekeeper: Box<str>,
}

/// Why the decode refused, or what it read.
///
/// The two refusals are the pin's `FormatException` messages verbatim, kept as
/// variants because a Rust port has no exception for its caller to catch and
/// the caller's own answer — one shout, no teleport — is the same for both.
#[derive(Clone, Debug, PartialEq)]
pub enum LandmarkDecode {
    /// The document carried a usable `region_id` and `local_pos`.
    Parsed(AssetLandmark),
    /// `throw new FormatException("landmark has no valid region_id")` (109-110).
    NoRegionId,
    /// `throw new FormatException("landmark has no valid local_pos")` (111-112).
    /// The second refusal in the pin's order and the decode's: region is the
    /// check both reach first (109-110), so a document missing both reports
    /// [`NoRegionId`], as the table below asserts.
    NoLocalPos,
}

/// `InternData()` (64-113): the walk over the asset's bytes.
///
/// `data` is the asset body and comes from outside the process, so every step
/// is bounded and none can panic: the body is already capped before the door
/// answers (`region.landmark-text-bytes`, and `asset.remote-body` behind it),
/// the lossy decode cannot fail, and the two slices the key/value split takes
/// are at ASCII boundaries — the separator is a space or a tab, and `"version"`
/// is ASCII, so `&value[7..]` is too.
///
/// Assignments are plain, so the **last** occurrence of a key wins and a later
/// `region_id` or `local_pos` line that does not parse clears the flag an
/// earlier one set. That is the pin's own shape (`haveRegion =` and
/// `havePosition =` are assignments inside the loop, not `||=`), and it is why
/// a document can name a valid region and still be refused.
#[must_use]
pub fn decode_asset_landmark(data: &[u8]) -> LandmarkDecode {
    // `Util.UTF8.GetString(Data)` (66), and `Data is null` cannot reach here:
    // the door answers a null or empty body before the decode.
    let text = String::from_utf8_lossy(data);
    // The field initialisers at 35-39: a zeroed position, a nil identifier,
    // an empty gatekeeper and zero for both numbers.
    let mut version: i32 = 0;
    let mut region_id = Uuid::nil();
    let mut position = [0f32; 3];
    let mut region_handle: u64 = 0;
    let mut gatekeeper: Box<str> = Box::from("");
    let mut have_region = false;
    let mut have_position = false;

    for raw_line in text.split('\n') {
        let line = raw_line.trim();
        // `IndexOfAny(Separators)`, and a line with no separator is not a pair.
        let Some(sep) = line.find([' ', '\t']) else {
            continue;
        };
        let key = &line[..sep];
        let value = line[sep + 1..].trim();

        match key {
            "Landmark" => {
                // `StartsWith("version", StringComparison.Ordinal)`, then
                // `Substring(7).Trim()`. The keyword is seven ASCII bytes, so
                // stripping it yields exactly the slice the pin's `Substring(7)`
                // reads, and a value of exactly `version` leaves the empty
                // remainder and the number at zero.
                if let Some(remainder) = value.strip_prefix("version") {
                    version = ferroan_services::parse_i32(remainder.trim()).unwrap_or(0);
                }
            }
            "region_id" => {
                // Assigned only when it parses: the pin's `out` parameter and
                // the refusal below make the failed case unobservable, and
                // keeping the last identifier that read is the shape the walk
                // has everywhere else.
                if let Some(parsed) = ferroan_services::parse_uuid(value) {
                    region_id = parsed;
                    have_region = !parsed.is_nil();
                } else {
                    have_region = false;
                }
            }
            "local_pos" => {
                // `Split(Separators, RemoveEmptyEntries)` keeps the pin's
                // tolerance of a doubled separator and refuses a line with fewer
                // than three scalars. The `&&` chain's partial assignment is
                // unobservable — a chain that fails leaves `have_position` false
                // and the document is refused — so this reads all three or none.
                let scalars = value
                    .split([' ', '\t'])
                    .filter(|scalar| !scalar.is_empty())
                    .collect::<Vec<_>>();
                match scalars.as_slice() {
                    [first, second, third, ..] => {
                        let (Some(x), Some(y), Some(z)) = (
                            dotnet_single_parse(first),
                            dotnet_single_parse(second),
                            dotnet_single_parse(third),
                        ) else {
                            have_position = false;
                            continue;
                        };
                        position = [x, y, z];
                        have_position = true;
                    }
                    _ => have_position = false,
                }
            }
            "region_handle" => region_handle = dotnet_ulong_parse(value).unwrap_or(0),
            "gatekeeper" => gatekeeper = Box::from(value),
            // Any other key is ignored, as the pin's `switch` leaves it.
            _ => {}
        }
    }

    if !have_region {
        return LandmarkDecode::NoRegionId;
    }
    if !have_position {
        return LandmarkDecode::NoLocalPos;
    }
    LandmarkDecode::Parsed(AssetLandmark {
        version,
        region_id,
        position,
        region_handle,
        gatekeeper,
    })
}

/// The landmark oracle replay: `fixtures/landmark/round.json`, recorded from
/// the pinned C# by `cargo xtask landmark generate`, replayed through this
/// module's decode and the two scalar ports it reuses. See
/// `tools/landmark-oracle/README.md`.
#[cfg(test)]
#[path = "landmark_oracle_tests.rs"]
mod landmark_oracle_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// The identifier the pin's own `AssetLandmarkTests` uses.
    const REGION: &str = "6a5d2c1e-0f3b-4a7d-9e8c-1b2a3c4d5e6f";
    /// The handle the pin's own tests use.
    const HANDLE: u64 = 1099511628032000;

    /// The four lines `InventoryAccessModule.GenerateLandmark` writes
    /// (`Source/OpenSim.Region.CoreModules/Framework/InventoryAccess/
    /// InventoryAccessModule.cs` 304-313 at Pin10), which is the text a viewer
    /// reads back from a landmark this simulator wrote.
    const WRITTEN: &str = "Landmark version 2\nregion_id 6a5d2c1e-0f3b-4a7d-9e8c-1b2a3c4d5e6f\n\
local_pos 10 20 30\nregion_handle 1099511628032000\n";

    #[test]
    fn a_landmark_this_simulator_wrote_reads_back() {
        assert_eq!(
            decode_asset_landmark(WRITTEN.as_bytes()),
            LandmarkDecode::Parsed(AssetLandmark {
                version: 2,
                region_id: REGION.parse().unwrap(),
                position: [10.0, 20.0, 30.0],
                region_handle: HANDLE,
                gatekeeper: Box::from(""),
            })
        );
    }

    #[test]
    fn a_hypergrid_landmark_is_read_with_its_gatekeeper() {
        let text = format!("{WRITTEN}gatekeeper hg.example:8002\n");
        match decode_asset_landmark(text.as_bytes()) {
            LandmarkDecode::Parsed(landmark) => {
                assert_eq!(&*landmark.gatekeeper, "hg.example:8002");
                assert_eq!(landmark.version, 2);
            }
            other => panic!("the gatekeeper line refused the landmark: {other:?}"),
        }
    }

    /// `AShortOrReorderedLandmarkIsRead`: the optional and the ordering legs.
    #[test]
    fn a_short_or_reordered_landmark_is_read() {
        // No `region_handle` at all.
        let no_handle = format!("Landmark version 2\nregion_id {REGION}\nlocal_pos 1 2 3\n");
        match decode_asset_landmark(no_handle.as_bytes()) {
            LandmarkDecode::Parsed(landmark) => assert_eq!(landmark.region_handle, 0),
            other => panic!("a landmark with no handle was refused: {other:?}"),
        }
        // `region_handle` with no value, and with a trailing space.
        for line in ["region_handle", "region_handle "] {
            let text = format!("Landmark version 2\nregion_id {REGION}\nlocal_pos 1 2 3\n{line}\n");
            match decode_asset_landmark(text.as_bytes()) {
                LandmarkDecode::Parsed(landmark) => assert_eq!(landmark.region_handle, 0),
                other => panic!("`{line}` was refused: {other:?}"),
            }
        }
        // CRLF endings and extra spaces inside a line.
        let messy = "Landmark  version   2 \r\n  region_id   6a5d2c1e-0f3b-4a7d-9e8c-1b2a3c4d5e6f\r\n\
local_pos\t1\t2\t3\r\n";
        match decode_asset_landmark(messy.as_bytes()) {
            LandmarkDecode::Parsed(landmark) => {
                assert_eq!(landmark.version, 2);
                assert_eq!(landmark.position, [1.0, 2.0, 3.0]);
            }
            other => panic!("the CRLF form was refused: {other:?}"),
        }
        // Reordered: the position before the identifier.
        let reordered = format!("local_pos 4 5 6\nregion_id {REGION}\n");
        match decode_asset_landmark(reordered.as_bytes()) {
            LandmarkDecode::Parsed(landmark) => assert_eq!(landmark.position, [4.0, 5.0, 6.0]),
            other => panic!("the reordered form was refused: {other:?}"),
        }
    }

    /// `ALandmarkWithoutRegionOrPositionIsRefused`, its nine inline cases and
    /// the two messages the pin throws.
    #[test]
    fn a_landmark_without_region_or_position_is_refused() {
        let cases = [
            ("", LandmarkDecode::NoRegionId),
            ("not a landmark", LandmarkDecode::NoRegionId),
            ("Landmark version 2", LandmarkDecode::NoRegionId),
            ("Landmark version 2\n", LandmarkDecode::NoRegionId),
            ("region_id\n", LandmarkDecode::NoRegionId),
            ("region_id \n", LandmarkDecode::NoRegionId),
            ("region_id 1234\n", LandmarkDecode::NoRegionId),
            (
                "region_id 6a5d2c1e-0f3b-4a7d-9e8c-1b2a3c4d5e6f\n",
                LandmarkDecode::NoLocalPos,
            ),
            (
                "region_id 6a5d2c1e-0f3b-4a7d-9e8c-1b2a3c4d5e6f\nlocal_pos\n",
                LandmarkDecode::NoLocalPos,
            ),
            (
                "region_id 00000000-0000-0000-0000-000000000000\nlocal_pos 1 2 3\n",
                LandmarkDecode::NoRegionId,
            ),
        ];
        for (text, expected) in cases {
            assert_eq!(
                decode_asset_landmark(text.as_bytes()),
                expected,
                "the case {text:?} read differently"
            );
        }
    }

    /// The walk's own shape: matched by key, last occurrence wins, and a line
    /// with no separator is not a pair.
    #[test]
    fn the_last_line_of_a_key_wins_and_an_unparsable_one_refuses() {
        // A valid identifier and then an invalid one: the pin assigns
        // `haveRegion` rather than or-ing into it, so the document is refused.
        let cleared = format!("region_id {REGION}\nregion_id 1234\nlocal_pos 1 2 3\n");
        assert_eq!(
            decode_asset_landmark(cleared.as_bytes()),
            LandmarkDecode::NoRegionId
        );
        // The other order reads.
        let restored = format!("region_id 1234\nregion_id {REGION}\nlocal_pos 1 2 3\n");
        match decode_asset_landmark(restored.as_bytes()) {
            LandmarkDecode::Parsed(landmark) => {
                assert_eq!(landmark.region_id, REGION.parse::<Uuid>().unwrap());
            }
            other => panic!("the later identifier was not the one read: {other:?}"),
        }
        // A repeated `local_pos` where the last has too few scalars.
        let short = format!("region_id {REGION}\nlocal_pos 1 2 3\nlocal_pos 4 5\n");
        assert_eq!(
            decode_asset_landmark(short.as_bytes()),
            LandmarkDecode::NoLocalPos
        );
        // A line that is only a keyword is skipped, not read as an empty value.
        let bare = format!("region_id {REGION}\nlocal_pos\ngatekeeper\nlocal_pos 7 8 9\n");
        match decode_asset_landmark(bare.as_bytes()) {
            LandmarkDecode::Parsed(landmark) => {
                assert_eq!(landmark.position, [7.0, 8.0, 9.0]);
                assert_eq!(&*landmark.gatekeeper, "");
            }
            other => panic!("a bare keyword line was read as a pair: {other:?}"),
        }
        // A key the switch does not name is ignored, and a fifth scalar too.
        let extra = format!(
            "region_id {REGION}\nlocal_pos 1 2 3 4 5\nregion_name somewhere\nregion_handle 12\n"
        );
        match decode_asset_landmark(extra.as_bytes()) {
            LandmarkDecode::Parsed(landmark) => {
                assert_eq!(landmark.position, [1.0, 2.0, 3.0]);
                assert_eq!(landmark.region_handle, 12);
            }
            other => panic!("an unnamed key or a fifth scalar refused the landmark: {other:?}"),
        }
    }

    /// `Landmark version` is read but never enforced: an unparseable number, a
    /// missing one and a number past `int` all leave it at zero and read.
    #[test]
    fn the_version_line_is_read_and_never_enforced() {
        for (value, expected) in [
            ("Landmark version 2", 2),
            ("Landmark version", 0),
            ("Landmark version x", 0),
            ("Landmark version 2147483648", 0),
            ("Landmark version -1", -1),
            ("Landmark version  07 ", 7),
            ("Landmark versionless", 0),
        ] {
            let text = format!("{value}\nregion_id {REGION}\nlocal_pos 1 2 3\n");
            match decode_asset_landmark(text.as_bytes()) {
                LandmarkDecode::Parsed(landmark) => {
                    assert_eq!(landmark.version, expected, "the line {value:?} read wrong")
                }
                other => panic!("the line {value:?} refused the landmark: {other:?}"),
            }
        }
    }

    /// The scalar parse is the invariant `NumberStyles.Float` one and not the
    /// current-culture fallback, so a comma decimal is refused here where the
    /// dataserver walk refuses it too and a group separator would be a
    /// thousands separator under the walk's wider overload.
    #[test]
    fn a_comma_decimal_is_refused_and_an_exponent_is_read() {
        for (scalar, expected) in [
            ("10", 10.0f32),
            ("10.5", 10.5),
            (".5", 0.5),
            ("5.", 5.0),
            ("+3", 3.0),
            ("-0", -0.0),
            ("1e5", 100000.0),
            ("1E-2", 0.01),
            ("1e38", 1e38),
        ] {
            let text = format!("region_id {REGION}\nlocal_pos {scalar} 0 0\n");
            match decode_asset_landmark(text.as_bytes()) {
                LandmarkDecode::Parsed(landmark) => {
                    assert_eq!(
                        landmark.position[0], expected,
                        "the scalar {scalar:?} read wrong"
                    )
                }
                other => panic!("the scalar {scalar:?} refused the landmark: {other:?}"),
            }
        }
        for scalar in ["10,5", "1,000", "0x10", "1d", "1_000", "INF", "1.2.3"] {
            let text = format!("region_id {REGION}\nlocal_pos {scalar} 0 0\n");
            assert_eq!(
                decode_asset_landmark(text.as_bytes()),
                LandmarkDecode::NoLocalPos,
                "the scalar {scalar:?} was read"
            );
        }
    }

    /// The body comes from outside: invalid UTF-8 is replaced rather than
    /// refused, and the walk still reads the keys around it.
    #[test]
    fn a_body_that_is_not_utf8_is_replaced_and_not_refused() {
        let mut body = format!("region_id {REGION}\nlocal_pos 1 2 3\n").into_bytes();
        body.extend_from_slice(b"gatekeeper \xC3\x28\xFF\xFE tail\n");
        match decode_asset_landmark(&body) {
            LandmarkDecode::Parsed(landmark) => {
                // The invalid sequences became replacement characters rather
                // than a refusal, and the value around them survived. The exact
                // spelling of each replacement is the oracle's to record and
                // not this test's to assume.
                assert!(!landmark.gatekeeper.is_empty());
                assert!(landmark.gatekeeper.contains('\u{FFFD}'));
                assert!(landmark.gatekeeper.ends_with("tail"));
            }
            other => panic!("the invalid bytes refused the landmark: {other:?}"),
        }
        // A body that is nothing but invalid bytes reads as no pairs at all.
        assert_eq!(
            decode_asset_landmark(&[0xC3, 0x28, 0xFF, 0xFE]),
            LandmarkDecode::NoRegionId
        );
        // An empty body — the door answers it before here, and the decode must
        // not panic if one ever arrives.
        assert_eq!(decode_asset_landmark(&[]), LandmarkDecode::NoRegionId);
    }

    /// `AssetType.Landmark` as the asset's own type byte, the check the
    /// teleport leg runs on the door's answer and the dataserver walk does not.
    #[test]
    fn the_asset_type_code_is_the_inventory_column_s() {
        assert_eq!(
            ASSET_LANDMARK_TYPE_CODE as i32,
            crate::inventory_edits::ASSET_TYPE_LANDMARK
        );
    }
}
