default
{
    state_entry()
    {
        llSay(0, "key " + (string)llGetKey());
        llSay(0, "name " + llGetObjectName());
        llSay(0, "linknumber " + (string)llGetLinkNumber());
        llSay(0, "prims " + (string)llGetNumberOfPrims());
        llSay(0, "primcount " + (string)llGetObjectPrimCount(llGetKey()));
        llSay(0, "childkey " + (string)llGetLinkKey(2));
        llSay(0, "childname " + llGetLinkName(2));
        llSay(0, "linkname_this " + llGetLinkName(LINK_THIS));
        llSay(0, "linkname_root " + llGetLinkName(LINK_ROOT));
        llSay(0, "linkname_0 " + llGetLinkName(0));
        llSay(0, "linkname_3 " + llGetLinkName(3));
        llSay(0, "linkname_set " + llGetLinkName(LINK_SET));
        llSay(0, "linkname_others " + llGetLinkName(LINK_ALL_OTHERS));
        llSay(0, "linkname_children " + llGetLinkName(LINK_ALL_CHILDREN));
        llSay(0, "linkkey_this " + (string)llGetLinkKey(LINK_THIS));
        llSay(0, "linkkey_0 " + (string)llGetLinkKey(0));
        llSay(0, "linkkey_1 " + (string)llGetLinkKey(1));
        llSay(0, "linkkey_set " + (string)llGetLinkKey(LINK_SET));
        llSay(0, "linkkey_others " + (string)llGetLinkKey(LINK_ALL_OTHERS));
        llSay(0, "linkkey_children " + (string)llGetLinkKey(LINK_ALL_CHILDREN));
        llSay(0, "objlinkkey_0 " + (string)llGetObjectLinkKey((key)"00000000-0000-0000-0000-000049500002", 0));
        llSay(0, "objlinkkey_1 " + (string)llGetObjectLinkKey((key)"00000000-0000-0000-0000-000049500002", 1));
        llSay(0, "objlinkkey_2 " + (string)llGetObjectLinkKey((key)"00000000-0000-0000-0000-000049500002", 2));
        llSay(0, "objlinkkey_3 " + (string)llGetObjectLinkKey((key)"00000000-0000-0000-0000-000049500002", 3));
        llSay(0, "objlinkkey_child " + (string)llGetObjectLinkKey((key)"00000000-0000-0000-0000-000049500003", 2));
        llSay(0, "ownerkey_root " + (string)llGetOwnerKey((key)"00000000-0000-0000-0000-000049500002"));
        llSay(0, "ownerkey_child " + (string)llGetOwnerKey((key)"00000000-0000-0000-0000-000049500003"));
    }
}
