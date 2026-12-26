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
        llSay(0, "get_before " + J(llGetPrimMediaParams(0, [PRIM_MEDIA_CURRENT_URL, PRIM_MEDIA_AUTO_PLAY])));
        llSay(0, "set_past_face " + (string)llSetPrimMediaParams(6, [PRIM_MEDIA_AUTO_PLAY, 1]));
        llSay(0, "get_past_face " + J(llGetPrimMediaParams(6, [PRIM_MEDIA_AUTO_PLAY])));
        llSay(0, "clear_neg_face " + (string)llClearPrimMedia(-2));
        llSay(0, "set_bad_code " + (string)llSetPrimMediaParams(1, [PRIM_MEDIA_AUTO_PLAY, 1, 99, 2]));
        llSay(0, "get_bad_code " + J(llGetPrimMediaParams(1, [PRIM_MEDIA_AUTO_PLAY, 99])));
        list all = [PRIM_MEDIA_ALT_IMAGE_ENABLE, 1, PRIM_MEDIA_CONTROLS, 2, PRIM_MEDIA_CURRENT_URL, "http://a.example/x y?z=1&v=2", PRIM_MEDIA_HOME_URL, "http://b.example/home", PRIM_MEDIA_AUTO_LOOP, 1, PRIM_MEDIA_AUTO_PLAY, 1, PRIM_MEDIA_AUTO_SCALE, 0, PRIM_MEDIA_AUTO_ZOOM, 1, PRIM_MEDIA_FIRST_CLICK_INTERACT, 1, PRIM_MEDIA_WIDTH_PIXELS, 512, PRIM_MEDIA_HEIGHT_PIXELS, 256, PRIM_MEDIA_WHITELIST_ENABLE, 1, PRIM_MEDIA_WHITELIST, "http://c.example/one , http://d.example/two three", PRIM_MEDIA_PERMS_INTERACT, 300, PRIM_MEDIA_PERMS_CONTROL, 7];
        llSay(0, "set_all " + (string)llSetPrimMediaParams(0, all));
        llSay(0, "get_all " + J(llGetPrimMediaParams(0, [PRIM_MEDIA_ALT_IMAGE_ENABLE, PRIM_MEDIA_CONTROLS, PRIM_MEDIA_CURRENT_URL, PRIM_MEDIA_HOME_URL, PRIM_MEDIA_AUTO_LOOP, PRIM_MEDIA_AUTO_PLAY, PRIM_MEDIA_AUTO_SCALE, PRIM_MEDIA_AUTO_ZOOM, PRIM_MEDIA_FIRST_CLICK_INTERACT, PRIM_MEDIA_WIDTH_PIXELS, PRIM_MEDIA_HEIGHT_PIXELS, PRIM_MEDIA_WHITELIST_ENABLE, PRIM_MEDIA_WHITELIST, PRIM_MEDIA_PERMS_INTERACT, PRIM_MEDIA_PERMS_CONTROL])));
        llSay(0, "get_all_shifted " + J(llGetPrimMediaParams(0, [PRIM_MEDIA_AUTO_PLAY, PRIM_MEDIA_ALT_IMAGE_ENABLE, PRIM_MEDIA_CONTROLS, PRIM_MEDIA_WIDTH_PIXELS, PRIM_MEDIA_WHITELIST, PRIM_MEDIA_CURRENT_URL, PRIM_MEDIA_HOME_URL, PRIM_MEDIA_AUTO_LOOP, PRIM_MEDIA_AUTO_SCALE, PRIM_MEDIA_AUTO_ZOOM, PRIM_MEDIA_FIRST_CLICK_INTERACT, PRIM_MEDIA_HEIGHT_PIXELS, PRIM_MEDIA_WHITELIST_ENABLE, PRIM_MEDIA_PERMS_INTERACT, PRIM_MEDIA_PERMS_CONTROL])));
        llSay(0, "set_width_then_bad " + (string)llSetPrimMediaParams(0, [PRIM_MEDIA_WIDTH_PIXELS, 7, 99, 2]));
        llSay(0, "get_all_after_bad " + J(llGetPrimMediaParams(0, [PRIM_MEDIA_ALT_IMAGE_ENABLE, PRIM_MEDIA_CONTROLS, PRIM_MEDIA_CURRENT_URL, PRIM_MEDIA_HOME_URL, PRIM_MEDIA_AUTO_LOOP, PRIM_MEDIA_AUTO_PLAY, PRIM_MEDIA_AUTO_SCALE, PRIM_MEDIA_AUTO_ZOOM, PRIM_MEDIA_FIRST_CLICK_INTERACT, PRIM_MEDIA_WIDTH_PIXELS, PRIM_MEDIA_HEIGHT_PIXELS, PRIM_MEDIA_WHITELIST_ENABLE, PRIM_MEDIA_WHITELIST, PRIM_MEDIA_PERMS_INTERACT, PRIM_MEDIA_PERMS_CONTROL])));
        llSay(0, "set_odd " + (string)llSetPrimMediaParams(1, [PRIM_MEDIA_AUTO_PLAY]));
        llSay(0, "get_odd_face " + J(llGetPrimMediaParams(1, [PRIM_MEDIA_AUTO_PLAY, PRIM_MEDIA_CURRENT_URL, PRIM_MEDIA_WIDTH_PIXELS])));
        llSay(0, "set_empty " + (string)llSetPrimMediaParams(2, []));
        llSay(0, "get_empty_face " + J(llGetPrimMediaParams(2, [PRIM_MEDIA_AUTO_PLAY, PRIM_MEDIA_WHITELIST])));
        list perms = [PRIM_MEDIA_PERMS_INTERACT, 300, PRIM_MEDIA_PERMS_CONTROL, -1];
        llSetPrimMediaParams(3, perms);
        llSay(0, "get_perms " + J(llGetPrimMediaParams(3, [PRIM_MEDIA_PERMS_INTERACT, PRIM_MEDIA_PERMS_CONTROL])));
        list alt = [PRIM_MEDIA_ALT_IMAGE_ENABLE, 1];
        llSetPrimMediaParams(4, alt);
        llSay(0, "get_alt " + J(llGetPrimMediaParams(4, [PRIM_MEDIA_ALT_IMAGE_ENABLE])));
        llSay(0, "clear_face " + (string)llClearPrimMedia(0));
        llSay(0, "get_cleared " + J(llGetPrimMediaParams(0, [PRIM_MEDIA_AUTO_PLAY])));
        llSetPrimMediaParams(4, [PRIM_MEDIA_AUTO_PLAY, 1]);
        llSetPrimMediaParams(5, [PRIM_MEDIA_AUTO_LOOP, 1]);
        llSay(0, "clear_all_sides " + (string)llClearPrimMedia(ALL_SIDES));
        llSay(0, "get_after_all " + J(llGetPrimMediaParams(4, [PRIM_MEDIA_AUTO_PLAY])) + "/" + J(llGetPrimMediaParams(5, [PRIM_MEDIA_AUTO_LOOP])));
        llSetPrimMediaParams(5, [PRIM_MEDIA_ALT_IMAGE_ENABLE, 1]);
        llSay(0, "get_alt_stored " + J(llGetPrimMediaParams(5, [PRIM_MEDIA_ALT_IMAGE_ENABLE])));
    }
}
