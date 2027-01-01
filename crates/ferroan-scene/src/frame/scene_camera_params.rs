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
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
// Also cited, under its own notice (MPL-2.0):
//   Source/Phlox.ScriptEngine/SlConst.cs.
// Also cited, under its own notice (Apache-2.0):
//   Source/InWorldz.Phlox/Compiler/DefaultConstants.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/Phlox.ScriptEngine/SlConst.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/LSL_Api.cs
//   Source/InWorldz.Phlox/Compiler/DefaultConstants.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q480c's two follow-cam calls: `llSetCameraParams` and
//! `llClearCameraParams`, the P4.G9.6c half of the camera row (Q480's split,
//! 20 December 2026).
//!
//! The pin's bodies are `LSLSystemAPI.cs` 3637-3667 and 3669-3679 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, and both are the gate plus one
//! send: nothing else in either body touches scene state, stores a word or
//! answers the script. The gate is the script's own item's grant, read
//! through `GetInventorySelf` (527-555 — the row the item id names on the
//! calling part, and only when its asset type is `AssetType.LSLText`, the
//! `item.Type == 10` test), and **every refused leg returns silently**: the
//! pin runs no `ScriptShoutError` and carries no delay in either body, which
//! is what separates these two calls from Q480b's camera getters, whose
//! refused mask does shout (2160-2165). The setter tests the null item
//! (3641), then the mask (3642), then looks the granter up (3643-3644); the
//! clearer tests the null item (3672), then the zero granter and the mask
//! together (3675), then looks the granter up (3676-3677). The two orders are
//! unobservable — both answer nothing — and the pin's own comment at
//! 3673-3674 names the divergence it keeps: "SL shouts an error there;
//! Halcyon does not."
//!
//! `PERMISSION_CONTROL_CAMERA` is 2048 (`SlConst.cs` 213, the bare name
//! 3642 and 3675 read through the `using static` at 75), and the granter must
//! be a presence the scene holds that is **not** a child agent (3644, 3677):
//! a root presence, the one whose `ControllingClient` the packet reaches.
//!
//! ## The send
//!
//! After the gate the setter builds a `SortedDictionary<int, float>` from the
//! flat `[type, value, ...]` list (3646-3665) and hands it, with
//! `m_host.ParentUUID` — the object's root, not the calling part — to
//! `sp.ControllingClient.SendSetFollowCamProperties` (3666), which is
//! `LLClientView.cs` 13103-13121: one `SetFollowCamProperties` (159) on the
//! `Task` category, the pairs in the dictionary's own key order. The clearer
//! sends nothing but `SendClearFollowCamProperties(m_host.ParentUUID)`
//! (3678, `LLClientView.cs` 13123-13128), one `ClearFollowCamProperties`
//! (160). Both packets are declared in
//! `crates/ferroan-protocol/message_template.msg` 3630-3651, and both already
//! have protocol fixtures in `fixtures/oracle/packet/`: bytes
//! `cargo xtask oracle generate` wrote from libopenmetaverse at the revision
//! `fixtures/oracle/manifest.json` names, which `docs/REFERENCES.md` 13 calls
//! the byte-level oracle for packets, and not captures from a running region.
//! This row adds the setter's `AvatarPacket` variant, the circuit's encode arm
//! and the send; 160's variant, mirror, encode arm and mapping arm came from
//! Q571d's ground detach on main, and the clearer sends through all four.
//!
//! The setter sends **even when the walk produced no parameters** — there is
//! no count guard at 3666, unlike the OpenSim Shared engine's own copy of the
//! call (`LSL_Api.cs` 14810-14818), which guards on `parameters.Count > 0`.
//! So `llSetCameraParams([])`, and a list every element of which the walk
//! refuses, both put a zero-count packet on the wire, and this row reproduces
//! that.
//!
//! ## The parameter walk, and the code-9 mix-up it keeps
//!
//! The walk (3648-3665) reads pairs while `i + 1 < data.Length`, so an
//! odd-length list drops its last element. Each pair's type goes through
//! `int.TryParse(data[i].ToString())` and a pair whose type does not parse is
//! skipped (3651); each value through `float.TryParse(data[i + 1].ToString(),
//! NumberStyles.Float, CultureInfo.InvariantCulture)` and a pair whose value
//! does not parse is skipped (3662-3663). Three codes take a different route
//! (3654-3661): 9, 13 and 17 require the value to be a `Vector3` and write it
//! as three pairs at `type + 1`, `type + 2` and `type + 3`.
//!
//! The comment at 3652-3653 names those three "CAMERA_FOCUS_OFFSET (9),
//! CAMERA_POSITION (13) and CAMERA_FOCUS (17)". The first name is wrong: 9 is
//! `CAMERA_BEHINDNESS_LAG` (`DefaultConstants.cs` 648) and
//! `CAMERA_FOCUS_OFFSET` is 1 (640). The Phlox engine's own constant table is
//! the LSL one — 0 `CAMERA_PITCH` through 22 `CAMERA_FOCUS_LOCKED`, the three
//! vector rules among them being 1, 13 and 17 — and the OpenSim Shared
//! engine's copy of the same call switches on exactly those three
//! (`LSL_Api.cs` 14727-14729: `CAMERA_FOCUS`, `CAMERA_FOCUS_OFFSET`,
//! `CAMERA_POSITION`). So the pin's 9 is the odd one out in two directions,
//! and both are visible to a viewer:
//!
//! * a **float** at code 9 — which is what `CAMERA_BEHINDNESS_LAG` is — fails
//!   the `is not Vector3` test at 3656 and is dropped, so the viewer never
//!   learns the lag the script asked for; and
//! * a **vector** at code 9 passes that test and writes three pairs at 10, 11
//!   and 12, which are `CAMERA_POSITION_THRESHOLD`, `CAMERA_FOCUS_THRESHOLD`
//!   and `CAMERA_ACTIVE` (`DefaultConstants.cs` 649-651) — so the script
//!   overwrites three unrelated camera parameters it never named.
//!
//! And code 1, the real `CAMERA_FOCUS_OFFSET`, is not in the vector list: a
//! vector there falls to the float parse, whose text for a `Vector3` is
//! `<x, y, z>` and does not parse, so the pair is dropped and the viewer
//! never learns the focus offset either.
//!
//! This row **reproduces** the mix-up rather than repairing it: AGENTS §1
//! keeps a reference bug's observable behaviour where viewers depend on it,
//! and the camera is exactly that. The record is
//! `docs/tranquillity-bugs/tb407-llsetcameraparams-code-9-is-not-a-vector-ru.md`,
//! and the walk's constants are named for the LSL constant each code **is**,
//! not for the name the pin's comment gives them.
//!
//! ## The value grammar
//!
//! `float.TryParse` under `NumberStyles.Float` and the **invariant** culture
//! is not the en-US parse the rest of the tree models, and the difference is
//! the special words. Probed on .NET 10 on this host — the runtime the pin's
//! own oracle runs on — over the texts a list element can render to:
//! `NaN`, `nan`, `NAN`, `-NaN`, `+nan` parse to .NET's NaN, whose bits carry
//! the sign bit (`FFC00000`, not Rust's `7FC00000`); `Infinity`, `infinity`,
//! `INFINITY`, `-Infinity`, `+Infinity` parse to the two infinities; the en-US
//! symbol `∞` (U+221E) — which is what a `float` element holding an infinity
//! renders to under the region's en-US culture — is **refused**, and with it
//! `Inf`, `inf`, `NaNU`, `NaN5`, `Infinityx`, `--NaN`, `0x10`, `1,024`,
//! `1_000`, NBSP padding and the empty text. Accepted digits are `1.5`,
//! ` 1.5 `, `1e3`, `1E-3`, `.5`, `5.`, `+.5`, `-.5`, `-0` and `1e400`, the
//! last overflowing to the infinity as Rust's parse does.
//! [`ferroan_scripting::try_parse_float_component`] answers the digit
//! grammar — `NumberStyles.Float` under en-US, which differs from the
//! invariant one only in those special symbols and takes none of them — so
//! this module adds only the invariant word arm above it. The two divergences
//! the tree already records carry over: .NET 10 answers 5 for a trailing NUL
//! where the digit grammar answers none (`functions/net.rs`'s own note), and
//! Rust's trim is Unicode whitespace where .NET trims its own, NBSP included
//! (docs/found/Q362.md).
//!
//! The type element's `int.TryParse` is [`ferroan_scripting::try_parse_integer`],
//! the same measured grammar Q250's `<Permissions>` mask reads, widened to a
//! public re-export for this reader.
//!
//! ## The bound
//!
//! The list argument is bounded before the frame sees it —
//! `script.scene-list-bytes` charges every element and `script.scene-list-depth`
//! the nesting, both hard — so a walk here runs over at most 16,384 elements
//! and at most 8,192 pairs, and builds at most that many keys. What the wire
//! cannot carry is the point: the template's `Variable` block spells its count
//! in one byte and the generated encoder takes `.len().min(255)`, so a longer
//! list would be silently truncated rather than refused. This row bounds the
//! pairs it puts on the wire at 255, the largest count the protocol can spell,
//! charging each group's *new* keys before it inserts them, so the map never
//! grows past the cap and a refusal happens before the construction it
//! refuses. Past the cap the call is refused on `script.scene-camera-params`
//! and sends nothing. The pin caps nothing, and what its packet library would
//! write for a count over 255 is not observable from the pin's source, so
//! this is a Ferroan guard recorded as one in its own limit file rather than a
//! reproduced behaviour.
//!
//! ## Threads
//!
//! The frame thread answers both calls (D39: it owns the scene state, and the
//! script thread blocks for the answer while the frame answers its own request
//! loop), so the grant, the presence map, the stored scene and the viewer's
//! outbox are all read on the thread that wrote them and the send crosses no
//! lock. The granter lookup is the one Q480b's getters make; the child-agent
//! test is `Motion::child_agent` (`crates/ferroan-scene/src/motion.rs`), the
//! port of the pin's `IsChildAgent`.

