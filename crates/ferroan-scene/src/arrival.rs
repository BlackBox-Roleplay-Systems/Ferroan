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
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs (ExtraFromXmlString
//     6833–6861, IsAttachmentCheckFull 816–820)
//   Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs (AddRestoredSceneObject
//     293–362, the position clamp)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs (IncomingCreateObject
//     3092–3162)
//   Source/OpenSim.Region.CoreModules/Framework/EntityTransfer/EntityTransferModule.cs
//     (HandleIncomingSceneObject 3062–3145, the refusal the outcome answers)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The inbound `CreateObject` (P2.10c, Q78): the job one arriving region's
//! POST hands the frame, the bool it answers with, and the two pure pieces of
//! the receiving path — the `extra` field read and the position clamp.
//!
//! The sender is `SimulationServiceConnector.CreateObject`
//! (`SimulationServiceConnector.cs` 499–540 at Pin10) and the receiver is
//! `ObjectHandlers.DoObjectPost` (`ObjectHandlers.cs` 102–246 at Pin10) into
//! `Scene.IncomingCreateObject` (`Scene.cs` 3092–3162 at Pin10). The HTTP
//! half lives in `ferroan-region` (`object_in.rs`); the gates and the commit
//! live on the frame thread, as D39 puts scene state.

use uuid::Uuid;

use crate::objects::ObjectGroup;

/// One arriving `CreateObject` body's scene half: the parsed `sog` group with
/// the entry position beside it.
#[derive(Clone, Debug)]
pub struct IncomingCreate {
    /// `s.DeserializeObject(sog)` — `SceneObjectSerializer.FromXml2Format`,
    /// parts root first as the reader lists them, with the source region's
    /// local ids and parent ids still on them: `Scene.AddSceneObject` forces
    /// every part's `LocalId` to 0 and `AttachToScene` allocates fresh ones
    /// (`Scene.cs` 3260–3262, `SceneObjectGroup.cs` 2377–2408 at Pin10).
    /// `from_item_id` is the `extra` field's value, as
    /// `ExtraFromXmlString` leaves it.
    pub group: ObjectGroup,
    /// The entry position `Vector3.TryParse` left: `new_position` when it
    /// parsed to finite values, otherwise zero. `HandleIncomingSceneObject`
    /// (`EntityTransferModule.cs` 3091–3092 at Pin10) overwrites the root's
    /// group position only when this is not zero, so a zero leaves the group
    /// where its XML put it.
    pub new_position: [f32; 3],
}

/// The bool `ObjectHandlers.RespondWithBool` (`ObjectHandlers.cs` 260–264 at
/// Pin10) answers: 200 with the raw `True` or `False`. The sending region's
/// `CanonicalizeResults` (`WebUtil.cs`) reads exactly those two words, and any
/// HTTP error keeps the source, so every refusal answers `Refused`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IncomingCreateOutcome {
    /// The object was taken in: `True`.
    Added,
    /// A gate refused it: `False`. The sending region keeps its source
    /// (`EntityTransferModule.cs` 2978–2988 at Pin9: the local delete runs
    /// only after the call succeeds).
    Refused,
}

/// The uuid forms the pin's two inbound reads accept, measured against the
/// shipped `UtopiaSkye.OpenMetaverse` 1.2.9 assemblies: `OSD.AsUUID` (the
/// `destination_uuid` coercion) and `UUID.TryParse` (the `ExtraFromXmlString`
/// parse, `SceneObjectGroup.cs` 6857–6859) agree on every form probed — the
/// strict 8-4-4-4-12 hyphenated form and the bare 32-digit form, both
/// case-insensitive, with spaces trimmed and only spaces: a tab fails.
/// Braces, parentheses, the `urn:` prefix, a 35th or 37th character and an
/// inner space all give `UUID.Zero`, and `default(UUID)` is `UUID.Zero`, so a
/// failed parse leaves the field's nil. `Uuid::parse_str` (uuid 1.29.3,
/// `parser.rs` 147–168) is looser — it also reads the braced and `urn:uuid:`
/// forms and trims nothing — so the shape is checked first, the spaces both
/// measured parses trim are trimmed here, and `Uuid::parse_str` only
/// completes an already-valid shape.
pub fn strict_uuid(text: &str) -> Option<Uuid> {
    let text = text.trim_matches(' ');
    let bytes = text.as_bytes();
    let valid = match bytes.len() {
        36 => {
            [(8, b'-'), (13, b'-'), (18, b'-'), (23, b'-')]
                .iter()
                .all(|(index, expected)| bytes[*index] == *expected)
                && bytes.iter().enumerate().all(|(index, byte)| {
                    matches!(index, 8 | 13 | 18 | 23) || byte.is_ascii_hexdigit()
                })
        }
        32 => bytes.iter().all(|byte| byte.is_ascii_hexdigit()),
        _ => false,
    };
    if !valid {
        return None;
    }
    Uuid::parse_str(text).ok()
}

