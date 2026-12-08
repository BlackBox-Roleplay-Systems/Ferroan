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
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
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
// From HalcyonGrid/phlox (Source/Halcyon.Phlox/VM/PostedEvent.cs and
// Source/Halcyon.Phlox/VM/DetectVariables.cs, commit e805a56).
// Licence: Apache License 2.0, see ThirdPartyLicenses/Phlox.txt and
// licenses/Phlox.txt. Modified 2026 by Legion Builds. This file was changed:
// it keeps the detect array a posted event carries as a Rust record type,
// with the fields the P4.5 row and the recording name and the getters' read
// rule under them. It is not the VM.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.ScriptEngine.Shared/Helpers.cs
//     (DetectParams: the type flags at 97–101, the constructor defaults at
//      103–116, initializeSurfaceTouch at 156–164, the Populate position copy
//      at 203, and EventParams at 323)
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (GetDetect at 5196–5199, InvalidDetect, and the llDetected* getters at
//      5215–5253)
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//     (PostScriptEvent attaching the DetectVars at 1790, ConvertDetectParams
//      at 2477–2510)
//   Source/InWorldz.Phlox/VM/PostedEvent.cs (the DetectVariables[] at 22)
//   Source/InWorldz.Phlox/VM/DetectVariables.cs (the Pos and TouchPos fields)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The C# sources are not copied; the notices above are kept as
// docs/PORTING.md requires.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: GPL-3.0-or-later

//! The detect parameters of one posted event (P4.5) and the P4.19a recording
//! they are matched against.
//!
//! `fixtures/script-oracle/detect.txt` is written by `tools/script-oracle`
//! (P4.19): a real Phlox engine at the pin ran P4.5's detect script, a touch
//! came through the scene's own grab path, and the script's own
//! `llMessageLinked` posted a link message. The file carries both layers of
//! that one run: the detect record each posted event holds, and what the
//! script's `llDetected*` getters read of it.
//!
//! [`DetectVars`] is the detect array one posted event carries: the
//! `DetectVariables[]` Phlox stores on the posted event (`PostedEvent.cs` 22,
//! filled by `ConvertDetectParams`, `PhloxEngine.cs` 2477–2510, under the
//! `EventParams` shape at `Helpers.cs` 323). A touch event carries one
//! [`DetectRecord`] and a link message carries the empty array.
//! [`DetectRecord`] holds the fields the row and the recording name, with the
//! `DetectParams` defaults (`Helpers.cs` 95–164): nil keys, link number 0,
//! the detected position and the touch position zero, and the invalid touch
//! surface — face −1 and touch ST and UV (−1, −1, 0). The detected position
//! is the record's `Pos`, which `ConvertDetectParams` stores from
//! `DetectParams.Position` (`PhloxEngine.cs` 2491) — for a touch on a
//! presence, the avatar's absolute position the `Populate` copy takes
//! (`Helpers.cs` 203). The touch position is `TouchPos`, stored from
//! `DetectParams.TouchPos` (`PhloxEngine.cs` 2499, `Helpers.cs` 161): the
//! position the grab's surface data carried, zero when it carried none. The
//! other `DetectParams` fields (name, rotation, velocity, grab, normal,
//! binormal, type and damage) come with the rows that exercise them
//! (P4.8, P4.20, stage 2); the five `Type` flag constants are here, but the
//! `Type` field and the `llDetectedType` that reads it are not.
//!
//! The getters follow `GetDetect` (`LSLSystemAPI.cs` 5196–5211): an index
//! outside `0 <= n < len` answers the invalid record — touch face −1 and
//! touch ST and UV (−1, −1, 0), nil keys, link number 0 — which is what the
//! script read of the link message's empty array in the recording. The
//! script-visible `llDetected*` functions are stage 2; this is the data and
//! the read rule under them. The index comes from a script, so it is checked
//! before it is used, and no read panics.
//!
//! The tests match the recording, and in both the expected values are the
//! recording, not the cited lines:
//! `the_detect_recording_matches_the_p4_19a_row` (P4.19a, Q257) checks what
//! Phlox posted and what the script read of it, and
//! `the_ferroan_detect_parameters_match_the_p4_19a_recording` (P4.5, Q239)
//! posts the two events through the script's event queue — the array rides
//! the queued event, as `PostedEvent.DetectVars` does in Phlox — and runs
//! Ferroan's own records and getters over the popped arrays against the same
//! file.

/// `UUID.Zero.ToString()`: the nil key. An out-of-range `llDetectedKey` and
/// `llDetectedOwner` answer it — `GetDetect`'s invalid record has null keys,
/// and the getters fall back to `UUID.Zero.ToString()`
/// (`LSLSystemAPI.cs` 5207–5216).
pub const NIL_KEY: &str = "00000000-0000-0000-0000-000000000000";

/// `TOUCH_INVALID_FACE` (−1): the touch face of an out-of-range read, and the
/// `DetectParams` default (`Helpers.cs` 163).
pub const TOUCH_INVALID_FACE: i32 = -1;

/// `TOUCH_INVALID_TEXCOORD`: the touch ST and UV of an out-of-range read, and
/// the `DetectParams` default (`Helpers.cs` 158, 162).
pub const TOUCH_INVALID_TEXCOORD: [f32; 3] = [-1.0, -1.0, 0.0];

/// `DetectParams.Type` flags (`Helpers.cs` 97–101). `llDetectedType` reads
/// them; the field and that getter come with the rows that exercise them.
pub const DETECT_TYPE_AGENT: i32 = 1;
/// `DetectParams.Type`, the prim is active.
pub const DETECT_TYPE_ACTIVE: i32 = 2;
/// `DetectParams.Type`, the prim is passive.
pub const DETECT_TYPE_PASSIVE: i32 = 4;
/// `DetectParams.Type`, the prim is scripted.
pub const DETECT_TYPE_SCRIPTED: i32 = 8;
/// `DetectParams.Type`, an OpenSimulator NPC.
pub const DETECT_TYPE_OS_NPC: i32 = 0x0100_0000;

/// One detect record: the fields the P4.5 row and the P4.19a recording name,
/// from the Phlox `DetectVariables` that `ConvertDetectParams` fills
/// (`PhloxEngine.cs` 2477–2510). The keys are the canonical UUID text Phlox
/// stores (`Key.ToString()` and its two neighbours at 2486–2494), and the
/// positions are the `float` triples the grab carried.
#[derive(Clone, Debug, PartialEq)]
pub struct DetectRecord {
    /// The detected object's or agent's key.
    pub key: String,
    /// The owner of the detected object, or the touching agent's own key.
    pub owner: String,
    /// The group captured with the event.
    pub group: String,
    /// The detected object's or agent's world position: the record's `Pos`,
    /// stored from `DetectParams.Position` (`PhloxEngine.cs` 2491). For a
    /// touch on a presence this is the avatar's absolute position, which the
    /// `Populate` copy takes (`Helpers.cs` 203). Zero in the default record.
    pub pos: [f32; 3],
    /// The link number of the detected prim within its linkset.
    pub link_number: i32,
    /// The touched face, or [`TOUCH_INVALID_FACE`].
    pub touch_face: i32,
    /// The touch ST on that face, or [`TOUCH_INVALID_TEXCOORD`].
    pub touch_st: [f32; 3],
    /// The touch UV on that face, or [`TOUCH_INVALID_TEXCOORD`].
    pub touch_uv: [f32; 3],
    /// The touch position the grab's surface data carried, stored from
    /// `DetectParams.TouchPos` (`PhloxEngine.cs` 2499, `Helpers.cs` 161):
    /// zero when the surface data carried none. Zero in the default record.
    pub touch_pos: [f32; 3],
}

impl Default for DetectRecord {
    /// The `DetectParams` constructor (`Helpers.cs` 103–116) with
    /// `initializeSurfaceTouch` (156–164): nil keys, link number 0, the
    /// position and the touch position zero (`Position`, 111; `touchPos`,
    /// 161), touch face −1 and touch ST and UV (−1, −1, 0). The same values
    /// an out-of-range read answers, `InvalidDetect` (`LSLSystemAPI.cs`
    /// 5207–5214) and the getters' nil-key fallback together.
    fn default() -> Self {
        Self {
            key: NIL_KEY.to_owned(),
            owner: NIL_KEY.to_owned(),
            group: NIL_KEY.to_owned(),
            pos: [0.0; 3],
            link_number: 0,
            touch_face: TOUCH_INVALID_FACE,
            touch_st: TOUCH_INVALID_TEXCOORD,
            touch_uv: TOUCH_INVALID_TEXCOORD,
            touch_pos: [0.0; 3],
        }
    }
}

/// The detect records one posted event carries, the `DetectVariables[]` on
/// Phlox's `PostedEvent` (`PostedEvent.cs` 22). A touch event carries one
/// record and a link message the empty array (P4.5). The rows that post the
/// other kinds (P4.8 sensors, P4.20 touch and collision) build what they
/// carry from this type.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DetectVars(Vec<DetectRecord>);

impl DetectVars {
    /// The empty array: what a link message posts.
    pub fn empty() -> Self {
        Self(Vec::new())
    }

    /// The one-record array: what a touch posts.
    pub fn one(record: DetectRecord) -> Self {
        Self(vec![record])
    }

    /// How many records the event carries.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// The event carries no record, as a link message's array is empty.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The record at `n`, or `None` when `n` is outside the array. This is
    /// `GetDetect`'s range (`LSLSystemAPI.cs` 5199): `0 <= n < len`. The
    /// index comes from a script, so it is checked here and never used raw.
    pub fn get(&self, n: i32) -> Option<&DetectRecord> {
        usize::try_from(n).ok().and_then(|index| self.0.get(index))
    }

    /// `llDetectedKey` (`LSLSystemAPI.cs` 5215): the record's key, or
    /// [`NIL_KEY`] out of range.
    pub fn key(&self, n: i32) -> &str {
        self.get(n).map_or(NIL_KEY, |record| record.key.as_str())
    }

    /// `llDetectedOwner` (`LSLSystemAPI.cs` 5216): the record's owner, or
    /// [`NIL_KEY`] out of range.
    pub fn owner(&self, n: i32) -> &str {
        self.get(n).map_or(NIL_KEY, |record| record.owner.as_str())
    }

    /// `llDetectedLinkNumber` (`LSLSystemAPI.cs` 5247): the record's link
    /// number, or 0 out of range.
    pub fn link_number(&self, n: i32) -> i32 {
        self.get(n).map_or(0, |record| record.link_number)
    }

    /// `llDetectedTouchFace` (`LSLSystemAPI.cs` 5249): the record's face, or
    /// [`TOUCH_INVALID_FACE`] out of range.
    pub fn touch_face(&self, n: i32) -> i32 {
        self.get(n)
            .map_or(TOUCH_INVALID_FACE, |record| record.touch_face)
    }

    /// `llDetectedTouchST` (`LSLSystemAPI.cs` 5252): the record's ST, or
    /// [`TOUCH_INVALID_TEXCOORD`] out of range.
    pub fn touch_st(&self, n: i32) -> [f32; 3] {
        self.get(n)
            .map_or(TOUCH_INVALID_TEXCOORD, |record| record.touch_st)
    }

    /// `llDetectedTouchUV` (`LSLSystemAPI.cs` 5253): the record's UV, or
    /// [`TOUCH_INVALID_TEXCOORD`] out of range.
    pub fn touch_uv(&self, n: i32) -> [f32; 3] {
        self.get(n)
            .map_or(TOUCH_INVALID_TEXCOORD, |record| record.touch_uv)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{DetectRecord, DetectVars, NIL_KEY, TOUCH_INVALID_FACE, TOUCH_INVALID_TEXCOORD};
    use crate::events::{EventQueue, Posted, PostedEvent};

    fn sha256(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// A canonical UUID string: the shape a key has in the recording.
    fn looks_like_key(text: &str) -> bool {
        let bytes = text.as_bytes();
        bytes.len() == 36
            && bytes.iter().enumerate().all(|(i, b)| match i {
                8 | 13 | 18 | 23 => *b == b'-',
                _ => b.is_ascii_hexdigit(),
            })
    }

    /// One detect record of the recording: the fields the row names. The
    /// touch position is not one of them — the row does not name it, and
    /// `the_ferroan_detect_parameters_match_the_p4_19a_recording` compares
    /// the record that carries it, field for field, with the recording.
    struct Record {
        key: String,
        owner: String,
        group: String,
        linknum: i64,
        face: i64,
        st: [f32; 3],
        uv: [f32; 3],
        pos: [f32; 3],
    }

    /// Three space-separated floats, from a `prim` or `toucher` line's `at`.
    fn floats(x: &str, y: &str, z: &str) -> [f32; 3] {
        [
            x.parse().unwrap_or_else(|_| panic!("not a float: {x}")),
            y.parse().unwrap_or_else(|_| panic!("not a float: {y}")),
            z.parse().unwrap_or_else(|_| panic!("not a float: {z}")),
        ]
    }

    /// A comma-separated triple, from the dump (`0.25,0.75,0`) or from the
    /// script's string cast (`<0.25000, 0.75000, 0.00000>`).
    fn triple(text: &str) -> [f32; 3] {
        let text = text.trim().trim_start_matches('<').trim_end_matches('>');
        let mut parts = text.split(',');
        let value = |part: Option<&str>| {
            part.map(str::trim)
                .and_then(|p| p.parse::<f32>().ok())
                .unwrap_or_else(|| panic!("not a float: {text:?}"))
        };
        [
            value(parts.next()),
            value(parts.next()),
            value(parts.next()),
        ]
    }

    /// The message bytes of a `said` line.
    fn unhex(hex: &str) -> String {
        let bytes: Vec<u8> = hex
            .as_bytes()
            .chunks(2)
            .map(|pair| {
                let digit = |c: u8| match c {
                    b'0'..=b'9' => c - b'0',
                    b'a'..=b'f' => c - b'a' + 10,
                    _ => panic!("not hex: {}", String::from_utf8_lossy(pair)),
                };
                (digit(pair[0]) << 4) | digit(pair[1])
            })
            .collect();
        String::from_utf8(bytes).unwrap()
    }

    /// The distance in representable f32 steps between two floats, across the
    /// sign boundary: the section 4 ulp compare.
    fn ulps_between(got: f32, want: f32) -> u32 {
        fn ordered(bits: u32) -> i64 {
            // A negative float counts the other way, so flip its bits to keep
            // the order monotonic, and place the positives above all of them.
            if bits & 0x8000_0000 != 0 {
                i64::from(!bits)
            } else {
                i64::from(bits) + (1_i64 << 31)
            }
        }
        let difference = ordered(got.to_bits()) - ordered(want.to_bits());
        difference.unsigned_abs() as u32
    }

    /// Section 4's float rule as this row applies it: a position float is
    /// compared as a named ulp count, never as a residual measured from
    /// Ferroan. The recording's ST, UV and position floats are the harness's
    /// own `float` literals dumped with "R", which round-trips an f32
    /// exactly, and they are parsed back here from the same text, so the
    /// named count is zero and the compare is equality: the bits must be
    /// equal.
    const POSITION_ULPS: u32 = 0;

    fn position_matches(got: [f32; 3], want: [f32; 3]) -> bool {
        got.iter()
            .copied()
            .zip(want)
            .all(|(g, w)| ulps_between(g, w) == POSITION_ULPS)
    }

    /// P4.19a's detect recording against the row: what Phlox posted, what the
    /// script read of it, and the numbers the row names. The expected numbers
    /// are the recording; the row itself gives the out-of-range face, ST and UV.
    #[test]
    fn the_detect_recording_matches_the_p4_19a_row() {
        let defaults = include_str!("../../../fixtures/script-oracle/default.txt");
        let flood = include_str!("../../../fixtures/script-oracle/flood.txt");
        let text = include_str!("../../../fixtures/script-oracle/detect.txt");
        let digest = include_str!("../../../fixtures/script-oracle/digest.txt");
        let script = include_str!("../../../fixtures/script-oracle/detect.lsl");

        // The digest covers the whole recording set, and the run is of this script.
        assert_eq!(
            sha256(format!("{defaults}{flood}{text}").as_bytes()),
            digest.trim()
        );

        let mut engine = None;
        let mut script_hash = None;
        let mut events: Vec<String> = Vec::new();
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        let mut records: BTreeMap<(&str, usize), Record> = BTreeMap::new();
        let mut said: Vec<(i64, String)> = Vec::new();
        let mut queue = None;
        let mut prim_pos = None;
        let mut toucher_pos = None;
        for line in text.lines() {
            let words: Vec<&str> = line.split(' ').collect();
            match words.as_slice() {
                ["pin", _] => {}
                ["prim", _name, _id, "owner", _owner, "at", x, y, z] => {
                    prim_pos = Some(floats(x, y, z))
                }
                ["toucher", _id, "at", x, y, z] => toucher_pos = Some(floats(x, y, z)),
                ["engine", name] => engine = Some(*name),
                ["script", hash] => script_hash = Some(*hash),
                ["event", name, outcome] => events.push(format!("{name} {outcome}")),
                ["detect", event, count] => {
                    let previous = counts.insert(*event, count.parse().unwrap());
                    assert_eq!(previous, None, "the recording counts {event} twice");
                }
                [
                    "detect",
                    event,
                    index,
                    "key",
                    key,
                    "owner",
                    owner,
                    "group",
                    group,
                    "linknum",
                    linknum,
                    "face",
                    face,
                    "st",
                    st,
                    "uv",
                    uv,
                    "pos",
                    pos,
                    "touchpos",
                    _,
                ] => {
                    let record = Record {
                        key: (*key).to_owned(),
                        owner: (*owner).to_owned(),
                        group: (*group).to_owned(),
                        linknum: linknum.parse().unwrap(),
                        face: face.parse().unwrap(),
                        st: triple(st),
                        uv: triple(uv),
                        pos: triple(pos),
                    };
                    let index: usize = index.parse().unwrap();
                    assert_eq!(
                        counts.get(*event),
                        Some(&(index + 1)),
                        "the record count of {event} does not hold its records"
                    );
                    let placed = records.insert((*event, index), record);
                    assert!(
                        placed.is_none(),
                        "the recording holds {event} {index} twice"
                    );
                }
                ["said", channel, hex] => {
                    let bytes: Vec<u8> = hex
                        .as_bytes()
                        .chunks(2)
                        .map(|pair| {
                            let digit = |c: u8| match c {
                                b'0'..=b'9' => c - b'0',
                                b'a'..=b'f' => c - b'a' + 10,
                                _ => panic!("not hex: {}", String::from_utf8_lossy(pair)),
                            };
                            (digit(pair[0]) << 4) | digit(pair[1])
                        })
                        .collect();
                    said.push((channel.parse().unwrap(), String::from_utf8(bytes).unwrap()));
                }
                ["queue", left] => queue = Some(*left),
                _ => panic!("unknown line in detect.txt: {line}"),
            }
        }

        // The run is the pin's Phlox on P4.5's script. The script has no
        // state_entry handler, so Phlox dropped that event; the two events the
        // row names ran.
        assert_eq!(engine, Some("InWorldz.Phlox"));
        assert_eq!(script_hash, Some(sha256(script.as_bytes()).as_str()));
        assert_eq!(
            events,
            ["STATE_ENTRY dropped", "TOUCH_START ran", "LINK_MESSAGE ran"]
        );
        assert_eq!(queue, Some("0"), "the script's queue is not empty");

        // One touch, an empty link-message array.
        assert_eq!(
            counts.get("TOUCH_START"),
            Some(&1),
            "the touch does not carry one record"
        );
        assert_eq!(
            counts.get("LINK_MESSAGE"),
            Some(&0),
            "the link message is not empty"
        );
        assert_eq!(
            counts.len(),
            2,
            "the recording holds more events than the row names"
        );
        let touch = records
            .get(&("TOUCH_START", 0))
            .expect("the touch record is missing");
        assert!(!records.contains_key(&("LINK_MESSAGE", 0)));
        assert!(looks_like_key(&touch.key));
        assert!(looks_like_key(&touch.owner));
        assert!(looks_like_key(&touch.group));

        // The record holds the detected avatar's absolute position: the
        // `Populate` copy (`Helpers.cs` 203) that `ConvertDetectParams`
        // stores as the record's `Pos` (`PhloxEngine.cs` 2491). The toucher
        // and the prim stand at different places in this recording, so a
        // match against the toucher line is a match against the avatar's
        // position and not the prim's, under the section 4 float rule.
        let toucher = toucher_pos.expect("the recording holds no toucher line");
        assert!(
            position_matches(touch.pos, toucher),
            "the record's position is not the toucher's absolute position"
        );
        let prim = prim_pos.expect("the recording holds no prim line");
        assert!(
            !position_matches(touch.pos, prim),
            "the record's position is the prim's, not the avatar's"
        );

        // The script's touch reads are the record's fields: keys and link
        // numbers exactly, and the face, ST and UV it holds.
        for (channel, _) in &said {
            assert_eq!(*channel, 0, "a say left channel 0");
        }
        assert_eq!(
            said.len(),
            12,
            "the script said more than the two handlers' reads"
        );
        let read = |prefix: &str| -> String {
            let found = said
                .iter()
                .find(|(_, message)| message.starts_with(prefix))
                .unwrap_or_else(|| panic!("the script never said {prefix:?}"));
            found
                .1
                .strip_prefix(prefix)
                .unwrap()
                .trim_start()
                .to_owned()
        };
        assert_eq!(read("touch key"), touch.key);
        assert_eq!(read("touch owner"), touch.owner);
        assert_eq!(read("touch linknum"), touch.linknum.to_string());
        assert_eq!(read("touch face"), touch.face.to_string());
        assert_eq!(triple(&read("touch st")), touch.st);
        assert_eq!(triple(&read("touch uv")), touch.uv);

        // The link message reads index 0 of an empty array: out of range, the
        // touch face is −1 and the touch ST and UV are (−1, −1, 0), as the row
        // names. Its keys and link number are the recording's own; the digest
        // pins them.
        assert_eq!(read("link face").parse::<i64>().unwrap(), -1);
        assert_eq!(triple(&read("link st")), [-1.0, -1.0, 0.0]);
        assert_eq!(triple(&read("link uv")), [-1.0, -1.0, 0.0]);
        let link_key = read("link key");
        let link_owner = read("link owner");
        assert!(
            looks_like_key(&link_key),
            "the link key is not a key: {link_key}"
        );
        assert!(
            looks_like_key(&link_owner),
            "the link owner is not a key: {link_owner}"
        );
        assert!(read("link linknum").parse::<i64>().is_ok());
    }

    /// P4.5 (Q239): Ferroan's own detect parameters against the P4.19a
    /// recording. The recording is a capture: the pin's Phlox ran P4.5's
    /// script, the touch came through the scene's own grab path, and the
    /// script said what its `llDetected*` getters read. This test builds the
    /// two events the row names — a touch with the one record the grab
    /// carried, and a link message with the empty array — posts them through
    /// the event queue the record rides on, as Phlox posts them with their
    /// `DetectVars` attached, and runs Ferroan's getters over the popped
    /// events' arrays, comparing those with the recording. The expected
    /// values are the recording's, not copied out of the cited lines; the row
    /// itself states the out-of-range face, ST and UV the recording's link
    /// reads carry.
    #[test]
    fn the_ferroan_detect_parameters_match_the_p4_19a_recording() {
        let defaults = include_str!("../../../fixtures/script-oracle/default.txt");
        let flood = include_str!("../../../fixtures/script-oracle/flood.txt");
        let text = include_str!("../../../fixtures/script-oracle/detect.txt");
        let digest = include_str!("../../../fixtures/script-oracle/digest.txt");
        let script = include_str!("../../../fixtures/script-oracle/detect.lsl");

        // The digest covers the whole recording set, and the run is of this script.
        assert_eq!(
            sha256(format!("{defaults}{flood}{text}").as_bytes()),
            digest.trim()
        );

        let mut pin = None;
        let mut engine = None;
        let mut script_hash = None;
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        let mut recorded: Option<DetectRecord> = None;
        let mut said: Vec<(i64, String)> = Vec::new();
        let mut toucher_pos = None;
        for line in text.lines() {
            let words: Vec<&str> = line.split(' ').collect();
            match words.as_slice() {
                ["pin", value] => pin = Some(*value),
                ["engine", value] => engine = Some(*value),
                ["script", hash] => script_hash = Some(*hash),
                ["detect", event, count] => {
                    let previous = counts.insert(*event, count.parse().unwrap());
                    assert_eq!(previous, None, "the recording counts {event} twice");
                }
                [
                    "detect",
                    event,
                    index,
                    "key",
                    key,
                    "owner",
                    owner,
                    "group",
                    group,
                    "linknum",
                    linknum,
                    "face",
                    face,
                    "st",
                    st,
                    "uv",
                    uv,
                    "pos",
                    pos,
                    "touchpos",
                    touchpos,
                ] => {
                    // The one record of the run is the touch's; the link
                    // message holds none.
                    assert_eq!((*event, *index), ("TOUCH_START", "0"));
                    assert!(recorded.is_none(), "the recording holds two records");
                    recorded = Some(DetectRecord {
                        key: (*key).to_owned(),
                        owner: (*owner).to_owned(),
                        group: (*group).to_owned(),
                        pos: triple(pos),
                        link_number: linknum.parse().unwrap(),
                        touch_face: face.parse().unwrap(),
                        touch_st: triple(st),
                        touch_uv: triple(uv),
                        touch_pos: triple(touchpos),
                    });
                }
                ["said", channel, hex] => said.push((channel.parse().unwrap(), unhex(hex))),
                ["toucher", _id, "at", x, y, z] => toucher_pos = Some(floats(x, y, z)),
                ["prim" | "event" | "queue", ..] => {}
                _ => panic!("unknown line in detect.txt: {line}"),
            }
        }

        // The run is the pin's Phlox on P4.5's script: Pin10 (D157).
        assert_eq!(pin, Some("7dbaf74dd6d4c520d31875b7e37a31fade29323a"));
        assert_eq!(engine, Some("InWorldz.Phlox"));
        assert_eq!(script_hash, Some(sha256(script.as_bytes()).as_str()));

        // A touch event carries one detect record; a link message the empty array.
        assert_eq!(
            counts.get("TOUCH_START"),
            Some(&1),
            "the touch does not carry one record"
        );
        assert_eq!(
            counts.get("LINK_MESSAGE"),
            Some(&0),
            "the link message is not empty"
        );
        // Phlox attaches the detect records when it posts the event
        // (`PhloxEngine.cs` 1790) and the getters read them from the running
        // event (`LSLSystemAPI.cs` 5198), so the two events the row names go
        // through the queue the record rides on: the touch is posted with the
        // one record the grab carried and the link message with the empty
        // array, and the popped events are what is compared with the
        // recording. A record that cannot survive the push and the pop fails
        // here.
        let fixture = recorded.expect("the recording's touch record");
        let mut queue = EventQueue::new();
        assert!(queue.push(PostedEvent::with_detect(
            Posted::Ordinary,
            DetectVars::one(fixture.clone()),
        )));
        assert!(queue.push(PostedEvent::with_detect(
            Posted::Ordinary,
            DetectVars::empty(),
        )));
        let touch_evt = queue.pop().expect("the touch event is queued");
        let link_evt = queue.pop().expect("the link message event is queued");
        assert!(queue.pop().is_none(), "the queue holds more events");
        let touch = touch_evt.detect();
        let link = link_evt.detect();
        assert_eq!(touch.len(), 1);
        assert!(link.is_empty());

        // The popped touch record is the recording's record, field for field,
        // and its position is the toucher's absolute position: the `Populate`
        // copy (`Helpers.cs` 203) that `ConvertDetectParams` stores as the
        // record's `Pos` (`PhloxEngine.cs` 2491), under the section 4 float
        // rule. The toucher and the prim stand at different places in the
        // recording, so the match is against the avatar's position and not
        // the prim's.
        let record = touch.get(0).expect("the popped touch carries its record");
        assert_eq!(record, &fixture);
        let toucher = toucher_pos.expect("the recording holds no toucher line");
        assert!(
            position_matches(record.pos, toucher),
            "the touch record's position is not the toucher's absolute position"
        );

        let read = |prefix: &str| -> String {
            let found = said
                .iter()
                .find(|(_, message)| message.starts_with(prefix))
                .unwrap_or_else(|| panic!("the script never said {prefix:?}"));
            found
                .1
                .strip_prefix(prefix)
                .unwrap()
                .trim_start()
                .to_owned()
        };
        for (channel, _) in &said {
            assert_eq!(*channel, 0, "a say left channel 0");
        }

        // The touch reads: Ferroan's getters answer what the script read of
        // Phlox's record — the keys and the link number exactly, the face
        // exactly, and the ST and UV under the section 4 float rule.
        assert_eq!(touch.key(0), read("touch key"));
        assert_eq!(touch.owner(0), read("touch owner"));
        assert_eq!(
            touch.link_number(0),
            read("touch linknum").parse::<i32>().unwrap()
        );
        assert_eq!(
            touch.touch_face(0),
            read("touch face").parse::<i32>().unwrap()
        );
        assert!(
            position_matches(touch.touch_st(0), triple(&read("touch st"))),
            "the touch ST is not the recording's"
        );
        assert!(
            position_matches(touch.touch_uv(0), triple(&read("touch uv"))),
            "the touch UV is not the recording's"
        );
        assert!(looks_like_key(touch.key(0)));
        assert!(looks_like_key(touch.owner(0)));

        // The link message reads index 0 of the empty array: out of range, the
        // face is −1 and the touch ST and UV are (−1, −1, 0), as the row names
        // and the recording's link reads carry, and the keys and link number
        // are the invalid record's nil key and 0.
        assert_eq!(link.touch_face(0), TOUCH_INVALID_FACE);
        assert_eq!(
            link.touch_face(0),
            read("link face").parse::<i32>().unwrap()
        );
        assert!(position_matches(link.touch_st(0), triple(&read("link st"))));
        assert!(position_matches(link.touch_uv(0), triple(&read("link uv"))));
        assert_eq!(link.key(0), NIL_KEY);
        assert_eq!(link.key(0), read("link key"));
        assert_eq!(link.owner(0), NIL_KEY);
        assert_eq!(link.owner(0), read("link owner"));
        assert_eq!(link.link_number(0), 0);
        assert_eq!(
            link.link_number(0),
            read("link linknum").parse::<i32>().unwrap()
        );

        // Out of range on the one-record set too: a negative index and the
        // index past the end answer the same invalid defaults, the row's own
        // statement of the out-of-range read.
        for outside in [-1, 1] {
            assert_eq!(touch.get(outside), None);
            assert_eq!(touch.touch_face(outside), TOUCH_INVALID_FACE);
            assert_eq!(touch.touch_st(outside), TOUCH_INVALID_TEXCOORD);
            assert_eq!(touch.touch_uv(outside), TOUCH_INVALID_TEXCOORD);
            assert_eq!(touch.key(outside), NIL_KEY);
            assert_eq!(touch.owner(outside), NIL_KEY);
            assert_eq!(touch.link_number(outside), 0);
        }
    }

    /// The default record is the invalid read: the `DetectParams` constructor
    /// defaults and `GetDetect`'s out-of-range answer are the same numbers,
    /// nil keys, 0, the position and the touch position zero, face −1 and ST
    /// and UV (−1, −1, 0).
    #[test]
    fn the_default_record_is_the_invalid_read() {
        let defaults = DetectRecord::default();
        assert_eq!(defaults.key, NIL_KEY);
        assert_eq!(defaults.owner, NIL_KEY);
        assert_eq!(defaults.group, NIL_KEY);
        assert_eq!(defaults.pos, [0.0; 3]);
        assert_eq!(defaults.link_number, 0);
        assert_eq!(defaults.touch_face, TOUCH_INVALID_FACE);
        assert_eq!(defaults.touch_st, TOUCH_INVALID_TEXCOORD);
        assert_eq!(defaults.touch_uv, TOUCH_INVALID_TEXCOORD);
        assert_eq!(defaults.touch_pos, [0.0; 3]);

        let empty = DetectVars::empty();
        assert_eq!(empty.get(0), None);
        assert_eq!(empty.key(0), NIL_KEY);
        assert_eq!(empty.owner(0), NIL_KEY);
        assert_eq!(empty.link_number(0), 0);
        assert_eq!(empty.touch_face(0), TOUCH_INVALID_FACE);
        assert_eq!(empty.touch_st(0), TOUCH_INVALID_TEXCOORD);
        assert_eq!(empty.touch_uv(0), TOUCH_INVALID_TEXCOORD);
        // A negative index is out of range too, and the i32 range's ends are
        // checked, never used raw.
        assert_eq!(empty.get(i32::MIN), None);
        assert_eq!(empty.get(i32::MAX), None);
    }
}