use super::*;

use std::collections::BTreeMap;

use ferroan_scripting::{try_parse_float_component, try_parse_integer};

use crate::prim_params::element_to_string;

/// `SlConst.PERMISSION_CONTROL_CAMERA` (`SlConst.cs` 213 at Pin10, the bare
/// name `LSLSystemAPI.cs` 3642 and 3675 read through the `using static` at
/// 75): the mask bit both follow-cam calls gate on, read off the script's own
/// item's grant. Distinct from Q480b's `PERM_TRACK_CAMERA` (1024,
/// `scene_camera_getters.rs`), which the two camera *getters* gate on.
const PERM_CONTROL_CAMERA: i32 = 2048;

/// The camera parameter pairs one granted `llSetCameraParams` may put on the
/// wire (Q480c): the template's `Variable` block spells its count in one byte
/// and the generated encoder takes `.len().min(255)`, so 255 is the largest
/// list the packet can carry. See the module's bound section and
/// `docs/limits/script.scene-camera-params.md`.
const CAMERA_PARAM_LIMIT: u64 = 255;

/// .NET's NaN, whose sign bit is set: `float.Parse("NaN")` answers
/// `0xffc00000` on this runtime, where Rust's `f32::NAN` is `0x7fc00000`.
/// Measured, not assumed, and the same constant `crate::parcels::vector_text`
/// carries for the quaternion casts. The wire carries the bits, so this is
/// not Rust's NaN and the recording is the witness.
const NET_NAN_BITS: u32 = 0xffc0_0000;

