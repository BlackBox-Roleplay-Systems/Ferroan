default
{
    state_entry()
    {
        llSay(0, "get_this " + (string)(llGetLinkSitFlags(LINK_THIS)));
        llSetLinkSitFlags(LINK_SET, 6);
        llSay(0, "get_root_after_set " + (string)(llGetLinkSitFlags(LINK_ROOT)));
        llSay(0, "get_this_after_set " + (string)(llGetLinkSitFlags(LINK_THIS)));
        llSetLinkSitFlags(LINK_ALL_CHILDREN, 16);
        llSay(0, "get_this_after_children " + (string)(llGetLinkSitFlags(LINK_THIS)));
        llSetLinkSitFlags(LINK_ROOT, 48);
        llSay(0, "get_root_after_root " + (string)(llGetLinkSitFlags(LINK_ROOT)));
        llSay(0, "get_all_children " + (string)(llGetLinkSitFlags(LINK_ALL_CHILDREN)));
        llSay(0, "get_set_first " + (string)(llGetLinkSitFlags(LINK_SET)));
    }
}
