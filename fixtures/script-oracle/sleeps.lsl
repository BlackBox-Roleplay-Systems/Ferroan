// == say ==
default {
    state_entry() {
        llSay(0, "say");
    }
}
// == owner ==
default {
    state_entry() {
        llOwnerSay("owner");
    }
}
// == pos ==
default {
    state_entry() {
        llSetPos(llGetPos() + <0.5, 0, 0>);
    }
}
// == rot ==
default {
    state_entry() {
        llSetRot(<0, 0, 0.7071068, 0.7071068>);
    }
}
// == lrot ==
default {
    state_entry() {
        llSetLocalRot(<0, 0, 0.7071068, 0.7071068>);
    }
}
// == email ==
default {
    state_entry() {
        llEmail("sleeps@example.invalid", "sub", "body");
    }
}
// == im ==
default {
    state_entry() {
        llInstantMessage("00000000-0000-0000-0000-000000002222", "hi");
    }
}
// == sender ==
default {
    touch_start(integer n) {
        llMessageLinked(LINK_SET, 1, "ping", "");
    }
}
// == receiver ==
default {
    state_entry() {
        llSleep(600.0);
    }
    touch_start(integer n) {
    }
}
// == count ==
default {
    state_entry() {
        llGetNumberOfNotecardLines("card");
    }
}
// == line ==
default {
    state_entry() {
        llGetNotecardLine("card", 0);
    }
}
// == storm ==
default {
    state_entry() {
        llSay(0, "entry");
    }
    touch_start(integer n) {
        llResetScript();
    }
}
// == http ==
default {
    touch_start(integer n) {
        llHTTPRequest("http://oracle.invalid/sleeps", [], "");
    }
}
// == pressure ==
integer gDone;
default {
    state_entry() {
        gDone = 0;
        llSleep(600.0);
    }
    touch_start(integer n) {
        if (gDone == 0) {
            gDone = 1;
            llHTTPRequest("http://oracle.invalid/sleeps", [], "");
        }
    }
}
// == http-filter ==
default {
    touch_start(integer n) {
        llHTTPRequest("http://10.1.2.3/x", [], "");
    }
}
// == http-mime ==
default {
    touch_start(integer n) {
        llHTTPRequest("http://oracle.invalid/sleeps", [HTTP_MIMETYPE, "json"], "");
    }
}
// == http-odd ==
default {
    touch_start(integer n) {
        llHTTPRequest("http://oracle.invalid/sleeps", [1], "");
    }
}
// == http-flag ==
default {
    touch_start(integer n) {
        llHTTPRequest("http://oracle.invalid/sleeps", [1.0, "x"], "");
    }
}
// == http-cheader ==
default {
    touch_start(integer n) {
        llHTTPRequest("http://oracle.invalid/sleeps", [5, "X-A"], "");
    }
}
// == http-ctype ==
default {
    touch_start(integer n) {
        llHTTPRequest("http://oracle.invalid/sleeps", [5, "Content-Type", "text/plain"], "");
    }
}
// == http-proxy ==
default {
    touch_start(integer n) {
        llHTTPRequest("http://oracle.invalid/sleeps", [5, "Proxy-Connection", "keep-alive"], "");
    }
}
// == http-cut ==
default {
    touch_start(integer n) {
        llHTTPRequest("http://oracle.invalid/sleeps", [5, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"], "");
    }
}