/// The pin's three vector rules (`LSLSystemAPI.cs` 3654), each named for the
/// LSL constant its code **is** in the pin's own table rather than for the
/// name the comment at 3652-3653 gives it. 9 is `CAMERA_BEHINDNESS_LAG`
/// (`DefaultConstants.cs` 648), not `CAMERA_FOCUS_OFFSET`, which is 1 (640)
/// and is not in the list. The mix-up is reproduced, not repaired — see the
/// module's walk section and the bug's own file.
const CAMERA_RULE_BEHINDNESS_LAG: i32 = 9;
/// `CAMERA_POSITION` (`DefaultConstants.cs` 652), a vector rule the pin's
/// comment names correctly; its three pairs go out at 14, 15 and 16.
const CAMERA_RULE_POSITION: i32 = 13;
/// `CAMERA_FOCUS` (`DefaultConstants.cs` 656), likewise; 18, 19 and 20.
const CAMERA_RULE_FOCUS: i32 = 17;

/// What the pin's walk built: the pairs in the pin's `SortedDictionary` order,
/// or the refusal's text once the wire's cap has been reported.
enum CameraParameters {
    /// The pairs, keyed and ordered as the pin's dictionary iterates them.
    Built(BTreeMap<i32, f32>),
    /// The call is refused on `script.scene-camera-params` and sends nothing;
    /// the text is the refusal the script sees.
    Refused(std::borrow::Cow<'static, str>),
}

impl Scene {
    // ── The Q480c follow-cam calls ──────────────────────────────────────────

