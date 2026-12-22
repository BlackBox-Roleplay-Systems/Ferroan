// == line0 ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llGetNotecardLine("card", 0);
    }
    dataserver(key q, string data) {
        string verdict = "mismatch";
        if (q == gQ) verdict = "match";
        string content = "differs";
        if (data == "alpha") content = "want";
        llSay(0, "line0 " + verdict + " " + content);
    }
}
// == count0 ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llGetNumberOfNotecardLines("card");
    }
    dataserver(key q, string data) {
        string verdict = "mismatch";
        if (q == gQ) verdict = "match";
        string content = "differs";
        if (data == "3") content = "want";
        llSay(0, "count0 " + verdict + " " + content);
    }
}
// == neg ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llGetNotecardLine("card", -1);
    }
    dataserver(key q, string data) {
        string verdict = "mismatch";
        if (q == gQ) verdict = "match";
        string content = "differs";
        if (data == "") content = "want";
        llSay(0, "neg " + verdict + " " + content);
    }
}
// == past ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llGetNotecardLine("card", 99);
    }
    dataserver(key q, string data) {
        string verdict = "mismatch";
        if (q == gQ) verdict = "match";
        string content = "differs";
        if (data == "\n\n\n") content = "want";
        llSay(0, "past " + verdict + " " + content);
    }
}
// == seg ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = iwGetNotecardSegment("card", 0, 0, 3);
    }
    dataserver(key q, string data) {
        string verdict = "mismatch";
        if (q == gQ) verdict = "match";
        string content = "differs";
        if (data == "alp") content = "want";
        llSay(0, "seg " + verdict + " " + content);
    }
}
// == segpast ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = iwGetNotecardSegment("card", 99, 0, 3);
    }
    dataserver(key q, string data) {
        string verdict = "mismatch";
        if (q == gQ) verdict = "match";
        string content = "differs";
        if (data == "\n\n\n") content = "want";
        llSay(0, "segpast " + verdict + " " + content);
    }
}
// == cap ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llGetNotecardLine("card", 0);
    }
    dataserver(key q, string data) {
        string verdict = "mismatch";
        if (q == gQ) verdict = "match";
        string content = "differs";
        if (data == "alpha-be") content = "want";
        llSay(0, "cap " + verdict + " " + content);
    }
}
// == embcount ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llGetNumberOfNotecardLines("card");
    }
    dataserver(key q, string data) {
        string verdict = "mismatch";
        if (q == gQ) verdict = "match";
        string content = "differs";
        if (data == "0") content = "want";
        llSay(0, "embcount " + verdict + " " + content);
    }
}
// == embline ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llGetNotecardLine("card", 0);
    }
    dataserver(key q, string data) {
        string verdict = "mismatch";
        if (q == gQ) verdict = "match";
        string content = "differs";
        if (data == "\n\n\n") content = "want";
        llSay(0, "embline " + verdict + " " + content);
    }
}
// == c1 ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llGetNotecardLine("card", 1);
    }
    dataserver(key q, string data) {
        string verdict = "mismatch";
        if (q == gQ) verdict = "match";
        string content = "differs";
        if (data == "beta") content = "want";
        llSay(0, "c1 " + verdict + " " + content);
    }
}
// == c2 ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llGetNotecardLine("card", 1);
    }
    dataserver(key q, string data) {
        string verdict = "mismatch";
        if (q == gQ) verdict = "match";
        string content = "differs";
        if (data == "beta") content = "want";
        llSay(0, "c2 " + verdict + " " + content);
    }
}
// == missline ==
default {
    state_entry() {
        key q = llGetNotecardLine("nope", 0);
        string verdict = "asked";
        if (q == NULL_KEY) verdict = "null-key";
        llSay(0, "missline " + verdict);
    }
}
// == misscount ==
default {
    state_entry() {
        key q = llGetNumberOfNotecardLines("nope");
        string verdict = "asked";
        if (q == NULL_KEY) verdict = "null-key";
        llSay(0, "misscount " + verdict);
    }
}
// == missuuid ==
default {
    state_entry() {
        key q = llGetNotecardLine("00000000-0000-0000-0000-000003750007", 0);
        string verdict = "asked";
        if (q == NULL_KEY) verdict = "null-key";
        llSay(0, "missuuid " + verdict);
    }
}
// == wtline ==
default {
    state_entry() {
        key q = llGetNotecardLine("card", 0);
        string verdict = "asked";
        if (q == NULL_KEY) verdict = "null-key";
        llSay(0, "wtline " + verdict);
    }
}
// == miline ==
default {
    state_entry() {
        key q = llGetNotecardLine("card", 0);
        string verdict = "asked";
        if (q == NULL_KEY) verdict = "null-key";
        llSay(0, "miline " + verdict);
    }
}
// == h1 ==
default {
    state_entry() {
        llGetNotecardLine("card", 0);
    }
    dataserver(key q, string data) {
    }
}
// == h2 ==
default {
    state_entry() {
        llGetNotecardLine("card", 1);
    }
    dataserver(key q, string data) {
    }
}
// == h3 ==
default {
    state_entry() {
        llGetNotecardLine("card", 0);
    }
    dataserver(key q, string data) {
    }
}
// == h4 ==
default {
    state_entry() {
        llGetNumberOfNotecardLines("card");
    }
    dataserver(key q, string data) {
    }
}
// == h5 ==
default {
    state_entry() {
        llGetNumberOfNotecardLines("card2");
    }
    dataserver(key q, string data) {
    }
}
// == l1 ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = iwGetLinkNumberOfNotecardLines(LINK_SET, "card");
    }
    dataserver(key q, string data) {
        string verdict = "mismatch";
        if (q == gQ) verdict = "match";
        string content = "differs";
        if (data == "3") content = "want";
        llSay(0, "l1 " + verdict + " " + content);
    }
}
// == l2 ==
default {
    state_entry() {
        key q = iwGetLinkNumberOfNotecardLines(LINK_SET, "nope");
        string verdict = "asked";
        if (q == NULL_KEY) verdict = "null-key";
        llSay(0, "l2 " + verdict);
    }
}
// == l3 ==
default {
    state_entry() {
        key q = iwGetLinkNotecardLine(999, "card", 0);
        string verdict = "asked";
        if (q == NULL_KEY) verdict = "null-key";
        llSay(0, "l3 " + verdict);
    }
}
