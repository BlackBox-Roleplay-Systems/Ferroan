// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llDerezObject (Q451, the P4.G6.5 row): both forms, in the one trampoline
// the arity tells apart — `llDerezObject(key id)` (void, the pin's
// `LSLSystemAPI.cs` 6576-6587 at Pin10 7dbaf74dd6: parse, resolve, the
// deleted/attachment refusals and the owner test, then
// `World.DeleteSceneObject(sog, false)`) and
// `llDerezObject(key id, integer flag)` (integer, 21622-21647: the same
// chain plus the rezzer test at 21630, then DEREZ_DIE 0, DEREZ_MAKE_TEMP 1,
// DEREZ_TO_INVENTORY 2 — the three wiki flags at 21623). The one-argument
// form has no rezzer test and no self test; the two-argument form answers
// 1 on a die or a temp and 0 on every refusal, the temp leg leaving the
// `PrimFlags.TemporaryOnRez` bit and the group's full update behind (21636-
// 21640) and the to-inventory leg a server log no channel carries (21641-
// 21643).
//
// The declarations are the pin's compiler table (`Defaults.cs` 3840-3846,
// TableIndex 544, `llDerezObject__2` at 4860-4866, TableIndex 682, "on name
// and signature"); the pinned engine's `builtins.txt` carries only the
// two-argument form (its line 50), and `slua-patch/ll-builtins.txt` restores
// the one-argument void form the way Q367's `llMapBeacon` does — the arity
// resolves the two, with the return types differing, as D167's overload rule
// allows. The engine's own key parameter is why the id rides the scene key
// reader here and the handler runs the pin's `UUID.TryParse` on the text it
// answers — the split `llReturnObjectsByOwner`'s trampoline takes for the
// same reason (Q456).
//
// The frame thread answers this call (D39): the row's handlers live in
// crates/ferroan-scene/src/frame/scene_derez_transfer_ownership.rs and run
// the pin's chain against the stored scene. The void form's delete and the
// die leg ride the frame's own `delete_without_trash` — the path the pin's
// `DeleteSceneObject(sog, false)` reaches (Scene.cs 3027-3030) — for the
// scene-side removal: the group leaves the scene, its sitters stand, the
// claims retire and the viewer wires are cut. The pin's delete additionally
// takes the group's script instances down with the object (Scene.cs
// 2938-2939 into `RemoveScriptInstances`, the engine-side kill the pin's
// recording carries as its `state (no interpreter)` lines), and Ferroan's
// door records that leg too: `delete_without_trash` retires the group
// through `StoredScene::remove_group`, which records the group's script ends
// (Q841), so a script that derez's the object it lives in ends with the
// object and the recording's state line reads `(no interpreter)`. The temp
// leg sets the frame's temporary-on-rez bit through the stored scene's flag
// edit and steps every part once, as the pin's `AddFlag` and the group's
// full update do (21636-21640).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site
// in executor.cpp, where FerroanSceneArgs, scene_key, pure_int, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the markers
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler. The
// two markers share one trampoline, one `lsl` name and one table and build.rs
// registers the entry once, as `osStringSubString`'s two do; the ids carry
// the two bodies.

// ferroan-binding id=45100 name=DEREF_OBJECT args=k result=void lsl=DerezObject cfn=ll_derez_object tables=ll scene=write
// ferroan-binding id=45101 name=DEREF_OBJECT_FLAGS args=ki result=int lsl=DerezObject cfn=ll_derez_object tables=ll scene=write

int ll_derez_object(lua_State *L) {
    int n = lua_gettop(L);
    if (n != 1 && n != 2) {
        luaL_error(L, "llDerezObject takes one or two arguments");
        return 0;
    }
    FerroanSceneArgs args{};
    size_t len = 0;
    // The id rides the scene key reader: a key object answers its text —
    // the compact bytes formatted as the engine's key-to-string cast writes
    // them, a string or LSL-mode key as it is — and the cap refuses a key
    // past it. The pin's bodies take the argument as a `string` and parse it
    // themselves (6579 and 21625), so the text crosses whole and the handler
    // runs the parse; a key the engine would not have built still reaches the
    // handler, which answers the pin's refusal for it.
    char id_text[FERROAN_SCENE_KEY_BYTES + 1];
    const uint8_t *id = scene_key(L, 1, &len, id_text, sizeof(id_text));
    args.text[0] = id;
    args.text_len[0] = len;
    args.text_count = 1;
    if (n == 2) {
        args.ints[0] = pure_int(L, 2);
        args.int_count = 1;
        return scene_invoke(L, FERROAN_SCENE_DEREF_OBJECT_FLAGS, args);
    }
    return scene_invoke(L, FERROAN_SCENE_DEREF_OBJECT, args);
}