    /// `llSetCameraParams` (Q480c): `GetInventorySelf()` and the item's grant
    /// gate, then the parameter walk and one `SetFollowCamProperties` to the
    /// granter's viewer (`LSLSystemAPI.cs` 3637-3667).
    ///
    /// Every refused leg answers nothing and shouts nothing, in the pin's
    /// order: the null item (3641), a mask without the camera bit (3642), a
    /// granter the scene does not hold and a granter that is a child agent
    /// (3643-3644). A granted call walks the list and sends whether or not the
    /// walk kept anything (3666 carries no count guard), so the only refusal
    /// this body adds is the wire's own parameter cap, which the pin does not
    /// have and which is reported on `script.scene-camera-params`.
    pub(super) fn scene_set_camera_params(&self, call: &SceneCall) -> SceneAnswer {
        let void = || SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            // The pin's null host: `GetInventorySelf` answers null on a part
            // whose inventory is gone (531-532) and the body returns at 3641.
            return void();
        };
        let Some(item_id) = call.item else {
            // A drive with no item names no row, and `GetInventorySelf`
            // answers null for it (544).
            return void();
        };
        let Some((granter, mask)) = self.objects.part_item_grant(local_id, item_id) else {
            // 3641: no row, a part that does not hold it, or a row that is not
            // a script item.
            return void();
        };
        if mask & PERM_CONTROL_CAMERA == 0 {
            // 3642: silent, where the camera getters' refused mask shouts.
            return void();
        }
        let Some(avatar) = self.presences.get(&granter) else {
            // 3643-3644: a granter the scene does not hold — one that left
            // the region, the departure having removed the presence.
            return void();
        };
        if avatar.body.child_agent() {
            // 3644: `sp.IsChildAgent`. A child presence has no camera of its
            // own to control and the pin sends it nothing.
            return void();
        }
        let Some(object_id) = self.follow_cam_object(local_id) else {
            // `m_host.ParentUUID` (3666). The grant resolved above, so the
            // part is in the registry the root reads from; a `None` here is a
            // state this row cannot reach, and it sends nothing rather than
            // naming a part that is not there.
            return void();
        };
        match camera_parameters(call) {
            CameraParameters::Built(parameters) => {
                self.send_follow_cam_set(&granter, object_id, &parameters);
                void()
            }
            // The walk reported on `script.scene-camera-params`; the call
            // sends nothing, as the refusal says.
            CameraParameters::Refused(text) => SceneAnswer::Failed(text),
        }
    }

    /// `llClearCameraParams` (Q480c): the same gate over the same grant, then
    /// one `ClearFollowCamProperties` to the granter's viewer
    /// (`LSLSystemAPI.cs` 3669-3679). The whole of the body after the gate is
    /// the send (3678).
    ///
    /// The order differs from the setter's and is unobservable, both orders
    /// answering nothing: the pin tests the zero granter and the mask together
    /// at 3675 and looks the presence up at 3676-3677. A zero granter has no
    /// presence to find either way, so this body's explicit test and the
    /// setter's bare lookup reach the same silent answer; the row keeps each
    /// body's own order because the recording reads each call's own refused
    /// legs.
    pub(super) fn scene_clear_camera_params(&self, call: &SceneCall) -> SceneAnswer {
        let void = || SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return void();
        };
        let Some(item_id) = call.item else {
            return void();
        };
        let Some((granter, mask)) = self.objects.part_item_grant(local_id, item_id) else {
            // 3672: the null item.
            return void();
        };
        if granter == Uuid::nil() || mask & PERM_CONTROL_CAMERA == 0 {
            // 3675: the pin's own zero-granter test, which the setter does not
            // carry and which reaches the same silent answer.
            return void();
        }
        let Some(avatar) = self.presences.get(&granter) else {
            // 3676-3677.
            return void();
        };
        if avatar.body.child_agent() {
            return void();
        }
        let Some(object_id) = self.follow_cam_object(local_id) else {
            return void();
        };
        self.send_follow_cam_clear(&granter, object_id);
        void()
    }

    /// `m_host.ParentUUID` (3666, 3678): the object's root UUID, which is the
    /// calling part's own when the script runs on a root and its group root's
    /// when it runs on a child. [`StoredScene::describe`] answers the root's
    /// local id (Q71: a member reports the linkset's root, a solo prim its
    /// own) and [`StoredScene::part_uuid`] the UUID off it — the resolution
    /// `scene_return_objects.rs`'s `return_candidate_of_part` makes for the
    /// pin's `World.GetSceneObjectPart(targetId).ParentGroup`.
    fn follow_cam_object(&self, local_id: u32) -> Option<Uuid> {
        let facts = self.objects.describe(local_id)?;
        self.objects.part_uuid(facts.root_local_id)
    }

    /// `SendSetFollowCamProperties` (`LLClientView.cs` 13103-13121) to the
    /// granter's viewer alone: the object's root UUID and the pairs in the
    /// dictionary's key order, which is the order the pin's `foreach` over a
    /// `SortedDictionary` walks (13109) and so the order the packet's blocks
    /// carry. An empty walk still sends, with a zero count (3666).
    fn send_follow_cam_set(
        &self,
        granter: &Uuid,
        object_id: Uuid,
        parameters: &BTreeMap<i32, f32>,
    ) {
        self.send(
            granter,
            AvatarPacket::SetFollowCamProperties(Box::new(follow_cam_set_packet(
                object_id, parameters,
            ))),
        );
    }

    /// `SendClearFollowCamProperties` (`LLClientView.cs` 13123-13128) to the
    /// granter's viewer alone: the object's root UUID and nothing else.
    fn send_follow_cam_clear(&self, granter: &Uuid, object_id: Uuid) {
        self.send(
            granter,
            AvatarPacket::ClearFollowCamProperties(Box::new(follow_cam_clear_packet(object_id))),
        );
    }
}

