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
// Also cited, under its own notice (BSD-3-Clause (OpenSimulator)):
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The collision filter `llCollisionFilter` stores and the region's collision
//! door consults (Q469, P4.G8.6).
//!
//! Two ports of `SceneObjectPart` at Pin10 7dbaf74dd6: [`pack`], the packing
//! `SetCollisionFilter` (2787-2815) runs on the accept flag, the lowercased
//! name and the resolved id, and `filtered_out`, which answers whether one
//! detected object is filtered out of the arguments the door builds for one
//! prim (`CollisionFilteredOut`, 2823-2845). `CreateColliderArgs` (2903-2933)
//! asks it of every collider the physics update named, once per destination
//! prim, and `PhloxEngine.FilteredColliders` (1257-1275) asks it again of the
//! prim the event is posted to before the records are populated - the same
//! part and the same filter both times, so the second answer is the first's.
//!
//! The production door that drives this is Q928's (P4.20d3d):
//! `frame::scene_collision_detect` builds the detect array a collision post
//! carries and asks [`filtered_out`] of every collider twice, once per
//! destination part and once per part the event is posted to. What raises the
//! events - the started and ended colliders a physics update keeps between
//! frames, and the event the region raises for them - is Q932, and what the
//! test-only seam does not carry is recorded in
//! [D-Q469-the-collision-door-is-test-only](../../../docs/decisions/D-Q469-the-collision-door-is-test-only.md).

#[cfg(test)]
use uuid::Uuid;

/// `SceneObjectPart.SetCollisionFilter` (`SceneObjectPart.cs` 2787-2815 at
/// Pin10 7dbaf74dd6): the packed type and the string beside it. An empty id
/// and an empty name are the pair the disable-all refusal writes (-1) and the
/// no-filter accept writes (0); a name alone packs 11 on an accept and 1 on a
/// refusal; an id alone 12 or 2; and both 13 or 3, with the stored string the
/// name and the id's text concatenated - the two compared as one on the answer
/// side, so a filter that names both matches only the object that is both.
///
/// The id arrives as the text the LSL body resolved (`LSLSystemAPI.cs`
/// 11338-11347): the empty string when `UUID.TryParse` refused it or answered
/// the zero UUID, and otherwise the canonical text `UUID.ToString()` writes.
/// The name arrives folded to the invariant culture's lowercase, as the body
/// folds it before the call.
pub(crate) fn pack(access: bool, name: &str, id: &str) -> (i32, String) {
    if id.is_empty() {
        if name.is_empty() {
            // `access ? 0 : -1`: no filter on an accept, every object filtered
            // out on a refusal.
            (if access { 0 } else { -1 }, String::new())
        } else {
            ((if access { 11 } else { 1 }), name.to_owned())
        }
    } else if name.is_empty() {
        ((if access { 12 } else { 2 }), id.to_owned())
    } else {
        (
            if access { 13 } else { 3 },
            // The pin's `name + id`: the stored pair as one string.
            format!("{name}{id}"),
        )
    }
}

