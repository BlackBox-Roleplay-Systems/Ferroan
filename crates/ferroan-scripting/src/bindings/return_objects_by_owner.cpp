// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llReturnObjectsByOwner (Q456, the P4.G7.4 row's by-owner return): a key
// owner and an integer scope, answering the pin's `int` — the number of
// objects handed to the return, or one of the `ERR_*` codes. The pin's body
// is `LSLSystemAPI.cs` 14737-14816 at Pin10 7dbaf74dd6, over the eight
// helpers its two siblings share (14612-14734): `CheckReturnPermission`
// (14612-14623, `PERMISSION_RETURN_OBJECTS` — `SlConst.cs` 216, 65536 —
// granted by the script's own owner, or by an Owners-role member of a
// group-owned script's group through `IsInGroupOwnersRole` 14626-14636),
// `MayReturnOnParcel` (14646-14647), `IsEstateOwnerOrManager`
// (14649-14650, `RegionInfo.EstateSettings.IsEstateManagerOrOwner`),
// `IsExemptFromReturn` (14655-14656), the hourly `ReturnThrottle`
// (14662-14668), `ReturnGroupsToOwners` (14676-14710), `ReturnScriptItem`
// (14713-14719) and `ReturnObjectsError` (14725-14735, the four shouted
// texts). The scope values are `SlConst.cs` 168-170 — 1, 2 and 4, not 3 —
// and the codes `SlConst.cs` 88-92.
//
// The declaration is `ISystemAPI.cs` 919 (`int llReturnObjectsByOwner(string
// owner, int scope)`); the pinned engine's own table declares the first
// parameter a `key` (builtins.txt 379, `integer llReturnObjectsByOwner( key
// owner, integer scope )`), so the key rides the scene key reader here and
// the handler runs the pin's `UUID.TryParse` on the text it answers — the
// shape `llInstantMessage`'s trampoline takes for the same split. The pin's
// own test for both functions is
// `Tests/InWorldz.Phlox.Tests/ReturnObjectsTests.cs`.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_return_objects.rs runs the pin's
// chain against the stored scene and the return rides the frame's own
// derez-copy door, the one Q657's parcel return and the autoreturn sweep
// use. The `AddReturn` record between the pin's throttle charge and its
// `DeRezObjects` has no Ferroan owner yet (docs/found/Q657.md), and the
// frame batches one job for every admitted root where the pin calls
// `DeRezObjects` once per object; docs/found/Q456.md records both.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=45600 name=RETURN_OBJECTS_BY_OWNER args=ki result=int lsl=ReturnObjectsByOwner cfn=ll_return_objects_by_owner tables=ll scene=write

int ll_return_objects_by_owner(lua_State *L) {
    FerroanSceneArgs args{};
    size_t len = 0;
    // The owner rides the scene key reader: a key object answers its text —
    // the compact bytes formatted as the engine's key-to-string cast writes
    // them, a string or LSL-mode key as it is — and the cap refuses a key
    // past it. The pin's body takes the argument as a `string` and parses it
    // itself (14740), so the text crosses whole and the handler runs the
    // parse; a key the engine would not have built still reaches the handler,
    // which answers the pin's `ERR_MALFORMED_PARAMS` for it.
    char owner_text[FERROAN_SCENE_KEY_BYTES + 1];
    const uint8_t *owner = scene_key(L, 1, &len, owner_text, sizeof(owner_text));
    args.text[0] = owner;
    args.text_len[0] = len;
    args.text_count = 1;
    args.ints[0] = pure_int(L, 2);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_RETURN_OBJECTS_BY_OWNER, args);
}