/// `SceneObjectGroup.ExtraFromXmlString` (`SceneObjectGroup.cs` 6833–6861 at
/// Pin10): the `<ExtraFromItemID>` value the crossing carries separately from
/// the `sog`. An empty document, a missing field, a truncated value or one
/// that is not a uuid all leave the nil item id; the closing tag is optional
/// and the value runs to the document's end without one. The value itself is
/// read by `UUID.TryParse` on the raw span (6857–6859), so the item id goes
/// through the same measured grammar the region's `destination_uuid` read
/// does: `strict_uuid`, which trims the spaces both measured parses trim.
pub fn extra_from_xml_string(xml: &str) -> Uuid {
    const OPEN: &str = "<ExtraFromItemID>";
    const CLOSE: &str = "</ExtraFromItemID>";
    let Some(open) = xml.find(OPEN) else {
        return Uuid::nil();
    };
    let start = open + OPEN.len();
    if start >= xml.len() {
        return Uuid::nil();
    }
    let end = xml[start..]
        .find(CLOSE)
        .map_or(xml.len(), |close| start + close);
    strict_uuid(&xml[start..end]).unwrap_or_default()
}

/// The `AddRestoredSceneObject` position clamp (`SceneGraph.cs` 293–362 at
/// Pin10): X below 0 becomes 1.0, X above the region size becomes
/// `size - 1.0`, the same for Y, and Z below `Constants.MinSimulationHeight`
/// becomes that. The pin tests the lower bound first and the upper bound
/// through an `else if`, so a position past both bounds takes the upper one.
/// The second half of the answer is whether any bound moved the position: the
/// pin zeroes the root's velocity, angular velocity and acceleration when one
/// did. An attachment-shaped root skips the clamp at the pin; the inbound path
/// refuses those before it places, so the caller clamps unconditionally.
pub fn clamp_position(position: [f32; 3], size: [u32; 2], min_z: f32) -> ([f32; 3], bool) {
    let size_x = size[0] as f32;
    let size_y = size[1] as f32;
    let mut position = position;
    let mut clamped = false;
    if position[0] < 0.0 {
        position[0] = 1.0;
        clamped = true;
    } else if position[0] > size_x {
        position[0] = size_x - 1.0;
        clamped = true;
    }
    if position[1] < 0.0 {
        position[1] = 1.0;
        clamped = true;
    } else if position[1] > size_y {
        position[1] = size_y - 1.0;
        clamped = true;
    }
    if position[2] < min_z {
        position[2] = min_z;
        clamped = true;
    }
    (position, clamped)
}

/// Whether the group's root is attachment-shaped: `IsAttachmentCheckFull`'s
/// shape half (`SceneObjectGroup.cs` 816–820 at Pin10). An arriving group
/// never carries the `IsAttachment` flag — the deserializer does not set it
/// and `ObjectAdd` never does — so the shape test alone decides.
pub fn attachment_shaped(group: &ObjectGroup) -> bool {
    group
        .parts
        .first()
        .is_some_and(|root| root.shape.pcode == 9 && root.shape.state != 0)
}

#[cfg(test)]
mod tests {
    use super::{attachment_shaped, clamp_position};
    use crate::objects::ObjectGroup;
    use crate::xml::blank_part;
    use uuid::Uuid;

    /// The `AddRestoredSceneObject` bounds, including the exact ones: the pin
    /// tests the lower bound first and the upper through an `else if`, so a
    /// position sitting on a bound is not clamped.
    #[test]
    fn clamp_position_follows_the_pin_bounds() {
        let size = [256, 256];
        let cases: [([f32; 3], [f32; 3], bool); 8] = [
            // Inside every bound: untouched and unclamped.
            ([128.0, 128.0, 40.0], [128.0, 128.0, 40.0], false),
            // X below zero becomes 1.0.
            ([-5.0, 128.0, 40.0], [1.0, 128.0, 40.0], true),
            // X above the size becomes size - 1.
            ([300.0, 128.0, 40.0], [255.0, 128.0, 40.0], true),
            // The exact bounds stay put.
            ([0.0, 0.0, -100.0], [0.0, 0.0, -100.0], false),
            ([256.0, 256.0, 40.0], [256.0, 256.0, 40.0], false),
            // Y takes the same bounds as X.
            ([128.0, -1.0, 40.0], [128.0, 1.0, 40.0], true),
            ([128.0, 257.0, 40.0], [128.0, 255.0, 40.0], true),
            // Z below the minimum height clamps to it.
            ([128.0, 128.0, -200.0], [128.0, 128.0, -100.0], true),
        ];
        for (input, placed, clamped) in cases {
            let (got, was) = clamp_position(input, size, -100.0);
            assert_eq!(got, placed, "{input:?}");
            assert_eq!(was, clamped, "{input:?}");
        }
    }

    /// `IsAttachmentCheckFull`'s shape half: the mesh pcode with a state off
    /// zero. The child's shape never decides, and a group with no parts is
    /// not attachment-shaped.
    #[test]
    fn attachment_shaped_reads_the_root_shape() {
        let owner = Uuid::from_u128(7);
        let mut root = blank_part();
        root.uuid = Uuid::from_u128(1);
        root.owner_id = owner;
        root.shape.pcode = 9;
        let mut group = ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![root.clone()],
        };
        assert!(
            !attachment_shaped(&group),
            "a box shape is not an attachment"
        );

        root.shape.state = 1;
        group.parts[0] = root.clone();
        assert!(attachment_shaped(&group), "the mesh state makes it one");

        // A pcode that is not a mesh never is, state or not.
        root.shape.pcode = 3;
        group.parts[0] = root;
        assert!(!attachment_shaped(&group));

        // The child's shape does not decide the root's.
        let mut child = blank_part();
        child.shape.pcode = 9;
        child.shape.state = 1;
        group.parts.push(child);
        assert!(!attachment_shaped(&group));

        group.parts.clear();
        assert!(!attachment_shaped(&group));
    }
}
