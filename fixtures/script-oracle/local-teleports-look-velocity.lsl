default {
    state_entry() {
        osLocalTeleportAgent("00000000-0000-4000-8000-00000511c001", <90.0, 100.0, 30.0>, <0.0, -2.0, 0.0>, <1.0, 0.0, 0.0>, 5);
        llSay(0, "done");
    }
}
