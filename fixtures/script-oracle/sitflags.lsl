default
{
    state_entry()
    {
        llSay(0, "get_fresh " + (string)(llGetLinkSitFlags(LINK_THIS)));
        llSetLinkSitFlags(LINK_THIS, 6);
        llSay(0, "get_after_6 " + (string)(llGetLinkSitFlags(LINK_THIS)));
        llSetLinkSitFlags(LINK_THIS, 48);
        llSay(0, "get_after_48 " + (string)(llGetLinkSitFlags(LINK_THIS)));
        llSetLinkSitFlags(LINK_THIS, 51);
        llSay(0, "get_after_51 " + (string)(llGetLinkSitFlags(LINK_THIS)));
        llSetLinkSitFlags(LINK_THIS, 1);
        llSay(0, "get_after_1 " + (string)(llGetLinkSitFlags(LINK_THIS)));
        llSay(0, "get_others " + (string)(llGetLinkSitFlags(LINK_ALL_OTHERS)));
        llSetLinkSitFlags(LINK_ALL_OTHERS, 48);
        llSay(0, "get_after_others " + (string)(llGetLinkSitFlags(LINK_THIS)));
        llSetLinkSitFlags(LINK_ROOT, 34);
        llSay(0, "get_root " + (string)(llGetLinkSitFlags(LINK_ROOT)));
    }
}