/// The `SetFollowCamProperties` packet the pin's sender builds
/// (`LLClientView.cs` 13105-13119): `ObjectData.ObjectID` from the argument
/// and one `CameraProperty` block per dictionary pair, `Type` the key and
/// `Value` the float, in the dictionary's key order. Split out of the send so
/// the wire-byte test can build the packet the frame builds and compare its
/// bytes against `fixtures/oracle/packet/SetFollowCamProperties.bin`.
pub(crate) fn follow_cam_set_packet(
    object_id: Uuid,
    parameters: &BTreeMap<i32, f32>,
) -> ferroan_protocol::msgs::SetFollowCamProperties {
    use ferroan_protocol::msgs::{
        SetFollowCamProperties,
        set_follow_cam_properties::{
            CameraProperty as FollowCamProperty, ObjectData as FollowCamObjectData,
        },
    };
    SetFollowCamProperties {
        object_data: FollowCamObjectData { object_id },
        camera_property: parameters
            .iter()
            .map(|(&code, &value)| FollowCamProperty { type_: code, value })
            .collect(),
        // Zero, the generated `Default`'s own value, and the one this row needs
        // written out: `CameraProperty` is a `Variable` block, so the encoder
        // counts it among the omittable suffix, and a non-zero count would drop
        // an empty one instead of writing its zero count. 3666 carries no count
        // guard, so an empty or wholly refused list still sends, and the
        // recording carries five such packets.
        omitted_trailing_blocks: 0,
    }
}

/// The `ClearFollowCamProperties` packet the pin's sender builds
/// (`LLClientView.cs` 13125-13126): the object's root UUID and nothing else.
pub(crate) fn follow_cam_clear_packet(
    object_id: Uuid,
) -> ferroan_protocol::msgs::ClearFollowCamProperties {
    use ferroan_protocol::msgs::{
        ClearFollowCamProperties,
        clear_follow_cam_properties::ObjectData as ClearFollowCamObjectData,
    };
    ClearFollowCamProperties {
        object_data: ClearFollowCamObjectData { object_id },
    }
}

