default
{
    state_entry()
    {
        llSay(0, "key2name_avatar " + llKey2Name((key)"00000000-0000-0000-0000-000048400001"));
        llSay(0, "username_avatar " + llGetUsername((key)"00000000-0000-0000-0000-000048400001"));
        llSay(0, "displayname_avatar " + llGetDisplayName((key)"00000000-0000-0000-0000-000048400001"));
        llSay(0, "key2name_self " + llKey2Name(llGetKey()));
        llSay(0, "username_self " + llGetUsername(llGetKey()));
        llSay(0, "displayname_self " + llGetDisplayName(llGetKey()));
        llSay(0, "key2name_zero " + llKey2Name((key)"00000000-0000-0000-0000-000000000000"));
        llSay(0, "username_zero " + llGetUsername((key)"00000000-0000-0000-0000-000000000000"));
        llSay(0, "displayname_zero " + llGetDisplayName((key)"00000000-0000-0000-0000-000000000000"));
        llSay(0, "key2name_malformed " + llKey2Name((key)"not-a-key"));
        llSay(0, "username_malformed " + llGetUsername((key)"not-a-key"));
        llSay(0, "displayname_malformed " + llGetDisplayName((key)"not-a-key"));
        llSay(0, "key2name_stranger " + llKey2Name((key)"00000000-0000-0000-0000-000048400006"));
        llSay(0, "username_stranger " + llGetUsername((key)"00000000-0000-0000-0000-000048400006"));
        llSay(0, "displayname_stranger " + llGetDisplayName((key)"00000000-0000-0000-0000-000048400006"));
    }
}
