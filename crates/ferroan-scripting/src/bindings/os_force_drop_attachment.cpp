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
// Cite LSLSystemAPI.cs 1–7 and 9–37. The full Halcyon terms are also in
// licenses/Halcyon.txt.
//
// From HalcyonGrid/phlox (Source/Halcyon.Phlox/Glue/ISystemAPI.cs, commit e805a56).
// Licence: Apache License 2.0, see ThirdPartyLicenses/Phlox.txt and licenses/Phlox.txt.
// Modified 2026 by Legion Builds.
//
// Ported to C++ for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs 13027-13034
//     (osForceDropAttachment, the body quoted at the head of this file)
//   Source/InWorldz.Phlox/Glue/ISystemAPI.cs 606 (the declaration)
//   OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: the quoted body is the pin's, transcribed to say what the
// call does and not compiled. The trampoline below is Ferroan's: it takes no
// argument and hands the call to the frame's handler, which runs the gate
// through the pre-existing `scene_ossl_check` and rides Q571d's
// `DetachSingleAttachmentToGround` door, the no-position form computing the
// wearer-relative offset itself as 13016-13024's sibling does at 818-824.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osForceDropAttachment (Q512, P4.G14.2): no arguments and no answer. The pin
// declares it at `Source/InWorldz.Phlox/Glue/ISystemAPI.cs` 606 and runs the
// body at `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 13027-13034 at Pin10
// 7dbaf74dd6:
//
//     OsslCheck(TlHigh, "osForceDropAttachment");
//     if (m_host?.ParentGroup == null || !m_host.ParentGroup.IsAttachment) return;
//     IAttachmentsModule attachMod = World?.RequestModuleInterface<IAttachmentsModule>();
//     ScenePresence sp = World?.GetScenePresence(m_host.ParentGroup.OwnerID);
//     if (attachMod != null && sp != null)
//         attachMod.DetachSingleAttachmentToGround(sp, m_host.ParentGroup.LocalId);
//
// It reads no permission, unlike the `osDropAttachment` form below, and the
// presence it hands the door is `m_host.ParentGroup.OwnerID` — the part's
// owner — and not the wearer. That is the shape of the whole family and the
// handler keeps it: an object whose owner has left the region does not drop,
// and an object worn by someone other than its owner reaches the door with the
// owner's presence, where the door's own `so.AttachedAvatar != sp.UUID`
// refusal (`AttachmentsModule.cs` 839) stops it. Both answer here with the
// pin's silence and change nothing.
//
// Where the object lands is the no-position form's own arithmetic
// (`AttachmentsModule.cs` 818-824): `new Vector3(2.5f, 0f, 0f)` scaled by the
// presence's rotation and added to its absolute position, handed to the
// positioned form with `Quaternion.Identity`. So it lands 2.5 metres along the
// wearer's own +X axis from where the wearer stands, and unrotated. The
// handler rides Q571d's `detach_single_attachment_to_ground` door, which runs
// that offset from the presence's pose itself, and writes no second way to
// detach. The positioned form's own refusals — the null group, the wearer
// mismatch and the temp attachment's zero `FromItemID` — are the door's, and
// the tail's writes (`LastAttachPoint`, the appearance detach, the save queue,
// the position and rotation, the script-permission removal, the follow-camera
// clear, the inventory deletes and the `on_attach` trigger with a zero wearer)
// are the door's too.
//
// The marker takes the generated master-switch test in front, as every `ossl`
// scene marker does; the `High` threat test and the shipped
// `Allow_osForceDropAttachment` estate-token refusal ride with the handler.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding.

// ferroan-binding id=51202 name=FORCE_DROP_ATTACHMENT args= result=void lsl=osForceDropAttachment cfn=os_force_drop_attachment tables=ossl scene=write

int os_force_drop_attachment(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_FORCE_DROP_ATTACHMENT, args);
}