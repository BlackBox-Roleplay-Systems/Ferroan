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
        llSay(0, "set_prim " + (string)llSetPrimMediaParams(0, [PRIM_MEDIA_CURRENT_URL, "http://child-prim.example/p"]));
        llSay(0, "get_prim " + J(llGetPrimMediaParams(0, [PRIM_MEDIA_CURRENT_URL])));
        llSay(0, "seed_root " + (string)llSetLinkMedia(LINK_ROOT, 0, [PRIM_MEDIA_CURRENT_URL, "http://root-seed.example/s"]));
        llSay(0, "get_link_root " + J(llGetLinkMedia(LINK_ROOT, 0, [PRIM_MEDIA_CURRENT_URL])));
        llSay(0, "get_link_set " + J(llGetLinkMedia(LINK_SET, 0, [PRIM_MEDIA_CURRENT_URL])));
        llSay(0, "clear_link_root " + (string)llClearLinkMedia(LINK_ROOT, ALL_SIDES));
        llSay(0, "get_prim_after " + J(llGetPrimMediaParams(0, [PRIM_MEDIA_CURRENT_URL])));
        llSay(0, "get_root_cleared " + J(llGetLinkMedia(LINK_ROOT, 0, [PRIM_MEDIA_CURRENT_URL])));
    }
}
