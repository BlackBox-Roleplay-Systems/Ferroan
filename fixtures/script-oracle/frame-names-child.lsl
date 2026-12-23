default
{
    state_entry()
    {
        llSay(0, "key2name_child " + llKey2Name((key)"00000000-0000-0000-0000-000048400002"));
        llSay(0, "username_child " + llGetUsername((key)"00000000-0000-0000-0000-000048400002"));
        llSay(0, "displayname_child " + llGetDisplayName((key)"00000000-0000-0000-0000-000048400002"));
        llSay(0, "key2name_self " + llKey2Name(llGetKey()));
        llSay(0, "username_self " + llGetUsername(llGetKey()));
        llSay(0, "displayname_self " + llGetDisplayName(llGetKey()));
    }
}
