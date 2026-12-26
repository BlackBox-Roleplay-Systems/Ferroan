// == username_avatar ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestUsername((key)"00000000-0000-0000-0000-000048400011");
        if (gQ != NULL_KEY) llSay(0, "username_avatar key");
        else llSay(0, "username_avatar null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "username_avatar ds " + data);
    }
}
// == displayname_avatar ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestDisplayName((key)"00000000-0000-0000-0000-000048400011");
        if (gQ != NULL_KEY) llSay(0, "displayname_avatar key");
        else llSay(0, "displayname_avatar null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "displayname_avatar ds " + data);
    }
}
// == username_zero ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestUsername((key)"00000000-0000-0000-0000-000000000000");
        if (gQ != NULL_KEY) llSay(0, "username_zero key");
        else llSay(0, "username_zero null");
    }
}
// == username_malformed ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestUsername((key)"not-a-key");
        if (gQ != NULL_KEY) llSay(0, "username_malformed key");
        else llSay(0, "username_malformed null");
    }
}
// == username_stranger ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestUsername((key)"00000000-0000-0000-0000-000048400014");
        if (gQ != NULL_KEY) llSay(0, "username_stranger key");
        else llSay(0, "username_stranger null");
    }
}
// == name2key_avatar ==
default {
    state_entry() {
        llSay(0, "name2key_avatar " + llName2Key("Nora Present"));
    }
}
// == name2key_case ==
default {
    state_entry() {
        llSay(0, "name2key_case " + llName2Key("nora pReSeNt"));
    }
}
// == name2key_dot ==
default {
    state_entry() {
        llSay(0, "name2key_dot " + llName2Key("Nora.Present"));
    }
}
// == name2key_spaces ==
default {
    state_entry() {
        llSay(0, "name2key_spaces " + llName2Key("  Nora   Present  "));
    }
}
// == name2key_remainder ==
default {
    state_entry() {
        llSay(0, "name2key_remainder " + llName2Key("Nora Present Extra"));
    }
}
// == name2key_default_last ==
default {
    state_entry() {
        llSay(0, "name2key_default_last " + llName2Key("Nora"));
    }
}
// == name2key_unknown ==
default {
    state_entry() {
        llSay(0, "name2key_unknown " + llName2Key("Zed Unknown"));
    }
}
// == username_child ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestUsername((key)"00000000-0000-0000-0000-000048400012");
        if (gQ != NULL_KEY) llSay(0, "username_child key");
        else llSay(0, "username_child null");
    }
}
// == name2key_child ==
default {
    state_entry() {
        llSay(0, "name2key_child " + llName2Key("Cal Child"));
    }
}
// == username_account ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestUsername((key)"00000000-0000-0000-0000-000048400016");
        if (gQ != NULL_KEY) llSay(0, "username_account key");
        else llSay(0, "username_account null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "username_account ds " + data);
    }
}
// == displayname_account ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestDisplayName((key)"00000000-0000-0000-0000-000048400016");
        if (gQ != NULL_KEY) llSay(0, "displayname_account key");
        else llSay(0, "displayname_account null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "displayname_account ds " + data);
    }
}
// == name2key_account ==
default {
    state_entry() {
        llSay(0, "name2key_account " + llName2Key("Ade Account"));
    }
}
// == name2key_default_resident ==
default {
    state_entry() {
        llSay(0, "name2key_default_resident " + llName2Key("Lane"));
    }
}
// == name2key_account_unknown ==
default {
    state_entry() {
        llSay(0, "name2key_account_unknown " + llName2Key("Nobody Here"));
    }
}
// == username_nonascii ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestUsername((key)"00000000-0000-0000-0000-000048400015");
        if (gQ != NULL_KEY) llSay(0, "username_nonascii key");
        else llSay(0, "username_nonascii null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "username_nonascii ds " + data);
    }
}
// == name2key_nonascii ==
default {
    state_entry() {
        llSay(0, "name2key_nonascii " + llName2Key("Ærø Lund"));
    }
}
// == name2key_nonascii_case ==
default {
    state_entry() {
        llSay(0, "name2key_nonascii_case " + llName2Key("ærø LUND"));
    }
}
// == primwide_ask ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestUsername((key)"00000000-0000-0000-0000-000048400011");
        if (gQ != NULL_KEY) llSay(0, "primwide_ask key");
        else llSay(0, "primwide_ask null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "primwide_ask ds " + data);
    }
}
// == primwide_listen ==
default {
    dataserver(key query_id, string data) {
        llSay(0, "primwide_listen ds " + data);
    }
}
