// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// fixtures/scripted-objects/local-teleport/teleport.lsl
//
// Q893, row P4.G14.1c1: the script door on `osLocalTeleportAgent`, seen on a
// live region of both servers. This is the object the two scenario rows
// `script-teleport-narrow` and `script-teleport-refuse` install, and the one
// thing it does is ask the region to move the avatar that spoke to it.
//
// The signature is the pin's, `ISystemAPI.cs` 614 at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a:
//
//     void osLocalTeleportAgent(string agent, Vector3 position,
//                               Vector3 velocity, Vector3 lookat, int flags);
//
// and the LSL-facing table entry is `Defaults.cs` 5753-5758, `VarType.Key,
// Vector, Vector, Vector, Integer`, `TableIndex` 809. Ferroan binds the same
// five arguments under the name `os_local_teleport_agent`.
//
// The agent is not a constant. The script hears the avatar on channel 0 and
// moves whoever spoke: `listen`'s `id` is the sender, so the same object and
// the same call serve both scenario rows and either harness account.
//
// Two asks, and the same two in both rows, because the difference between the
// rows is the parcel seed the region installed and not the script. `warm`
// stands inside the free east parcel of `ban-neighbour.sql` and is the control
// that says the door moves an avatar at all; `test` stands deep in the banned
// west parcel, or -- under `ban-all.sql` -- in the one parcel that refuses every
// cell of the region. What each ask got is read off the wire and not off the
// script: `ScenePresence.LocalTeleport` (`ScenePresence.cs` 1909-2000) discards
// the reason `TestLandRestrictions` hands it at 1940, so a refusal writes
// nothing, sends no packet and returns, and the script's answer line is the same
// either way. The answer line is therefore a witness that the call ran and
// returned, and not a report of its outcome.
//
// The flags carry `OS_LTPAG_USELOOKAT` 0x2 alone (`LSL_Constants.cs` 1008). Bit
// 1 of the mask `LocalTeleport` tests at 1955 (`flags & 0x1e`), so the
// `SendLocalTeleport` at 1988 goes out -- which is the packet this row records
// -- while `OS_LTPAG_USEVEL` 0x1 leaves the momentum alone, neither flight bit
// (`OS_LTPAG_FORCEFLY` 0x8, `OS_LTPAG_FORCENOFLY` 0x16, 1012 and 1014) touches
// the avatar's flying state, and the look the avatar is turned onto is the one
// this call carries. `OS_LTPAG_NONE` 0x0 would have moved the avatar in the
// region's own state and sent nothing at 1955's else, which is a different
// thing to record and not this row's.
//
// The walk is `Scene.Inventory.cs` 64-84 at Pin10 over every stored group's
// parts, called from `OpenSimBase.cs` 533, and the arrival is `state_entry` and
// then `changed` with `CHANGED_REGION_START = 0x400`
// (`fixtures/region-start/start.txt` records both from the pin). A bot that
// logs in after the region started cannot hear that line, so the script also
// lists on channel 0 and says the witness again when it hears the harness's
// ask. The ask is not a witness and no witness is an ask, so the two cannot
// feed each other round.
//
// The bytes of this file are what the asset store carries. `AssetType.LSLText`
// is 10 and `Data` is the source text, not a compiled form:
// `SceneObjectPartInventory.cs` 533 and 553 fetch the item's asset and decode
// it with `Utils.BytesToString`, a UTF-8 decode, and `PhloxScriptLoader.cs`
// 1175-1188 refuses an asset whose `Type` is not 10. The parameter is not
// called `event`: the engine this tree compiles LSL with reserves that word as
// a token of its own (`docs/found/Q895.md` records it).

string WITNESS = "ferroan local-teleport SCRIPT_START";
string ASK = "ferroan scripted ask";

// The two asks the scenario sends, and the one line each gets back. Both lines
// are fixed and the bot compares them exactly, so neither carries a number that
// a run could change: what the call was asked for is in the line, and what it
// got is on the wire.
string WARM = "ferroan local-teleport warm";
string TEST = "ferroan local-teleport test";
string ANSWER_WARM = "ferroan local-teleport asked warm 150 128 30 2";
string ANSWER_TEST = "ferroan local-teleport asked test 40 128 30 2";

// The warm ask stands in the free east parcel of `ban-neighbour.sql`, whose
// cells run x >= 32, that is x >= 128 m, and 10 m from where this object
// stands. The test ask stands in the banned west parcel, whose cells run
// x < 32, deep enough inside it that the narrowing -- and not the clamp at
// `Scene.cs` 4595-4603 -- is what decides where the avatar lands.
vector WARM_AT = <150.0, 128.0, 30.0>;
vector TEST_AT = <40.0, 128.0, 30.0>;

// `OS_LTPAG_USELOOKAT` (`LSL_Constants.cs` 1008), for the reason above.
integer FLAGS = 2;

vector LOOK_AT = <1.0, 0.0, 0.0>;
vector NO_VELOCITY = <0.0, 0.0, 0.0>;

default {
    state_entry() {
        llSay(0, WITNESS);
        llListen(0, "", "", "");
    }

    changed(integer change) {
        // A reset posts this handler, and so does the region start, so the line
        // is witnessed again for either. `change` is not part of the witness:
        // the line the set names is fixed and the waiter compares it exactly.
        llSay(0, WITNESS);
    }

    listen(integer channel, string name, key id, string message) {
        if (message == ASK) {
            llSay(0, WITNESS);
        } else if (message == WARM) {
            osLocalTeleportAgent(id, WARM_AT, NO_VELOCITY, LOOK_AT, FLAGS);
            llSay(0, ANSWER_WARM);
        } else if (message == TEST) {
            osLocalTeleportAgent(id, TEST_AT, NO_VELOCITY, LOOK_AT, FLAGS);
            llSay(0, ANSWER_TEST);
        }
    }
}
