// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// fixtures/scripted-objects/collision-plate/falling.lsl
//
// The falling object of Q873's split point (e), written the same way as the
// plate: the fixed witness line
//
//     ferroan collision SCRIPT_START 2
//
// from its own `state_entry` and again from `changed`, then the three land
// events with the ground position as their only argument, because the pin posts
// a land event with an empty detect array (`PhloxEngine.cs` 1291-1311 at Pin10,
// and the recording's `detect LAND_COLLISION 0` beside `arg LAND_COLLISION 12.5
// 40 23`). Q873's row names this object scripted, and an unscripted prim's
// landing says no event, so the script is the object and not an extra on it.
//
// The object is physical, so the region drops it onto the ground at region start
// and the land events are said before any agent arrives; the witness line is
// said at the same moment. Both are therefore only audible to a bot that logs in
// afterwards through the ask on channel 0, which is why this script lists too.
//
// `PrimFlags.Scripted` (0x40) is not in the stored `ObjectFlags`: the region adds
// it itself when it starts the script (`SceneObjectPartInventory.cs` 492 at
// Pin10) and clears it on the root while loading (`prim_update.rs` 242 records
// that from the pin), so a stored set of it would be a claim the load removes.

string WITNESS = "ferroan collision SCRIPT_START 2";
string ASK = "ferroan scripted ask";

// The event the run is inside, one number per land event.
integer seq = 0;

// One land event: no detect record, the ground position and nothing else. The
// parameter is not called `event`, which the engine's scanner reserves as a
// token of its own (`docs/found/Q895.md` records it and the plate's comment).
say_land(string kind, vector pos) {
    llSay(0, "ferroan collision " + kind + " " + (string)seq + " 0 arg "
        + (string)pos.x + " " + (string)pos.y + " " + (string)pos.z);
    seq++;
}

default {
    state_entry() {
        llSay(0, WITNESS);
        llListen(0, "", "", "");
    }

    changed(integer change) {
        // A reset posts this handler and so does the region start, so the
        // witness is said again for either. `change` is not part of the line.
        llSay(0, WITNESS);
    }

    listen(integer channel, string name, key id, string message) {
        if (message == ASK) {
            llSay(0, WITNESS);
        }
    }

    land_collision_start(vector pos) {
        say_land("LAND_COLLISION_START", pos);
    }

    land_collision(vector pos) {
        say_land("LAND_COLLISION", pos);
    }

    land_collision_end(vector pos) {
        say_land("LAND_COLLISION_END", pos);
    }
}
