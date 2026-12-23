default
{
    state_entry()
    {
        llSay(0, "key2name_root " + llKey2Name((key)"00000000-0000-0000-0000-000048400004"));
        llSay(0, "username_root " + llGetUsername((key)"00000000-0000-0000-0000-000048400004"));
        llSay(0, "displayname_root " + llGetDisplayName((key)"00000000-0000-0000-0000-000048400004"));
        llSay(0, "key2name_childpart " + llKey2Name((key)"00000000-0000-0000-0000-000048400005"));
        llSay(0, "username_childpart " + llGetUsername((key)"00000000-0000-0000-0000-000048400005"));
        llSay(0, "displayname_childpart " + llGetDisplayName((key)"00000000-0000-0000-0000-000048400005"));
    }
}
