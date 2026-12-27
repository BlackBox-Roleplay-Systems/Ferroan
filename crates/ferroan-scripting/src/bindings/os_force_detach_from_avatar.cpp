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
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs 13016-13024
//     (osForceDetachFromAvatar, the body quoted at the head of this file)
//   Source/InWorldz.Phlox/Glue/ISystemAPI.cs 605 (the declaration)
//   OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: the quoted body is the pin's, transcribed to say what the
// call does and not compiled. The trampoline below is Ferroan's: it takes no
// argument and hands the call to the frame's handler, which runs the gate
// through the pre-existing `scene_ossl_check` and rides Q571h's
// `DetachSingleAttachmentToInv` door on the wearer of the host's owner.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osForceDetachFromAvatar (Q512, P4.G14.2): no arguments and no answer. The
// pin declares it at `Source/InWorldz.Phlox/Glue/ISystemAPI.cs` 605 and runs
// the body at `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 13016-13024 at Pin10
// 7dbaf74dd6, whose own comment names it "llDetachFromAvatar without
// PERMISSION_ATTACH":
//
//     OsslCheck(TlHigh, "osForceDetachFromAvatar");
//     if (m_host?.ParentGroup == null || !m_host.ParentGroup.IsAttachment) return;
//     IAttachmentsModule attachMod = World?.RequestModuleInterface<IAttachmentsModule>();
//     ScenePresence sp = World?.GetScenePresence(m_host.ParentGroup.AttachedAvatar);
//     if (attachMod == null || sp == null) return;
//     attachMod.DetachSingleAttachmentToInv(sp, m_host.ParentGroup);
//
// Two things set it apart from the `llDetachFromAvatar` Q478 bound. It reads no
// permission, so a rezzed drive with no grant detaches where Q478's shout. And
// the presence it hands the door is the group's `AttachedAvatar` — the wearer —
// and not the part's owner or the caller, which is the difference between this
// and the two `osForceDropAttachment` forms below, and the reason the object
// goes back to the wearer's inventory rather than to the ground.
//
// Ferroan's group side carries no `AttachedAvatar` field (Q571a recorded the
// absence), so the handler reads the wearer off the presence-side attachment
// lists through the `wearer_of` stand-in Q478's detach leg already uses: a
// group no presence holds answers none, which is the pin's null presence and
// its silent return, and the pin's own `AttachedAvatar` naming a presence that
// has left answers the same. `IsAttachment` is the group-side registry test.
//
// The detach is Q571h's `DetachSingleAttachmentToInv` door
// (`AttachmentsModule.cs` 915-978), and the row writes no second way to
// detach. That door runs the wearer refusal and its warning of its own, and it
// takes the temp-attachment branch a group with a zero `FromItemID` answers:
// the scene object is deleted and nothing is written to the wearer's
// inventory, because a temp attachment did not come from it.
//
// The marker takes the generated master-switch test in front, as every `ossl`
// scene marker does; the `High` threat test and the shipped
// `Allow_osForceDetachFromAvatar = false` refusal ride with the handler. That
// line is one of the shipped configuration's two outright refusals, so under
// the shipped gate every caller hears
// "osForceDetachFromAvatar disabled in region configuration" and the script
// stops with it on the debug channel; the allowed sections of the recording
// carry the detach itself.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding.

// ferroan-binding id=51201 name=FORCE_DETACH_FROM_AVATAR args= result=void lsl=osForceDetachFromAvatar cfn=os_force_detach_from_avatar tables=ossl scene=write

int os_force_detach_from_avatar(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_FORCE_DETACH_FROM_AVATAR, args);
}