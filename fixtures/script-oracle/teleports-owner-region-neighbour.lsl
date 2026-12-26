default {
    state_entry() {
        osTeleportOwner("NoSuchRegion", <30.0, 40.0, 25.0>, <1.0, 0.0, 0.0>);
        llSay(0, "done");
    }
}
