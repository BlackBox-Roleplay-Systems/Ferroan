// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// fixtures/scripted-objects/corners/corner-4.lsl
//
// The fourth object of the `corners` set, a copy of the trivial set's one script
// (`fixtures/scripted-objects/trivial/say-start.lsl`) with only its witness
// line changed, which is why that file carries the reasoning behind the shape
// and this one does not repeat it. The set's four objects stand at the corners
// x and y 24 and 224 form, this one at (224.0, 224.0, 26.5): 200 m from each of
// its two edge neighbours and 283 m from the diagonal one, against a say
// distance of 20 m.
// The pin bounds the ask by distance from the listening script's own part
// (`WorldCommModule.cs` 737 at Pin10,
// `maxDistanceSQ > Vector3.DistanceSquared`, against `[Chat] say_distance`
// 20 at 103), so no one ask reaches all four and the witness has to walk to
// each. Every copy therefore says a line of its own: the loader refuses a
// witness line named by two scripts (`xtask/src/scripted_objects.rs`
// 492-498), and a set whose four objects said one line could not name the one
// that stayed silent.

string WITNESS = "ferroan scripted corner 4 started";
string ASK = "ferroan scripted ask";

default {
    state_entry() {
        llSay(0, WITNESS);
        llListen(0, "", "", "");
    }

    changed(integer change) {
        llSay(0, WITNESS);
    }

    listen(integer channel, string name, key id, string message) {
        if (message == ASK) {
            llSay(0, WITNESS);
        }
    }
}
