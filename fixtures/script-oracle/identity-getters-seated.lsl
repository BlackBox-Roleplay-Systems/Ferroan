default
{
    state_entry()
    {
        llSay(0, "prims " + (string)llGetNumberOfPrims());
        llSay(0, "primcount " + (string)llGetObjectPrimCount(llGetKey()));
        llSay(0, "sitter_key " + (string)llGetLinkKey(3));
        llSay(0, "sitter_name " + llGetLinkName(3));
        llSay(0, "past_sitter_key " + (string)llGetLinkKey(4));
        llSay(0, "past_sitter_name " + llGetLinkName(4));
        llSay(0, "set_key " + (string)llGetLinkKey(LINK_SET));
        llSay(0, "others_key " + (string)llGetLinkKey(LINK_ALL_OTHERS));
        llSay(0, "others_name " + llGetLinkName(LINK_ALL_OTHERS));
        llSay(0, "sitter_ownerkey " + (string)llGetOwnerKey((key)"00000000-0000-0000-0000-000049500004"));
        llSay(0, "child_primcount " + (string)llGetObjectPrimCount((key)"00000000-0000-0000-0000-000049500003"));
    }
}
