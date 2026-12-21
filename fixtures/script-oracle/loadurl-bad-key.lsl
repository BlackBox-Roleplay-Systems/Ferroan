default {
    state_entry() {
        llLoadURL("not-a-key", "The bad key", "https://example.invalid/page");
    }
}
