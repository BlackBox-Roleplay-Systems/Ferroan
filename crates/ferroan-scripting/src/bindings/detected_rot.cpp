// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llDetectedRot (Q494, the P4.G11.2 detected pose and touch geometry row): one
// integer argument, a rotation answer. The pin's body is
// `LSLSystemAPI.cs` 5221 at Pin10 7dbaf74dd6,
// `public Quaternion DetectedRot(int n) => GetDetect(n).Rot;`, and `GetDetect`
// (5196-5199) reads `m_thisScript?.ScriptState?.RunningEvent?.DetectVars`
// and answers `InvalidDetect()` (5207-5214) for an index outside
// `0 <= n < len`.
//
// The record's field is `rot`, stored from `DetectParams.Rotation`
// (`PhloxEngine.cs` 2492): the avatar's rotation for a touch on a
// presence (`Helpers.cs` 204), the detected object's world rotation
// for a part (`Helpers.cs` 250).
//
// An out-of-range read answers the **all-zero** quaternion and not
// identity, and that is the pin's own asymmetry rather than a
// choice: `InvalidDetect` (5207-5214) names `TouchFace`, `TouchST`
// and `TouchUV` and no rotation, so the answer is
// `DetectVariables.Rot`'s own default, `default(Quaternion)` =
// (0,0,0,0) — that field is an `OpenMetaverse.Quaternion`
// (`DetectVariables.cs` 292, under the file's `using OpenMetaverse;`
// at 11) and its terms carry no initializer. This binding answers the
// field as it stands: the bare `Quaternion` in `llDetectedRot`'s
// signature (5221) is that same type, `LSL_Types.Quaternion` being
// nested in `LSL_Types` and not imported into the API file, so no
// conversion sits between the two and nothing normalises the answer.
//
// The asymmetry sits on the way in rather than the way out:
// `DetectParams.Rotation` is an `LSL_Types.Quaternion` (`Helpers.cs`
// 125, `Populate` at 204) and `DetectVariables.Rot` an
// `OpenMetaverse.Quaternion`, so `ConvertDetectParams`'s
// `Rot = parms[i].Rotation` (`PhloxEngine.cs` 2492) crosses the
// normalising `implicit operator OMV_Quaternion` (`LSL_Types.cs`
// 722-731), which maps an all-zero rotation to `Identity` and
// normalises every other one.
//
// The recording measures the out-of-range half and only that. Its
// `far rot` line is `<0.00000, 0.00000, 0.00000, 0.00000>`, while its
// in-range `rot` line is `<0.00000, 0.00000, 0.02120, 0.99978>`: the
// touch's presence wears a unit rotation, stored
// `0, 0, 0.021197397, 0.9997753`, so it never reaches the identity
// branch. `detect.rs` carries the out-of-range answer as
// `DETECT_ZERO_ROTATION` and names the identity value in prose, for the
// same reason: no Ferroan code converts a rotation on this path yet.
//
// The record is the detect array the running event carries, published by the
// script thread through `SharedRuntime` where a drive hands an object
// event's head to its handler (`crates/ferroan-scripting/src/runtime.rs`,
// `publish_detect`), and the frame thread answers this call from it
// (D39, and Q510's Time row, the first scene row whose answers are not the
// scene's): the handler in crates/ferroan-scene/src/frame.rs reads the
// session's published array and the index the script asked for. A session
// that published none answers the pin's invalid record and not a refusal,
// because the pin's `RunningEvent == null` reads as `InvalidDetect()` and
// not as an error.
//
// The read rule itself is `DetectVars`' in
// crates/ferroan-scripting/src/detect.rs, which cites `GetDetect` and the
// record's fields; this file carries no rule of its own.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared listing names this binding. The row's
// other files are the record (`src/detect.rs`), the publication
// (`src/runtime.rs` and `src/thread.rs`) and the frame's handlers
// (`crates/ferroan-scene/src/frame.rs`); the answer is theirs and not this
// file's.

// ferroan-binding id=49403 name=DETECTED_ROT args=i result=rotation lsl=DetectedRot cfn=ll_detected_rot tables=ll scene=read

int ll_detected_rot(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_DETECTED_ROT, args);
}
