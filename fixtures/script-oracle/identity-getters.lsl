default
{
    state_entry()
    {
        llSay(0, "key " + (string)llGetKey());
        llSay(0, "owner " + (string)llGetOwner());
        llSay(0, "creator " + (string)llGetCreator());
        llSay(0, "name " + llGetObjectName());
        llSay(0, "desc " + llGetObjectDesc());
        llSay(0, "script " + llGetScriptName());
        llSay(0, "linknumber " + (string)llGetLinkNumber());
        llSay(0, "prims " + (string)llGetNumberOfPrims());
        llSay(0, "primcount " + (string)llGetObjectPrimCount(llGetKey()));
        llSay(0, "primcount_stranger " + (string)llGetObjectPrimCount((key)"00000000-0000-0000-0000-000049500006"));
        llSay(0, "primcount_zero " + (string)llGetObjectPrimCount((key)"00000000-0000-0000-0000-000000000000"));
        llSay(0, "primcount_unparseable " + (string)llGetObjectPrimCount((key)"not-a-key"));
        llSay(0, "linkkey_this " + (string)llGetLinkKey(LINK_THIS));
        llSay(0, "linkkey_0 " + (string)llGetLinkKey(0));
        llSay(0, "linkkey_1 " + (string)llGetLinkKey(1));
        llSay(0, "linkkey_2 " + (string)llGetLinkKey(2));
        llSay(0, "linkkey_set " + (string)llGetLinkKey(LINK_SET));
        llSay(0, "linkkey_children " + (string)llGetLinkKey(LINK_ALL_CHILDREN));
        llSay(0, "linkname_this " + llGetLinkName(LINK_THIS));
        llSay(0, "linkname_0 " + llGetLinkName(0));
        llSay(0, "linkname_1 " + llGetLinkName(1));
        llSay(0, "linkname_2 " + llGetLinkName(2));
        llSay(0, "linkname_set " + llGetLinkName(LINK_SET));
        llSay(0, "linkname_children " + llGetLinkName(LINK_ALL_CHILDREN));
        llSay(0, "objlinkkey_root0 " + (string)llGetObjectLinkKey((key)"00000000-0000-0000-0000-000049500001", 0));
        llSay(0, "objlinkkey_root1 " + (string)llGetObjectLinkKey((key)"00000000-0000-0000-0000-000049500001", 1));
        llSay(0, "objlinkkey_2 " + (string)llGetObjectLinkKey((key)"00000000-0000-0000-0000-000049500001", 2));
        llSay(0, "objlinkkey_stranger " + (string)llGetObjectLinkKey((key)"00000000-0000-0000-0000-000049500006", 1));
        llSay(0, "objlinkkey_zero " + (string)llGetObjectLinkKey((key)"00000000-0000-0000-0000-000000000000", 1));
        llSay(0, "objlinkkey_unparseable " + (string)llGetObjectLinkKey((key)"not-a-key", 1));
        llSay(0, "ownerkey_self " + (string)llGetOwnerKey((key)"00000000-0000-0000-0000-000049500001"));
        llSay(0, "ownerkey_stranger " + (string)llGetOwnerKey((key)"00000000-0000-0000-0000-000049500006"));
        llSay(0, "ownerkey_zero " + (string)llGetOwnerKey((key)"00000000-0000-0000-0000-000000000000"));
        llSay(0, "ownerkey_sitter " + (string)llGetOwnerKey((key)"00000000-0000-0000-0000-000049500004"));
        llSay(0, "ownerkey_unparseable " + (string)llGetOwnerKey((key)"not-a-key"));
    }
}
