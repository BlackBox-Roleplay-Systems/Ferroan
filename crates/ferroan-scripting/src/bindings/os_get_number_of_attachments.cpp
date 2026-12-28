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
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs 14009-14023
//     (osGetNumberOfAttachments, the body quoted at the head of this file,
//      its loop and its per-point read included)
//   Source/InWorldz.Phlox/Glue/ISystemAPI.cs 713 (the declaration)
//   Source/InWorldz.Phlox/Types/LSLList.cs 414-435 (`GetLSLIntegerItem`, the
//     entry reader the quoted loop calls)
//   Source/InWorldz.Phlox/Util/Encoding.cs 45-83 (`CastToInt`, which a text
//     entry goes through)
//   OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: the quoted body is the pin's, transcribed to say what the
// call does and not compiled. The trampoline below is Ferroan's: it reads the
// key and the list off the YEngine token stream into the scene arena and hands
// them to the frame's handler, which runs the gate through the pre-existing
// `scene_ossl_check`, walks the strided pair as 14016-14021 does and reads
// each entry the way `LSLList.GetLSLIntegerItem` reads one. The two list
// readers are this repository's existing ports and keep their own origins in
// their own files, so no second origin enters this header.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetNumberOfAttachments (Q512, P4.G14.2): a key and a list, answered by a
// list. The pin declares it at `Source/InWorldz.Phlox/Glue/ISystemAPI.cs` 713
// (`LSLList osGetNumberOfAttachments(string avatar, LSLList attachmentPoints)`)
// and runs the body at `Source/Phlox.ScriptEngine/LSLSystemAPI.cs`
// 14009-14023 at Pin10 7dbaf74dd6:
//
//     OsslCheck(TlModerate, "osGetNumberOfAttachments");
//     var resp = new LSLList();
//     if (attachmentPoints.Length < 1 || !UUID.TryParse(avatar, out UUID id)) return resp;
//     ScenePresence target = World?.GetScenePresence(id);
//     if (target == null) return resp;
//     for (int i = 0; i < attachmentPoints.Length; i++)
//     {
//         int point = attachmentPoints.GetLSLIntegerItem(i);
//         resp = resp.Append(point);
//         resp = resp.Append(point <= 0 ? 0 : target.GetAttachments((uint)point).Count);
//     }
//     return resp;
//
// Four things the recording has to tell apart, and the handler keeps all four.
// The answer is a strided pair list — the point asked for, then its count —
// and not one count, so a point named twice is answered twice and the two
// pairs repeat; collapsing the pairs to a total would match a wrong
// implementation. A point at or below zero answers 0 but is still appended, so
// `[-1, 0, 1, 3]` answers `[-1, 0, 1, 3]` and the negative point stays
// negative in the answer rather than becoming the count's guard. An empty
// point list, an avatar that is not a UUID and an avatar that is not on the
// region each answer the empty list, and those three are not the same answer
// as a wearer with nothing at the point asked, which answers one pair of
// zero. The count itself is `GetAttachments(uint point)`
// (`ScenePresence.cs` 5893-5910): every worn group whose attachment point
// equals the point, and several objects may share a point.
//
// The first argument crosses as a key because that is what the compiler's
// declaration is — `slua-patch/ossl-builtins.txt` 372 reads
// `list osGetNumberOfAttachments( key avatar, list attachmentPoints )`, where
// the pin's own body spells it `string`. `scene_key` renders a compressed key
// to its 36 characters and passes an uncompressed key's text through, and the
// handler reads it with the pin's `UUID.TryParse`, so a key, a hyphenated UUID
// text and a malformed key answer as the three do at the pin. The list crosses
// through the scene arena's charged walk, bounded by `script.scene-list-bytes`
// and `script.scene-list-depth`, and each entry is read the way
// `LSLList.GetLSLIntegerItem` (`LSLList.cs` 414-435) reads one: an integer as
// it is, a float truncated toward zero with NaN and an out-of-range value at
// `int.MinValue`, a text — and a key, which is a string inside Phlox's lists —
// through `Util.Encoding.CastToInt`, and anything else as 0.
//
// The marker is this row's only `scene=read` and its only `result=list`: the
// body reads the presence-side lists Q571a's registry fills and changes
// nothing, and the answer rides the list the engine sniffs to the pin's
// `TYPE_INTEGER` element by element, as Q478's four list readers do. It takes
// the generated master-switch test in front, as every `ossl` scene marker
// does; the `Moderate` threat test and the shipped
// `Allow_osGetNumberOfAttachments` estate-token refusal ride with the handler.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, SceneArena,
// scene_arena_drain, scene_arena_new, scene_arena_free, scene_key, scene_list,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding.

// ferroan-binding id=51206 name=GET_NUMBER_OF_ATTACHMENTS args=kl result=list lsl=osGetNumberOfAttachments cfn=os_get_number_of_attachments tables=ossl scene=read

int os_get_number_of_attachments(lua_State *L) {
    // The registry is drained first and the arena outlives `scene_invoke`, the
    // only reader of the slots, as the key and list readers' own notes state.
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_key(L, 1, args, 0, *arena);
    // Slot 0, not 1: `scene_list` ends with `args.list_count = slot + 1`, so a
    // slot past the last kind the marker declares would charge the block for a
    // second list `args=kl` does not have, and the generated arm would refuse
    // the call on the count alone. Every binding reading a key and a list
    // passes 0 here, the key's slot being a text slot.
    scene_list(L, 2, args, 0, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_GET_NUMBER_OF_ATTACHMENTS, args);
    scene_arena_free(arena);
    return result;
}