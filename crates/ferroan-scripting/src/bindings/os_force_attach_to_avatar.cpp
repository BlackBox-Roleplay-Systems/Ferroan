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
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs 12954-12963
//     (osForceAttachToAvatar, the body quoted at the head of this file)
//   Source/InWorldz.Phlox/Glue/ISystemAPI.cs 601 (the declaration)
//   OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: the quoted body is the pin's, transcribed to say what the
// call does and not compiled. The trampoline below is Ferroan's: it reads
// the one integer off the YEngine token stream and hands it to the frame's
// handler, which runs the gate through the pre-existing `scene_ossl_check`
// and rides Q571c's `AttachmentsModule.AttachObject` door with this call
// site's three trailing constants.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osForceAttachToAvatar (Q512, P4.G14.2): an integer attach point and no
// answer. The pin declares it at `Source/InWorldz.Phlox/Glue/ISystemAPI.cs`
// 601 (`void osForceAttachToAvatar(int attachmentPoint)`) and runs the body at
// `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 12954-12963 at Pin10
// 7dbaf74dd6, whose own comment names it "llAttachToAvatar without
// PERMISSION_ATTACH, onto the owner":
//
//     OsslCheck(TlHigh, "osForceAttachToAvatar");
//     if (m_host?.ParentGroup == null) return;
//     IAttachmentsModule attachMod = World?.RequestModuleInterface<IAttachmentsModule>();
//     ScenePresence sp = World?.GetScenePresence(m_host.OwnerID);
//     if (attachMod == null || sp == null || sp.IsChildAgent) return;
//     if (m_host.ParentGroup.IsAttachment) return;   // as llAttachToAvatar: already attached fails silently
//     attachMod.AttachObject(sp, m_host.ParentGroup, (uint)attachmentPoint,
//         false, true, true, GetScriptExperienceId());   // appends
//
// Four things set it apart from the `llAttachToAvatar` Q478 bound, and the
// handler keeps all four apart. It reads no permission: the script item's mask
// is never consulted, so a rezzed drive with no grant attaches where Q478's
// shout. The wearer is `m_host.OwnerID`, the part's owner, and not the caller —
// a script in someone else's prim wears the owner, which is the "onto the
// owner" its comment states. The order runs the wearer's presence and the
// child-agent test before the `IsAttachment` test, the reverse of Q478's, so a
// child agent wearing an object that is already worn answers at the child
// test. And `GetScriptExperienceId()` rides the last argument; the group side
// carries no experience id to read, as `docs/found/Q478.md` records, so the
// door takes none and the pin's argument has no counterpart.
//
// The attach itself is Q571c's `AttachmentsModule.AttachObject` door
// (`AttachmentsModule.cs` 594-601) with this call site's three constants —
// `silent` false, `addToInventory` true and `append` true — and the row writes
// no second way to attach. The point crosses through `scene_int` into the
// block's first integer slot, inside the block's five-slot cap that the
// marker's single `i` is well within, and narrows into the door's `u8` where
// the pin casts to `uint`: the door's own `&= 0x7f` keeps the low seven bits
// ahead of the last-valid-point bound, and a `u8` truncation preserves bits
// 0-7, so 257 wears at Chest in both and 632 — 120 after the mask, past the
// bound as -1's 127 is — is refused in both.
//
// The marker takes the generated master-switch test in front, as every `ossl`
// scene marker does; the `High` threat test and the shipped
// `Allow_osForceAttachToAvatar` estate-token refusal ride with the handler.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding.

// ferroan-binding id=51200 name=FORCE_ATTACH_TO_AVATAR args=i result=void lsl=osForceAttachToAvatar cfn=os_force_attach_to_avatar tables=ossl scene=write

int os_force_attach_to_avatar(lua_State *L) {
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_FORCE_ATTACH_TO_AVATAR, args);
}