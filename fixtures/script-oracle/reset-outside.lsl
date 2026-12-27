// == busy ==
integer gCount;
default {
    state_entry() {
        llListen(7, "", NULL_KEY, "");
        llSay(0, "entry g " + (string)gCount);
    }
    listen(integer c, string n, key k, string m) {
        if (m == "d:set") {
            gCount = 42;
            llSay(0, "set 42");
        } else if (m == "d:state") {
            state other;
        } else if (m == "d:busy") {
            llSay(0, "busy");
            llSleep(30.0);
            llSay(0, "awake");
        }
    }
    touch_start(integer n) {
        llSay(0, "touched");
    }
}
state other {
    state_entry() {
        llSay(0, "other g " + (string)gCount);
    }
    listen(integer c, string n, key k, string m) {
        if (m == "d:busy") {
            llSay(0, "busy");
            llSleep(30.0);
            llSay(0, "awake");
        }
    }
}
// == ticking ==
integer gCount;
default {
    state_entry() {
        llListen(7, "", NULL_KEY, "");
        llSay(0, "entry g " + (string)gCount);
    }
    listen(integer c, string n, key k, string m) {
        if (m == "d:set") {
            gCount = 42;
            llSay(0, "set 42");
        } else if (m == "d:timer") {
            state ticking;
        }
    }
    touch_start(integer n) {
        llSay(0, "touched");
    }
}
state ticking {
    state_entry() {
        llListen(7, "", NULL_KEY, "");
        llSetTimerEvent(0.2);
        llSay(0, "ticking g " + (string)gCount);
    }
    timer() {
        llSay(0, "tick");
    }
    listen(integer c, string n, key k, string m) {
        if (m == "d:set") {
            gCount = 42;
            llSay(0, "set 42");
        }
    }
}