/// The pin's walk (`LSLSystemAPI.cs` 3646-3665) over the call's one list
/// argument, into the pin's `SortedDictionary<int, float>`: pairs while
/// `i + 1 < data.Length`, the type through `int.TryParse` of the element's own
/// text and the value through the invariant `NumberStyles.Float` parse, the
/// three vector rules writing `type + 1 .. type + 3`.
///
/// A pair the pin skips is skipped here and charged nothing: a type that does
/// not parse (3651), a vector rule whose value is not a vector (3656) and a
/// value that does not parse (3662-3663). [`element_to_string`] answers `None`
/// for a nested list and for a null, the two shapes the engine marshals no
/// list element into; the pin's answer for either is an unhandled exception on
/// a null `.ToString()` or a boxed array's type name, which is not a number,
/// so skipping is the same answer for the array and the only one available for
/// the null.
///
/// The dictionary's indexer (3657-3659, 3664) **overwrites** a key a later
/// pair already wrote, where the OpenSim Shared engine's `Add` would throw into
/// its own catch (`LSL_Api.cs` 14733, the `catch` at 14735); the overwrite is
/// kept, so a list whose later pair repeats an earlier code answers the later
/// value.
///
/// The vector rule's three keys are written with wrapping arithmetic, the
/// pin's being unchecked: C# integer arithmetic overflows silently by default
/// and the pin's project sets no `CheckForOverflowUnderflow`. The wrap is a
/// guard and not a behaviour, and no test can drive it — the arm admits only
/// 9, 13 and 17, so the three keys are 12, 16 and 20 on every input the walk
/// can reach, and `wrapping_add` and `+` answer the same there. It is written
/// wrapping so that a widened rule list, which `DefaultConstants.cs`'s own
/// table invites, answers as the pin's would instead of panicking a debug
/// build.
fn camera_parameters(call: &SceneCall) -> CameraParameters {
    let Some(list) = call.args.lists.first() else {
        // The binding's own argument list. A call without one carries no
        // rules, and the pin's walk over an empty list keeps nothing and still
        // sends (3666).
        return CameraParameters::Built(BTreeMap::new());
    };
    let mut parameters: BTreeMap<i32, f32> = BTreeMap::new();
    let mut index = 0usize;
    while index + 1 < list.len() {
        let Some(cam_type) =
            element_to_string(&list[index]).and_then(|text| try_parse_integer(&text))
        else {
            index += 2;
            continue;
        };
        let value = &list[index + 1];
        if cam_type == CAMERA_RULE_BEHINDNESS_LAG
            || cam_type == CAMERA_RULE_POSITION
            || cam_type == CAMERA_RULE_FOCUS
        {
            // 3654-3661: the three vector rules, and only a vector. A
            // rotation is not one — the pin's pattern tests `Vector3`.
            let ListValue::Vector(axis) = value else {
                index += 2;
                continue;
            };
            let keys = [
                cam_type.wrapping_add(1),
                cam_type.wrapping_add(2),
                cam_type.wrapping_add(3),
            ];
            let values = [axis[0], axis[1], axis[2]];
            let grew = keys
                .iter()
                .filter(|key| !parameters.contains_key(key))
                .count() as u64;
            if parameters.len() as u64 + grew > CAMERA_PARAM_LIMIT {
                return camera_param_refused(parameters.len() as u64 + grew);
            }
            for (key, val) in keys.iter().copied().zip(values) {
                parameters.insert(key, val);
            }
            index += 2;
            continue;
        }
        let Some(text) = element_to_string(value) else {
            index += 2;
            continue;
        };
        let Some(cam_val) = camera_value(&text) else {
            index += 2;
            continue;
        };
        let grew = u64::from(!parameters.contains_key(&cam_type));
        if parameters.len() as u64 + grew > CAMERA_PARAM_LIMIT {
            return camera_param_refused(parameters.len() as u64 + grew);
        }
        parameters.insert(cam_type, cam_val);
        index += 2;
    }
    CameraParameters::Built(parameters)
}

/// Report the wire's parameter cap on `script.scene-camera-params` and answer
/// the call's refusal. The observed value is the count the walk would have
/// reached, as the tree's other cap readouts carry theirs.
fn camera_param_refused(observed: u64) -> CameraParameters {
    ferroan_diag::refuse(
        ferroan_diag::SCRIPT_SCENE_CAMERA_PARAMS,
        ferroan_diag::Kind::Hard,
        CAMERA_PARAM_LIMIT,
        observed,
        "llSetCameraParams",
    );
    CameraParameters::Refused("llSetCameraParams passed the camera parameter cap".into())
}

/// `float.TryParse(text, NumberStyles.Float, CultureInfo.InvariantCulture)`
/// (3662-3663) over one list element's text: the invariant culture's special
/// words first, then the tree's `NumberStyles.Float` digit grammar, which the
/// probe above shows differs from the invariant one only in those words.
fn camera_value(text: &str) -> Option<f32> {
    let trimmed = text.trim();
    let (negative, word) = match trimmed.as_bytes().first() {
        Some(b'+') => (false, &trimmed[1..]),
        Some(b'-') => (true, &trimmed[1..]),
        _ => (false, trimmed),
    };
    if word.eq_ignore_ascii_case("nan") {
        // .NET's NaN carries its sign bit under every spelling, so the bits
        // are not Rust's.
        return Some(f32::from_bits(NET_NAN_BITS));
    }
    if word.eq_ignore_ascii_case("infinity") {
        return Some(if negative {
            f32::NEG_INFINITY
        } else {
            f32::INFINITY
        });
    }
    try_parse_float_component(text)
}
