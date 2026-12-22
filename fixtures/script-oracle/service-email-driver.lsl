
default {
    state_entry() {
        llGetNextEmail("", "");
        llSay(0, "driver after");
    }
    email(string t, string a, string s, string m, integer n) {
        llSay(0, "driver email " + t + " " + a + " " + s + " " + m + " " + (string)n);
    }
}
