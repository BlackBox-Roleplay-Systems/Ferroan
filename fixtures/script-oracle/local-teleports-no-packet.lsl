default {
    state_entry() {
        osLocalTeleportAgent("00000000-0000-4000-8000-00000511c001", <130.0, 140.0, 30.0>, <1.0, -2.0, 3.0>, <1.0, 0.0, 0.0>, 0);
        llSay(0, "done");
    }
}
