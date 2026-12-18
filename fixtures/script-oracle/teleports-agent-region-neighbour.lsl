default {
    state_entry() {
        osTeleportAgent("00000000-0000-0000-0000-000005110003", "NoSuchRegion", <30.0, 40.0, 25.0>, <1.0, 0.0, 0.0>);
        llSay(0, "done");
    }
}
