// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// fixtures/scripted-objects/trivial/say-start.lsl
//
// The trivial set's one script. It says the fixed witness line its set names
// from `state_entry`, the first event the region posts to a stored script: the
// walk is `Scene.Inventory.cs` 64-84 at Pin10 over every stored group's parts,
// called from `OpenSimBase.cs` 533, and `fixtures/region-start/start.txt`
// records the arrival as `state_entry` and then `changed` with
// `CHANGED_REGION_START = 0x400`.
//
// A bot that logs in after the region started cannot hear that line, because no
// agent is in the region yet when it is said. So the script also lists on
// channel 0 and says the same line again when it hears the harness's ask. The
// ask is not a witness and no witness is an ask, so the two cannot feed each
// other round.
//
// The bytes of this file are what the asset store carries. `AssetType.LSLText`
// is 10 and `Data` is the source text, not a compiled form:
// `SceneObjectPartInventory.cs` 533 and 553 at Pin10 fetch the item's asset and
// decode it with `Utils.BytesToString`, a UTF-8 decode, and
// `PhloxScriptLoader.cs` 1175-1188 refuses an asset whose `Type` is not 10.

string WITNESS = "ferroan scripted trivial started";
string ASK = "ferroan scripted ask";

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
        }
    }
}
