// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// fixtures/scripted-objects/collision-plate/plate.lsl
//
// The plate of Q873's split point (a). It says the fixed witness line
//
//     ferroan collision SCRIPT_START 1
//
// from its own `state_entry` and again from `changed`, which is the price of
// FIX 1's witness: a visible prim whose script never started is silent in the
// same way a plate with nothing to report is silent, so the silence cannot be
// read as the row's expected difference unless the plate said it was alive.
// `SCRIPT_START` is not an event the pin posts, so a C# run says this line too
// and not only the Ferroan one.
//
// It then says every collision event with the detect data the engine handed it,
// one record per line, in the field order the pin's own recording carries
// (`fixtures/script-oracle/touchcollision.txt` at Pin10 spells `key`, `name`,
// `type`, `pos`, `grab` and `link`), and `<seq>` numbers the event so the
// records of one event group together.
//
// The walk is `Scene.Inventory.cs` 64-84 at Pin10, called from `OpenSimBase.cs`
// 533; the arrival is `state_entry` and then `changed` with
// `CHANGED_REGION_START = 0x400` (`fixtures/region-start/start.txt` records both
// from the pin). The bytes of this file are the asset the region fetches:
// `SceneObjectPartInventory.cs` 533 and 553 decode `asset.Data` as UTF-8 text.
//
// The script also lists on channel 0 and says the witness again when it hears
// `ferroan scripted ask`, because a bot that logs in after the region started
// cannot hear a line said before any agent arrived.

string WITNESS = "ferroan collision SCRIPT_START 1";
string ASK = "ferroan scripted ask";

// The event the run is inside. Every record of one event carries the same
// number and it advances by one per event, so a group that opens above 0 or
// stops short is a group that lost a line.
integer seq = 0;

// One detect record of the event `kind`, at `index` of `detect`. The parameter
// is not called `event`: the engine this tree compiles LSL with reserves that
// word as a token of its own, so a script that names a variable it cannot
// compile is refused at region start and says nothing at all
// (`docs/found/Q895.md` records it).
say_record(string kind, integer index, integer detect) {
    key who = llDetectedKey(index);
    vector pos = llDetectedPos(index);
    vector grab = llDetectedGrab(index);
    llSay(0, "ferroan collision " + kind + " " + (string)seq + " " + (string)detect + " "
        + (string)index + " key " + (string)who + " type " + (string)llDetectedType(index)
        + " pos " + (string)pos.x + " " + (string)pos.y + " " + (string)pos.z
        + " grab " + (string)grab.x + " " + (string)grab.y + " " + (string)grab.z
        + " link " + (string)llDetectedLinkNumber(index) + " name " + llDetectedName(index));
}

// One land event, which the pin posts with an empty detect array and the
// ground position as its only argument (`PhloxEngine.cs` 1291-1311 at Pin10,
// and the recording's `detect LAND_COLLISION 0` beside `arg LAND_COLLISION 12.5 40 23`).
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
        // witness is said again for either. `change` is not part of the line:
        // the witness is the event, the emitter's number and nothing else.
        llSay(0, WITNESS);
    }

    listen(integer channel, string name, key id, string message) {
        if (message == ASK) {
            llSay(0, WITNESS);
        }
    }

    collision_start(integer detect) {
        integer index;
        for (index = 0; index < detect; index++) {
            say_record("COLLISION_START", index, detect);
        }
        seq++;
    }

    collision(integer detect) {
        integer index;
        for (index = 0; index < detect; index++) {
            say_record("COLLISION", index, detect);
        }
        seq++;
    }

    collision_end(integer detect) {
        integer index;
        for (index = 0; index < detect; index++) {
            say_record("COLLISION_END", index, detect);
        }
        seq++;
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
