
default {
    state_entry() {
        llSay(0, "hearer ready");
    }
    email(string t, string a, string s, string m, integer n) {
        llSay(0, "hearer email " + t + " " + a + " " + s + " " + m + " " + (string)n);
    }
}
