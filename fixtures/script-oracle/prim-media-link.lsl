string J(list l)
{
    string s = "";
    integer n = llGetListLength(l);
    integer i;
    for (i = 0; i < n; i++)
    {
        if (i > 0) s += ",";
        s += llEscapeURL(llList2String(l, i));
    }
    return s;
}

default
{
    state_entry()
    {
        llSay(0, "sides " + (string)llGetNumberOfSides());
        llSay(0, "set_root_this " + (string)llSetLinkMedia(LINK_THIS, 0, [PRIM_MEDIA_AUTO_PLAY, 1]));
        llSay(0, "set_root_const " + (string)llSetLinkMedia(LINK_ROOT, 0, [PRIM_MEDIA_CURRENT_URL, "http://root.example/r"]));
        llSay(0, "set_child " + (string)llSetLinkMedia(2, 0, [PRIM_MEDIA_CURRENT_URL, "http://child.example/c", PRIM_MEDIA_AUTO_LOOP, 1]));
        llSay(0, "set_set_multi " + (string)llSetLinkMedia(LINK_SET, 0, [PRIM_MEDIA_AUTO_PLAY, 1]));
        llSay(0, "set_all_others " + (string)llSetLinkMedia(LINK_ALL_OTHERS, 0, [PRIM_MEDIA_AUTO_PLAY, 1]));
        llSay(0, "set_past_count " + (string)llSetLinkMedia(3, 0, [PRIM_MEDIA_AUTO_PLAY, 1]));
        llSay(0, "get_child " + J(llGetLinkMedia(2, 0, [PRIM_MEDIA_CURRENT_URL, PRIM_MEDIA_AUTO_LOOP])));
        llSay(0, "get_root " + J(llGetLinkMedia(LINK_ROOT, 0, [PRIM_MEDIA_CURRENT_URL])));
        llSay(0, "get_set_multi " + J(llGetLinkMedia(LINK_SET, 0, [PRIM_MEDIA_AUTO_PLAY])));
        llSay(0, "get_past_count " + J(llGetLinkMedia(3, 0, [PRIM_MEDIA_AUTO_PLAY])));
        llSay(0, "clear_child " + (string)llClearLinkMedia(2, 0));
        llSay(0, "get_child_cleared " + J(llGetLinkMedia(2, 0, [PRIM_MEDIA_CURRENT_URL])));
        llSay(0, "clear_set_multi " + (string)llClearLinkMedia(LINK_SET, 0));
        llSay(0, "clear_root_all " + (string)llClearLinkMedia(LINK_ROOT, ALL_SIDES));
        llSay(0, "get_root_cleared " + J(llGetLinkMedia(LINK_ROOT, 0, [PRIM_MEDIA_CURRENT_URL])));
    }
}
