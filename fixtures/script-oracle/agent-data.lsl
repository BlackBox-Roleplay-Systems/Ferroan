// == online_resident ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500011", DATA_ONLINE);
        if (gQ != NULL_KEY) llSay(0, "online_resident key");
        else llSay(0, "online_resident null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "online_resident ds " + data);
    }
}
// == online_stranger ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500013", DATA_ONLINE);
        if (gQ != NULL_KEY) llSay(0, "online_stranger key");
        else llSay(0, "online_stranger null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "online_stranger ds " + data);
    }
}
// == name_resident ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500011", DATA_NAME);
        if (gQ != NULL_KEY) llSay(0, "name_resident key");
        else llSay(0, "name_resident null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "name_resident ds " + data);
    }
}
// == name_stranger ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500013", DATA_NAME);
        if (gQ != NULL_KEY) llSay(0, "name_stranger key");
        else llSay(0, "name_stranger null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "name_stranger ds " + data);
    }
}
// == rating_resident ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500011", DATA_RATING);
        if (gQ != NULL_KEY) llSay(0, "rating_resident key");
        else llSay(0, "rating_resident null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "rating_resident ds " + data);
    }
}
// == born_stranger ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500013", DATA_BORN);
        if (gQ != NULL_KEY) llSay(0, "born_stranger key");
        else llSay(0, "born_stranger null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "born_stranger ds " + data);
    }
}
// == type_stranger ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500013", 11001);
        if (gQ != NULL_KEY) llSay(0, "type_stranger key");
        else llSay(0, "type_stranger null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "type_stranger ds " + data);
    }
}
// == payinfo_stranger ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500013", DATA_PAYINFO);
        if (gQ != NULL_KEY) llSay(0, "payinfo_stranger key");
        else llSay(0, "payinfo_stranger null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "payinfo_stranger ds " + data);
    }
}
// == simpos_region ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500011", DATA_SIM_POS);
        if (gQ != NULL_KEY) llSay(0, "simpos_region key");
        else llSay(0, "simpos_region null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "simpos_region ds " + data);
    }
}
// == simstatus_region ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500011", DATA_SIM_STATUS);
        if (gQ != NULL_KEY) llSay(0, "simstatus_region key");
        else llSay(0, "simstatus_region null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "simstatus_region ds " + data);
    }
}
// == simrating_region ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500011", DATA_SIM_RATING);
        if (gQ != NULL_KEY) llSay(0, "simrating_region key");
        else llSay(0, "simrating_region null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "simrating_region ds " + data);
    }
}
// == unknown_code_region ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500011", 999999);
        if (gQ != NULL_KEY) llSay(0, "unknown_code_region key");
        else llSay(0, "unknown_code_region null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "unknown_code_region ds " + data);
    }
}
// == malformed_region ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"not-a-key", DATA_NAME);
        if (gQ != NULL_KEY) llSay(0, "malformed_region key");
        else llSay(0, "malformed_region null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "malformed_region ds " + data);
    }
}
// == userkey_here ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestUserKey("Nora Present");
        if (gQ != NULL_KEY) llSay(0, "userkey_here key");
        else llSay(0, "userkey_here null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "userkey_here ds " + data);
    }
}
// == online_child ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500015", DATA_ONLINE);
        if (gQ != NULL_KEY) llSay(0, "online_child key");
        else llSay(0, "online_child null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "online_child ds " + data);
    }
}
// == name_child ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500015", DATA_NAME);
        if (gQ != NULL_KEY) llSay(0, "name_child key");
        else llSay(0, "name_child null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "name_child ds " + data);
    }
}
// == name_account ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500014", DATA_NAME);
        if (gQ != NULL_KEY) llSay(0, "name_account key");
        else llSay(0, "name_account null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "name_account ds " + data);
    }
}
// == born_account ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500014", DATA_BORN);
        if (gQ != NULL_KEY) llSay(0, "born_account key");
        else llSay(0, "born_account null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "born_account ds " + data);
    }
}
// == type_account ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500014", 11001);
        if (gQ != NULL_KEY) llSay(0, "type_account key");
        else llSay(0, "type_account null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "type_account ds " + data);
    }
}
// == payinfo_account ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500014", DATA_PAYINFO);
        if (gQ != NULL_KEY) llSay(0, "payinfo_account key");
        else llSay(0, "payinfo_account null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "payinfo_account ds " + data);
    }
}
// == online_account ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500014", DATA_ONLINE);
        if (gQ != NULL_KEY) llSay(0, "online_account key");
        else llSay(0, "online_account null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "online_account ds " + data);
    }
}
// == userkey_account ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestUserKey("Ade Account");
        if (gQ != NULL_KEY) llSay(0, "userkey_account key");
        else llSay(0, "userkey_account null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "userkey_account ds " + data);
    }
}
// == userkey_dot ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestUserKey("Ade.Account");
        if (gQ != NULL_KEY) llSay(0, "userkey_dot key");
        else llSay(0, "userkey_dot null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "userkey_dot ds " + data);
    }
}
// == userkey_third ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestUserKey("Ade Extra Account");
        if (gQ != NULL_KEY) llSay(0, "userkey_third key");
        else llSay(0, "userkey_third null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "userkey_third ds " + data);
    }
}
// == userkey_default_last ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestUserKey("Lane");
        if (gQ != NULL_KEY) llSay(0, "userkey_default_last key");
        else llSay(0, "userkey_default_last null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "userkey_default_last ds " + data);
    }
}
// == userkey_unknown ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestUserKey("Zed Unknown");
        if (gQ != NULL_KEY) llSay(0, "userkey_unknown key");
        else llSay(0, "userkey_unknown null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "userkey_unknown ds " + data);
    }
}
// == userkey_empty ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestUserKey("");
        if (gQ != NULL_KEY) llSay(0, "userkey_empty key");
        else llSay(0, "userkey_empty null");
    }
}
// == online_owner_remote_hidden ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000000002222", DATA_ONLINE);
        if (gQ != NULL_KEY) llSay(0, "online_owner_remote_hidden key");
        else llSay(0, "online_owner_remote_hidden null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "online_owner_remote_hidden ds " + data);
    }
}
// == online_friend_remote_hidden ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500017", DATA_ONLINE);
        if (gQ != NULL_KEY) llSay(0, "online_friend_remote_hidden key");
        else llSay(0, "online_friend_remote_hidden null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "online_friend_remote_hidden ds " + data);
    }
}
// == online_stranger_remote_clear ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500013", DATA_ONLINE);
        if (gQ != NULL_KEY) llSay(0, "online_stranger_remote_clear key");
        else llSay(0, "online_stranger_remote_clear null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "online_stranger_remote_clear ds " + data);
    }
}
// == online_stranger_remote_hidden ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500013", DATA_ONLINE);
        if (gQ != NULL_KEY) llSay(0, "online_stranger_remote_hidden key");
        else llSay(0, "online_stranger_remote_hidden null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "online_stranger_remote_hidden ds " + data);
    }
}
// == online_offer_unanswered_remote_hidden ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500019", DATA_ONLINE);
        if (gQ != NULL_KEY) llSay(0, "online_offer_unanswered_remote_hidden key");
        else llSay(0, "online_offer_unanswered_remote_hidden null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "online_offer_unanswered_remote_hidden ds " + data);
    }
}
// == online_friend_offline ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500018", DATA_ONLINE);
        if (gQ != NULL_KEY) llSay(0, "online_friend_offline key");
        else llSay(0, "online_friend_offline null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "online_friend_offline ds " + data);
    }
}
// == primwide_ask ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestAgentData((key)"00000000-0000-0000-0000-000048500011", DATA_NAME);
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
// == idle ==
default { state_entry() { } }
