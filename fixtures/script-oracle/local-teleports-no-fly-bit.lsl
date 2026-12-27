default {
    state_entry() {
        osLocalTeleportAgent("00000000-0000-4000-8000-00000511c001", <110.0, 120.0, 30.0>, <0.0, 0.0, 0.0>, <1.0, 0.0, 0.0>, 16);
        llSay(0, "done");
    }
}
