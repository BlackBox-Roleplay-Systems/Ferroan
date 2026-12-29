default {
    state_entry() {
        osLocalTeleportAgent("00000000-0000-4000-8000-00000511c001", <70.0, 80.0, 30.0>, <0.0, 0.0, 0.0>, <0.0, 3.0, 4.0>, 2);
        llSay(0, "done");
    }
}
