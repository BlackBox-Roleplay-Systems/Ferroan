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
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs 13380-13388
//     (osDropAttachmentAt, the body quoted at the head of this file)
//   Source/InWorldz.Phlox/Glue/ISystemAPI.cs 637 (the declaration)
//   OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: the quoted body is the pin's, transcribed to say what the
// call does and not compiled. The trampoline below is Ferroan's: it reads the
// vector and the rotation off the YEngine token stream and hands them to the
// frame's handler, which runs the gate through the pre-existing
// `scene_ossl_check`, reads `PERMISSION_ATTACH` off the calling item as
// 13382 does and rides Q571d's positioned
// `DetachSingleAttachmentToGround` door.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osDropAttachmentAt (Q512, P4.G14.2): a vector and a rotation, no answer. The
// pin declares it at `Source/InWorldz.Phlox/Glue/ISystemAPI.cs` 637
// (`void osDropAttachmentAt(Vector3 pos, Quaternion rot)`) and runs the body at
// `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 13380-13388 at Pin10
// 7dbaf74dd6:
//
//     OsslCheck(TlModerate, "osDropAttachmentAt");
//     if (((OsslItem?.PermsMask ?? 0) & PERMISSION_ATTACH) == 0)
//     { ShoutError("Cannot drop attachment. Permissions not granted."); return; }
//     if (m_host?.ParentGroup == null || !m_host.ParentGroup.IsAttachment) return;
//     IAttachmentsModule attachMod = World?.RequestModuleInterface<IAttachmentsModule>();
//     ScenePresence sp = World?.GetScenePresence(m_host.ParentGroup.OwnerID);
//     if (attachMod != null && sp != null)
//         attachMod.DetachSingleAttachmentToGround(sp, m_host.ParentGroup.LocalId, pos, rot);
//
// It is `osDropAttachment` with a place and an orientation instead of the
// wearer-relative offset, and the row's second permission reader: the check
// runs first, on the calling script item's own grant with a null item answering
// no permission, and its shout is the plain `ShoutError`'s — DEBUG_CHANNEL
// under the `Script error: ` prefix, and no pause.
//
// The two arguments are absolute. The positioned form (`AttachmentsModule.cs`
// 826-903) writes them straight onto the rezzed group — `AbsolutePosition` at
// 874 and `UpdateGroupRotationR(absoluteRot)` at 877, which 875's test runs
// only when the rotation is not `Quaternion.Identity` — so the object lands
// where the script said and holds the orientation it said. The handler rides
// Q571d's `detach_single_attachment_to_ground_at` door with both arguments as
// they crossed and writes no second way to detach. The vector takes the block's
// first vector slot and the rotation its first rotation slot, each inside the
// block's three-vector and two-rotation caps that the marker's `vr` is within.
//
// The marker takes the generated master-switch test in front, as every `ossl`
// scene marker does; the `Moderate` threat test and the shipped
// `Allow_osDropAttachmentAt` estate-token refusal ride with the handler, and
// the permission check above rides after both.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_vector,
// scene_rotation, scene_invoke and the FERROAN_SCENE_* enum sit above.
// build.rs scans this directory and generates the enum, the registration and
// the Rust dispatch from the marker below, so no shared file lists this
// binding.

// ferroan-binding id=51205 name=DROP_ATTACHMENT_AT args=vr result=void lsl=osDropAttachmentAt cfn=os_drop_attachment_at tables=ossl scene=write

int os_drop_attachment_at(lua_State *L) {
    FerroanSceneArgs args{};
    scene_vector(L, 1, args, 0);
    scene_rotation(L, 2, args, 0);
    return scene_invoke(L, FERROAN_SCENE_DROP_ATTACHMENT_AT, args);
}