/// `SceneObjectPart.CollisionFilteredOut` (`SceneObjectPart.cs` 2823-2845 at
/// Pin10 7dbaf74dd6): whether the part's stored filter takes this detected
/// object out of the arguments the door builds for it. Type 0 filters nothing
/// and -1 everything; the six packed pairs answer the name, the id's canonical
/// text, or the two concatenated, case-insensitively, and the accept parity
/// says whether a match passes or is dropped. A type outside the eight answers
/// false, as the pin's `default` arm does.
///
/// The key arrives as the text the detect record carries - the canonical
/// lowercase hyphenated UUID `UUID.ToString()` writes, which is what
/// `ConvertDetectParams` stores (`PhloxEngine.cs` 2486-2490) and what the
/// pin's own compare folds with `objectID.ToString()` - so no parse runs here.
///
/// The case-insensitive comparison is `StringComparison.InvariantCultureIgnoreCase`
/// on the pin's side, at all six of its compares (2832, 2834, 2836, 2838, 2840
/// and 2842), and here both sides go through the crate's recorded
/// `ToLowerInvariant` fold ([`crate::bot::dotnet_lower_invariant`], D184) and
/// compare ordinally. The two rules are not the same rule and do not always
/// answer alike: measured on 19 pairs on .NET 10.0.15, with this crate's own fold
/// copied out and run over the same pairs, the pin's comparison alone calls four
/// equal - the three sigma forms U+03A3, U+03C2 and U+03C3 as one family, the
/// micro sign U+00B5 against the Greek mu U+03BC, and the ligature U+FB01
/// against "fi" - and the fold alone calls none equal. The divergence is the
/// comparison's own folding and not an expanding lowercase, which this fold never
/// performs: sharp s against "ss" answers false on both rules. [D-Q469-the-collision-filter-compares-folded-lower-case](../../../docs/decisions/D-Q469-the-collision-filter-compares-folded-lower-case.md)
/// carries the measurement and the pair list; the recording is ASCII throughout,
/// so no case reaches it.
///
/// The production door that consults it is Q928's (P4.20d3d):
/// `frame::scene_collision_detect`'s `create_collider_args` asks it of every
/// collider the update named, once per destination part, and `filtered_colliders`
/// asks it again of the part the event is posted to. What raises the events -
/// the started, ended and continuing lists a physics update keeps between
/// frames, and the three calls `PhysicsCollision` makes with them - is Q932.
/// [`TerrainFrame::script_collision`] (`frame.rs`) is the test-only door that
/// still runs the consult over records its caller supplies.
pub(crate) fn filtered_out(filter_type: i32, filter_name: &str, key: &str, name: &str) -> bool {
    let stored = crate::bot::dotnet_lower_invariant(filter_name);
    let folded_name = crate::bot::dotnet_lower_invariant(name);
    let folded_key = crate::bot::dotnet_lower_invariant(key);
    let both = format!("{folded_name}{folded_key}");
    let name_match = stored == folded_name;
    let key_match = stored == folded_key;
    let both_match = stored == both;
    match filter_type {
        // Not set.
        0 => false,
        // Disable all.
        -1 => true,
        // False by name.
        1 => name_match,
        // False by id.
        2 => key_match,
        // False by name and id.
        3 => both_match,
        // True by name: a match is let through, everything else is dropped.
        11 => !name_match,
        12 => !key_match,
        13 => !both_match,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOX: Uuid = Uuid::from_u128(0x61);

    /// The key text the detect record carries: the canonical form
    /// `Uuid::to_string` writes, as `UUID.ToString()` and
    /// `ConvertDetectParams` both do.
    fn key_text(uuid: Uuid) -> String {
        uuid.to_string()
    }

    /// The eight types the pin's two methods carry, each answered for a match
    /// and a miss: the packing writes the type, and the answer reads it back.
    #[test]
    fn every_packed_type_answers_the_pair_it_was_packed_from() {
        // A name-only filter: the stored string is the name.
        let (accept, name) = pack(true, "box", "");
        assert_eq!((accept, name.as_str()), (11, "box"));
        assert!(!filtered_out(accept, &name, &key_text(BOX), "box"));
        assert!(!filtered_out(accept, &name, &key_text(BOX), "BOX"));
        assert!(filtered_out(accept, &name, &key_text(BOX), "crate"));
        let (reject, name) = pack(false, "box", "");
        assert_eq!((reject, name.as_str()), (1, "box"));
        assert!(filtered_out(reject, &name, &key_text(BOX), "box"));
        assert!(!filtered_out(reject, &name, &key_text(BOX), "crate"));

        // An id-only filter: the stored string is the id's text.
        let (accept, name) = pack(true, "", &BOX.to_string());
        assert_eq!((accept, name.as_str()), (12, BOX.to_string().as_str()));
        assert!(!filtered_out(accept, &name, &key_text(BOX), "anything"));
        assert!(filtered_out(
            accept,
            &name,
            &key_text(Uuid::from_u128(0x62)),
            "box"
        ));
        let (reject, name) = pack(false, "", &BOX.to_string());
        assert_eq!(reject, 2);
        assert!(filtered_out(reject, &name, &key_text(BOX), "anything"));

        // Both: the stored string is the two concatenated, and the answer
        // compares the probe's name and id the same way.
        let (accept, name) = pack(true, "box", &BOX.to_string());
        assert_eq!(name, format!("box{}", BOX));
        assert!(!filtered_out(accept, &name, &key_text(BOX), "box"));
        assert!(!filtered_out(accept, &name, &key_text(BOX), "Box"));
        assert!(filtered_out(
            accept,
            &name,
            &key_text(Uuid::from_u128(0x62)),
            "box"
        ));
        assert!(filtered_out(accept, &name, &key_text(BOX), "crate"));
        let (reject, name) = pack(false, "box", &BOX.to_string());
        assert_eq!(reject, 3);
        assert!(filtered_out(reject, &name, &key_text(BOX), "box"));
        assert!(!filtered_out(reject, &name, &key_text(BOX), "crate"));

        // The two empty pairs.
        let (none, name) = pack(true, "", "");
        assert_eq!((none, name.is_empty()), (0, true));
        assert!(!filtered_out(none, &name, &key_text(BOX), "box"));
        let (all, name) = pack(false, "", "");
        assert_eq!((all, name.is_empty()), (-1, true));
        assert!(filtered_out(all, &name, &key_text(BOX), "box"));
        assert!(filtered_out(all, &name, &key_text(BOX), ""));

        // A type the two methods never write answers as the pin's default does.
        assert!(!filtered_out(7, "box", &key_text(BOX), "box"));
    }

    /// The fold the answer runs is the pin's `ToLowerInvariant` on **both**
    /// sides, and the fold a stored name arrives under is the LSL body's: the
    /// frame's handler lowercases the call's name before it packs it, and
    /// [`pack`] stores what it is handed. So a region holding a filter written
    /// in upper case still answers a collider named in lower, which is the fact
    /// the recording's `pc-case` drives at the door.
    #[test]
    fn the_case_fold_runs_on_both_sides_of_every_parity() {
        // The packing stores the name it is handed; the fold is the caller's.
        let (accept, stored) = pack(true, "BOX", "");
        assert_eq!(stored, "BOX");
        // And the answer folds both sides, so that stored upper case meets the
        // probe's lower case and the two agree.
        assert!(!filtered_out(accept, &stored, &key_text(BOX), "box"));
        assert!(!filtered_out(accept, &stored, &key_text(BOX), "bOx"));
        // The same stored name in lower case answers the same probe in upper.
        let (_, lower) = pack(true, "box", "");
        assert!(!filtered_out(accept, &lower, &key_text(BOX), "BOX"));
        // The accept parity is the only thing the probe's case cannot change.
        let (reject, stored) = pack(false, "box", "");
        assert!(filtered_out(reject, &stored, &key_text(BOX), "BOX"));
        assert!(!filtered_out(reject, &stored, &key_text(BOX), "CRATE"));
    }
}
