default {
    state_entry() {
        osLocalTeleportAgent("not-a-key", <40.0, 60.0, 5.0>, <1.0, -2.0, 3.0>, <0.0, 1.0, 0.0>, 8);
        llSay(0, "done");
    }
}
